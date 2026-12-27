//! Slot、Buffer、Queue の格納操作。

use super::super::*;
use super::ValueOperationContext;
use crate::value::storage::StorageError;
use reml_contracts::stdlib::v3::{
    BUFFER_BORROW_AT, BUFFER_FREEZE, BUFFER_GET, BUFFER_LEN, BUFFER_NEW, BUFFER_POP, BUFFER_PUSH,
    BUFFER_READ_AT, BUFFER_RESERVE, BUFFER_SET, BUFFER_SHARE, BUFFER_SHRINK_TO_FIT, BUFFER_SWAP,
    BUFFER_VIEW, BUFFER_WITH_CAPACITY, QUEUE_LEN, QUEUE_NEW, QUEUE_POP_FRONT, QUEUE_PUSH_BACK,
    READ_VIEW_BORROW_AT, READ_VIEW_GET, READ_VIEW_LEN, SLOT_BORROW, SLOT_FREEZE, SLOT_GET,
    SLOT_NEW, SLOT_SET, SLOT_SHARE, ParallelErrorKind, ParallelRangeChunks,
};

impl Machine<'_> {
    pub(super) fn buffer_max_by_key(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let [Some(MirValue::Buffer(buffer)), Some(key), None] = take_operands(args) else {
            return Err(self.expr_error(function, expr.id, "execution.mir.type_contract_missing",
                "Buffer.max_by_key はバッファとキー関数を受け取ります"));
        };
        let storage_error = |machine: &Self, error| machine.storage_borrow_diagnostic(function, expr.id, error);
        let source = buffer.borrow_for_call(false).map_err(|error| storage_error(self, error))?;
        let length = source.read(Vec::len).map_err(|error| storage_error(self, error))?;
        let mut best = None;
        for index in 0..length {
            let item = source.read(|items| items[index].clone()).map_err(|error| storage_error(self, error))?;
            let score = self.invoke_callable(function, expr, key.clone(), vec![item.clone()])?;
            let score = match score {
                MirValue::Int(score) => Some(score),
                MirValue::UInt(score) => i128::try_from(score).ok(),
                _ => None,
            }.ok_or_else(|| self.expr_error(function, expr.id, "execution.mir.type_contract_missing",
                "Buffer.max_by_key のキーは整数である必要があります"))?;
            if best.as_ref().is_none_or(|(previous, _)| score > *previous) {
                best = Some((score, item));
            }
        }
        self.allocate(mir_option(best.map(|(_, item)| item)))
    }

    pub(super) fn map_fixed_array(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let [Some(MirValue::Array(values)), Some(callback), None] = take_operands(args) else {
            return Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.type_contract_missing",
                "Array.map は固定長配列と変換関数を受け取ります",
            ));
        };
        let mut mapped = Vec::new();
        let context = self.value_operation_context(function, expr);
        if reserve_items(&mut mapped, values.len(), context.usage, context.max_allocation_bytes)?.is_err() {
            return Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.program.panic",
                "array allocation failed",
            ));
        }
        for value in values {
            mapped.push(self.invoke_callable(function, expr, callback.clone(), vec![value])?);
        }
        self.allocate(MirValue::Array(mapped))
    }

    pub(super) fn generate_buffer(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        args: Vec<MirValue>,
        parallel: bool,
    ) -> Result<MirValue, MirDiagnostic> {
        let [Some(MirValue::Int(count)), Some(init), None] = take_operands(args) else {
            return Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.type_contract_missing",
                "件数と初期化関数が必要です",
            ));
        };
        let error_value = |error: CapacityError| {
            if parallel { parallel_capacity_error(error) } else { error.collect_result() }
        };
        let Ok(count) = usize::try_from(count) else {
            return self.value_operation_context(function, expr).allocate(
                error_value(CapacityError::Overflow),
            );
        };
        let mut items = Vec::new();
        let mut context = self.value_operation_context(function, expr);
        if let Err(error) = reserve_items(&mut items, count, context.usage, context.max_allocation_bytes)? {
            return context.allocate(error_value(error));
        }
        for index in 0..count {
            items.push(self.invoke_callable(function, expr, init.clone(), vec![MirValue::Int(index as i128)])?);
        }
        self.value_operation_context(function, expr)
            .allocate(adt("Ok", vec![MirValue::Buffer(MirStorage::new(items))]))
    }

    pub(super) fn reduce_chunks(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let Ok([values, MirValue::Int(size), identity, map, merge]) = <[MirValue; 5]>::try_from(args) else {
            return Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.type_contract_missing",
                "Par.reduce_chunks はスライス、区間サイズ、単位元、変換関数、結合関数を受け取ります",
            ));
        };
        let Some(size) = usize::try_from(size).ok().filter(|&size| size != 0) else {
            return self.allocate(parallel_error(ParallelErrorKind::InvalidSize));
        };
        let evaluate = |machine: &mut Self, values: &[MirValue]| {
            let mut partials = Vec::new();
            let mut context = machine.value_operation_context(function, expr);
            if let Err(error) = reserve_items(
                &mut partials, values.len().div_ceil(size), context.usage, context.max_allocation_bytes,
            )? {
                return context.allocate(parallel_capacity_error(error));
            }
            for values in values.chunks(size) {
                let mut chunk = Vec::new();
                let mut context = machine.value_operation_context(function, expr);
                if let Err(error) = reserve_items(
                    &mut chunk, values.len(), context.usage, context.max_allocation_bytes,
                )? {
                    return context.allocate(parallel_capacity_error(error));
                }
                chunk.extend_from_slice(values);
                let view = MirValue::ArrayPlace(MirStorage::new(chunk));
                partials.push(machine.invoke_callable(function, expr, map.clone(), vec![view])?);
            }
            let mut accum = identity;
            for partial in partials {
                accum = machine.invoke_callable(function, expr, merge.clone(), vec![accum, partial])?;
            }
            machine.allocate(adt("Ok", vec![accum]))
        };
        match values {
            MirValue::ArrayPlace(place) => place
                .read(|items| evaluate(self, items))
                .map_err(|error| self.storage_borrow_diagnostic(function, expr.id, error))?,
            MirValue::Array(values) => evaluate(self, &values),
            _ => Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.type_contract_missing",
                "Par.reduce_chunks には整数スライスが必要です",
            )),
        }
    }


    pub(super) fn reduce_range(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let bad_arguments = || at_expr(
            &self.program.functions[function].wire.name,
            expr,
            "execution.mir.type_contract_missing",
            "Par.reduce_range は整数範囲、区間サイズ、単位元、変換関数、結合関数を受け取ります",
        );
        let Ok([MirValue::Tuple(bounds), MirValue::Int(size), identity, map, merge]) =
            <[MirValue; 5]>::try_from(args)
        else {
            return Err(bad_arguments());
        };
        let [MirValue::Int(start), MirValue::Int(end)] = bounds.as_slice() else {
            return Err(bad_arguments());
        };
        let (Ok(start), Ok(end), Ok(size)) =
            (i64::try_from(*start), i64::try_from(*end), i64::try_from(size))
        else {
            return Err(bad_arguments());
        };
        let Some(chunks) = ParallelRangeChunks::new(start, end, size) else {
            return self.allocate(parallel_error(ParallelErrorKind::InvalidSize));
        };
        let mut partials = Vec::new();
        let context = self.value_operation_context(function, expr);
        if let Err(error) = reserve_items(
            &mut partials, chunks.count(), context.usage, context.max_allocation_bytes,
        )? {
            return self.allocate(parallel_capacity_error(error));
        }
        for index in 0..chunks.count() {
            let (lo, hi) = chunks.bounds(index);
            partials.push(self.invoke_callable(
                function, expr, map.clone(),
                vec![MirValue::Int(i128::from(lo)), MirValue::Int(i128::from(hi))],
            )?);
        }
        let mut accum = identity;
        for partial in partials {
            accum = self.invoke_callable(function, expr, merge.clone(), vec![accum, partial])?;
        }
        self.allocate(adt("Ok", vec![accum]))
    }
}

fn parallel_error(kind: ParallelErrorKind) -> MirValue {
    adt("Err", vec![adt(&format!("ParallelError::{}", kind.name()), vec![])])
}

fn parallel_capacity_error(error: CapacityError) -> MirValue {
    parallel_error(match error {
        CapacityError::Overflow => ParallelErrorKind::InvalidSize,
        CapacityError::Allocation => ParallelErrorKind::OutOfMemory,
    })
}

#[derive(Debug)]
pub(super) enum CapacityError {
    Overflow,
    Allocation,
}

impl CapacityError {
    pub(super) fn collect_failure(self) -> (&'static str, &'static str) {
        match self {
            Self::Overflow => ("CapacityOverflow", "Buffer の容量が範囲外です"),
            Self::Allocation => ("OutOfMemory", "Buffer の領域を確保できません"),
        }
    }

    pub(super) fn collect_result(self) -> MirValue {
        let (kind, message) = self.collect_failure();
        adt("Err", vec![collect_error_record(kind, message, mir_none())])
    }
}

pub(super) fn reserve_items(
    items: &mut Vec<MirValue>,
    additional: usize,
    usage: &mut ResourceUsage,
    max_bytes: u64,
) -> Result<Result<(), CapacityError>, MirDiagnostic> {
    let layout = items
        .len()
        .checked_add(additional)
        .and_then(|capacity| std::alloc::Layout::array::<MirValue>(capacity).ok());
    let Some(layout) = layout else {
        return Ok(Err(CapacityError::Overflow));
    };
    if additional > items.capacity() - items.len() {
        let bytes = layout.size() - items.capacity() * std::mem::size_of::<MirValue>();
        resource::charge_allocation(usage, max_bytes, bytes as u64)?;
        if items.try_reserve_exact(additional).is_err() {
            return Ok(Err(CapacityError::Allocation));
        }
    }
    Ok(Ok(()))
}

fn shrink_items(
    items: &mut Vec<MirValue>,
    usage: &mut ResourceUsage,
    max_bytes: u64,
) -> Result<Result<(), CapacityError>, MirDiagnostic> {
    let len = items.len();
    if len == items.capacity() {
        return Ok(Ok(()));
    }
    let mut replacement = Vec::new();
    if let Err(error) = reserve_items(&mut replacement, len, usage, max_bytes)? {
        return Ok(Err(error));
    }
    replacement.append(items);
    *items = replacement;
    Ok(Ok(()))
}

fn resize_result(
    usage: &mut ResourceUsage,
    max_bytes: u64,
    resize: impl FnOnce(&mut ResourceUsage, u64) -> Result<Result<(), CapacityError>, MirDiagnostic>,
) -> Result<MirValue, MirDiagnostic> {
    // 容量の変更後に、成功結果の予算不足で停止しないよう先に計上する。
    let success = resource::allocate(usage, max_bytes, adt("Ok", vec![MirValue::Unit]))?;
    match resize(usage, max_bytes)? {
        Ok(()) => Ok(success),
        Err(error) => resource::allocate(usage, max_bytes, error.collect_result()),
    }
}

fn borrowed_element<T>(
    value: MirValue,
    container: &MirStorage<T>,
) -> Result<MirValue, StorageError> {
    match value {
        MirValue::Slot(element) => element.borrow_element(container).map(MirValue::Slot),
        MirValue::Buffer(element) => element.borrow_element(container).map(MirValue::Buffer),
        MirValue::ReadView(element) => element.borrow_element(container).map(MirValue::ReadView),
        MirValue::Table(element) => element.borrow_element(container).map(MirValue::Table),
        _ => Err(StorageError::InvalidElement),
    }
}

pub(in crate::eval) fn call(
    context: &mut ValueOperationContext<'_>,
    name: &str,
    args: Vec<MirValue>,
) -> Result<MirValue, MirDiagnostic> {
    let [first, second, third] = take_operands(args);
    let mismatch = || {
        at_expr(
            context.function_name,
            context.expr,
            "execution.mir.type_contract_missing",
            format!("{name} の引数が格納操作の契約に一致しません"),
        )
    };
    let out_of_bounds = || {
        at_expr(
            context.function_name,
            context.expr,
            "execution.program.panic",
            "格納領域の添字が範囲外です",
        )
    };
    let denied = |error: StorageError| {
        let (reason, message) = error.diagnostic();
        at_expr(
            context.function_name,
            context.expr,
            "execution.program.panic",
            message,
        )
        .with_detail("reason", reason)
    };
    fn is_copy_value(value: &MirValue) -> bool {
        match value {
            MirValue::Unit
            | MirValue::Bool(_)
            | MirValue::Int(_)
            | MirValue::UInt(_)
            | MirValue::Float(_)
            | MirValue::Char(_) => true,
            MirValue::Tuple(items) | MirValue::Array(items) => items.iter().all(is_copy_value),
            MirValue::Record(fields) => fields.values().all(is_copy_value),
            _ => false,
        }
    }
    let copy_value = |value: &MirValue| {
        is_copy_value(value).then(|| value.clone()).ok_or_else(mismatch)
    };
    match (name, first, second, third) {
        (SLOT_NEW, Some(value), None, None) => {
            context.allocate(MirValue::Slot(MirStorage::new(value)))
        }
        (SLOT_GET, Some(MirValue::Slot(slot)), None, None) => {
            slot.read(copy_value).map_err(denied)?
        }
        (SLOT_BORROW, Some(MirValue::Slot(slot)), None, None) => {
            let element = slot.read(Clone::clone).map_err(denied)?;
            borrowed_element(element, &slot).map_err(denied)
        }
        (SLOT_SET, Some(MirValue::Slot(slot)), Some(value), None) => {
            slot.write(|current| *current = value).map_err(denied)?;
            Ok(MirValue::Unit)
        }
        (SLOT_SHARE, Some(MirValue::Slot(slot)), None, None) => {
            slot.share().map(MirValue::Slot).map_err(denied)
        }
        (SLOT_FREEZE, Some(MirValue::Slot(slot)), None, None) => {
            let value = slot
                .read(|value| immutable_value(value).then(|| value.clone()))
                .map_err(denied)?
                .ok_or_else(mismatch)?;
            context.allocate(value)
        }
        (BUFFER_NEW, Some(MirValue::Array(items)), None, None) => {
            context.allocate(MirValue::Buffer(MirStorage::new(items)))
        }
        (BUFFER_WITH_CAPACITY, Some(MirValue::Int(capacity)), None, None) => {
            let mut items = Vec::new();
            let reserved = match usize::try_from(capacity) {
                Ok(capacity) => reserve_items(
                    &mut items,
                    capacity,
                    context.usage,
                    context.max_allocation_bytes,
                )?,
                Err(_) => Err(CapacityError::Overflow),
            };
            context.allocate(match reserved {
                Ok(()) => adt("Ok", vec![MirValue::Buffer(MirStorage::new(items))]),
                Err(error) => error.collect_result(),
            })
        }
        (BUFFER_GET, Some(MirValue::Buffer(buffer)), Some(MirValue::Int(index)), None) => {
            let index = usize::try_from(index).map_err(|_| out_of_bounds())?;
            buffer
                .read(|items| copy_value(items.get(index).ok_or_else(out_of_bounds)?))
                .map_err(denied)?
        }
        (BUFFER_BORROW_AT, Some(MirValue::Buffer(buffer)), Some(MirValue::Int(index)), None)
        | (
            READ_VIEW_BORROW_AT,
            Some(MirValue::ReadView(buffer)),
            Some(MirValue::Int(index)),
            None,
        ) => {
            let index = usize::try_from(index).map_err(|_| out_of_bounds())?;
            let element = buffer
                .read(|items| items.get(index).cloned())
                .map_err(denied)?
                .ok_or_else(out_of_bounds)?;
            borrowed_element(element, &buffer).map_err(denied)
        }
        (BUFFER_SET, Some(MirValue::Buffer(buffer)), Some(MirValue::Int(index)), Some(value)) => {
            let index = usize::try_from(index).map_err(|_| out_of_bounds())?;
            buffer
                .write(|items| {
                    *items.get_mut(index).ok_or_else(out_of_bounds)? = value;
                    Ok(MirValue::Unit)
                })
                .map_err(denied)?
        }
        (
            BUFFER_SWAP,
            Some(MirValue::Buffer(buffer)),
            Some(MirValue::Int(first)),
            Some(MirValue::Int(second)),
        ) => {
            let first = usize::try_from(first).map_err(|_| out_of_bounds())?;
            let second = usize::try_from(second).map_err(|_| out_of_bounds())?;
            buffer.write(|items| {
                if first >= items.len() || second >= items.len() {
                    return Err(out_of_bounds());
                }
                items.swap(first, second);
                Ok(MirValue::Unit)
            }).map_err(denied)?
        }
        (BUFFER_LEN, Some(MirValue::Buffer(buffer)), None, None) => buffer
            .read(|items| MirValue::Int(items.len() as i128))
            .map_err(denied),
        (BUFFER_PUSH, Some(MirValue::Buffer(buffer)), Some(value), None) => buffer
            .write(|items| {
                if items.len() == items.capacity() {
                    let growth = items.len().max(4);
                    reserve_items(items, growth, context.usage, context.max_allocation_bytes)?
                        .map_err(|_| {
                            at_expr(
                                context.function_name,
                                context.expr,
                                "execution.program.panic",
                                "Buffer の要素を追加する領域を確保できません",
                            )
                        })?;
                }
                items.push(value);
                Ok(MirValue::Unit)
            })
            .map_err(denied)?,
        (BUFFER_POP, Some(MirValue::Buffer(buffer)), None, None) => buffer
            .write(|items| {
                let value = match items.last() {
                    Some(_) => {
                        // ペイロードは既に所有している。包む領域を先に計上してから移動する。
                        resource::charge_allocation(
                            context.usage,
                            context.max_allocation_bytes,
                            (std::mem::size_of::<MirValue>() + "Some".len()) as u64,
                        )?;
                        adt("Some", vec![items.pop().expect("空でない Buffer")])
                    }
                    None => adt("None", Vec::new()),
                };
                Ok(value)
            })
            .map_err(denied)?,
        (QUEUE_NEW, None, None, None) => {
            context.allocate(MirValue::Queue(MirStorage::new(VecDeque::new())))
        }
        (QUEUE_LEN, Some(MirValue::Queue(queue)), None, None) => queue
            .read(|items| MirValue::Int(items.len() as i128))
            .map_err(denied),
        (QUEUE_PUSH_BACK, Some(MirValue::Queue(queue)), Some(value), None) => queue
            .write(|items| {
                if items.len() == items.capacity() {
                    let allocation_error = || {
                        at_expr(
                            context.function_name,
                            context.expr,
                            "execution.program.panic",
                            "Queue の領域を確保できません",
                        )
                    };
                    let growth = items.len().max(4);
                    let capacity = items.len().checked_add(growth).ok_or_else(allocation_error)?;
                    let layout = std::alloc::Layout::array::<MirValue>(capacity)
                        .map_err(|_| allocation_error())?;
                    let bytes = layout.size() - items.capacity() * std::mem::size_of::<MirValue>();
                    resource::charge_allocation(context.usage, context.max_allocation_bytes, bytes as u64)?;
                    items.try_reserve_exact(growth).map_err(|_| allocation_error())?;
                }
                items.push_back(value);
                Ok(MirValue::Unit)
            })
            .map_err(denied)?,
        (QUEUE_POP_FRONT, Some(MirValue::Queue(queue)), None, None) => queue
            .write(|items| {
                if items.is_empty() {
                    return Ok(mir_none());
                }
                resource::charge_allocation(
                    context.usage,
                    context.max_allocation_bytes,
                    (std::mem::size_of::<MirValue>() + "Some".len()) as u64,
                )?;
                Ok(adt("Some", vec![items.pop_front().expect("空でない Queue")]))
            })
            .map_err(denied)?,
        (BUFFER_RESERVE, Some(MirValue::Buffer(buffer)), Some(MirValue::Int(additional)), None) => {
            buffer
                .write(|items| {
                    resize_result(context.usage, context.max_allocation_bytes, |usage, max| {
                        match usize::try_from(additional) {
                            Ok(additional) => reserve_items(items, additional, usage, max),
                            Err(_) => Ok(Err(CapacityError::Overflow)),
                        }
                    })
                })
                .map_err(denied)?
        }
        (BUFFER_SHRINK_TO_FIT, Some(MirValue::Buffer(buffer)), None, None) => buffer
            .write(|items| {
                resize_result(context.usage, context.max_allocation_bytes, |usage, max| {
                    shrink_items(items, usage, max)
                })
            })
            .map_err(denied)?,
        (BUFFER_SHARE, Some(MirValue::Buffer(buffer)), None, None) => {
            buffer.share().map(MirValue::Buffer).map_err(denied)
        }
        (reml_mir::LIST_FINISH_SYMBOL, Some(MirValue::Buffer(buffer)), None, None) => {
            // 生成節から受け取る専用領域はここで空にし、一意所有の要素も移す。
            let items = buffer.write(std::mem::take).map_err(denied)?;
            context.allocate(MirValue::Array(items))
        }
        (BUFFER_FREEZE, Some(MirValue::Buffer(buffer)), None, None) => {
            let values = buffer
                .read(|items| items.iter().all(immutable_value).then(|| items.clone()))
                .map_err(denied)?
                .ok_or_else(mismatch)?;
            context.allocate(MirValue::Array(values))
        }
        (BUFFER_VIEW, Some(MirValue::Buffer(buffer)), None, None) => {
            buffer.read_view().map(MirValue::ReadView).map_err(denied)
        }
        (READ_VIEW_GET, Some(MirValue::ReadView(view)), Some(MirValue::Int(index)), None)
        | (BUFFER_READ_AT, Some(MirValue::Buffer(view)), Some(MirValue::Int(index)), None) => {
            let index = usize::try_from(index).map_err(|_| out_of_bounds())?;
            let value = view
                .read(|items| {
                    let value = items.get(index).ok_or_else(out_of_bounds)?;
                    immutable_value(value)
                        .then(|| value.clone())
                        .ok_or_else(mismatch)
                })
                .map_err(denied)??;
            context.allocate(value)
        }
        (READ_VIEW_LEN, Some(MirValue::ReadView(view)), None, None) => view
            .read(|items| MirValue::Int(items.len() as i128))
            .map_err(denied),
        _ => Err(mismatch()),
    }
}

pub(super) fn immutable_value(value: &MirValue) -> bool {
    match value {
        MirValue::Unit
        | MirValue::Bool(_)
        | MirValue::Int(_)
        | MirValue::UInt(_)
        | MirValue::Float(_)
        | MirValue::Char(_)
        | MirValue::ByteBuffer(_)
        | MirValue::String(_)
        | MirValue::SharedString(_) => true,
        MirValue::Array(values)
        | MirValue::Tuple(values)
        | MirValue::Set(values)
        | MirValue::Constructor { args: values, .. } => values.iter().all(immutable_value),
        MirValue::Record(fields) => fields.values().all(immutable_value),
        MirValue::Map(entries) => entries
            .iter()
            .all(|(key, value)| immutable_value(key) && immutable_value(value)),
        _ => false,
    }
}

pub(super) fn take_operands(args: Vec<MirValue>) -> [Option<MirValue>; 3] {
    if args.len() > 3 {
        return [None, None, None];
    }
    let mut args = args.into_iter();
    [args.next(), args.next(), args.next()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffer_resize_keeps_capacity_and_contents_when_the_budget_expires() {
        let mut items = Vec::with_capacity(8);
        items.extend([MirValue::Int(7), MirValue::Int(42)]);
        let original_capacity = items.capacity();
        for shrink in [false, true] {
            let mut usage = ResourceUsage::default();
            let error = resize_result(&mut usage, 8, |usage, max| {
                if shrink {
                    shrink_items(&mut items, usage, max)
                } else {
                    reserve_items(&mut items, 64, usage, max)
                }
            })
            .unwrap_err();
            assert_eq!(error.code.as_ref(), "execution.mir.budget_exhausted");
            assert_eq!(items.capacity(), original_capacity);
            assert_eq!(items, [MirValue::Int(7), MirValue::Int(42)]);
        }
    }
}
