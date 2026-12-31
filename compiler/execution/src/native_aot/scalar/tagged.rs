//! Typed constructors and pattern matching.

use super::{
    AggregateKind, Binding, BlockId, Comparison, LowerError, Lowerer, Operation, OptionRuntime,
    Owner, ScalarRuntime, ScalarType, Scope, SequenceKind, Slot, SourceMetadataKind, StringRuntime,
    Terminator, Value, INT64,
};
use reml_mir::{
    MirMatchArm, MirPattern, MirPatternKind, MirSlicePattern, MirSumVariant, MirTaggedPatternKind,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy)]
struct MatchValue {
    value: Value,
    ty: ScalarType,
    boxed: bool,
}

#[derive(Clone, Copy)]
enum VariantStorage {
    Nullable,
    Tagged(i32),
}

impl Lowerer<'_> {
    fn sum_variant(&self, ty: ScalarType, name: &str) -> Option<(usize, &MirSumVariant)> {
        let ScalarType::Sum(index) = ty else {
            return None;
        };
        let sum = &self.module.types.sums[index];
        let variant = if let Some((owner, variant)) = name.rsplit_once("::") {
            (owner == sum.name).then_some(variant)?
        } else {
            name
        };
        sum.variants
            .iter()
            .enumerate()
            .find(|(_, candidate)| candidate.name == variant)
    }

    pub(super) fn is_constructor(&self, ty: ScalarType, name: &str) -> bool {
        self.builtin_variant(ty, name).is_some() || self.sum_variant(ty, name).is_some()
    }

    pub(super) fn propagate(
        &mut self,
        id: usize,
        source: usize,
        ty: ScalarType,
        scope: &Scope,
        depth: usize,
    ) -> Result<Value, LowerError> {
        if self.lowering_defer {
            return Err(self.error(id, "defer の実行中に伝播する式は未対応です"));
        }
        let (carrier, carrier_ty) = self.expression(source, scope, depth)?;
        let (storage, payload_ty) = match (carrier_ty, self.return_type) {
            (ScalarType::Option(index), ScalarType::Option(_)) => {
                (VariantStorage::Nullable, self.module.types.options[index])
            }
            (ScalarType::Result(index), ScalarType::Result(result))
                if self.module.types.results[index][1] == self.module.types.results[result][1] =>
            {
                (
                    VariantStorage::Tagged(0),
                    self.module.types.results[index][0],
                )
            }
            _ => return Err(self.error(id, "伝播する値と関数の戻り型が一致しません")),
        };
        self.check_type(id, payload_ty, ty)?;
        let success = self.new_block();
        let failure = self.new_block();
        let present = self.test_variant(carrier, storage, true);
        self.terminate(Terminator::Branch(present, success, failure));
        self.block = failure;
        // None and Err layouts are independent of the success payload type.
        match self.return_value(id, carrier, self.return_type) {
            Ok(()) | Err(LowerError::Returned) => {}
            Err(error) => return Err(error),
        }
        self.block = success;
        let payload = self.borrow_variant_payload(carrier, storage, ty);
        Ok(self.take_aggregate_field(carrier, payload, ty))
    }

    fn test_variant(&mut self, value: Value, storage: VariantStorage, has_payload: bool) -> Value {
        let test = self.value(ScalarType::Bool);
        match storage {
            VariantStorage::Nullable => {
                let null = self.constant(0, ScalarType::Boxed);
                let comparison = if has_payload {
                    Comparison::Ne
                } else {
                    Comparison::Eq
                };
                self.push(Operation::Compare(test, comparison, value, null));
            }
            VariantStorage::Tagged(tag) => self.push(Operation::AdtTest(test, value, tag)),
        }
        test
    }

    fn borrow_variant_payload(
        &mut self,
        carrier: Value,
        storage: VariantStorage,
        ty: ScalarType,
    ) -> Value {
        match storage {
            VariantStorage::Nullable if !ty.is_nullable() => carrier,
            VariantStorage::Nullable => {
                let value = self.value(ScalarType::Boxed);
                self.push(Operation::OptionCall(
                    value,
                    OptionRuntime::Payload,
                    carrier,
                ));
                value
            }
            VariantStorage::Tagged(_) => {
                let value = self.value(ScalarType::Boxed);
                self.push(Operation::AdtPayload(value, carrier));
                value
            }
        }
    }

    fn builtin_variant(
        &self,
        ty: ScalarType,
        name: &str,
    ) -> Option<(VariantStorage, &[ScalarType])> {
        match (ty, name) {
            (ScalarType::Option(index), "Some") => Some((
                VariantStorage::Nullable,
                std::slice::from_ref(&self.module.types.options[index]),
            )),
            (ScalarType::Option(_), "None") => Some((VariantStorage::Nullable, &[])),
            (ScalarType::Result(index), "Ok") => Some((
                VariantStorage::Tagged(0),
                &self.module.types.results[index][..1],
            )),
            (ScalarType::Result(index), "Err") => Some((
                VariantStorage::Tagged(1),
                &self.module.types.results[index][1..],
            )),
            (ScalarType::FfiErrorKind, name) => {
                let leaf = name.rsplit(['.', ':']).next()?;
                let (_, tag) = reml_contracts::stdlib::v3::FFI_ERROR_KIND_TAGS
                    .iter()
                    .find(|(variant, _)| *variant == leaf)?;
                Some((VariantStorage::Tagged(*tag as i32), &[]))
            }
            (ScalarType::ArithmeticError | ScalarType::ClampError, name) => {
                super::math::error_tag(ty, name).map(|tag| (VariantStorage::Tagged(tag), &[][..]))
            }
            (ScalarType::CollectErrorKind, name) => super::sequence::collect_error_tag(name)
                .map(|tag| (VariantStorage::Tagged(tag), &[][..])),
            (ScalarType::TryCollectError(index), name) => {
                let tag = super::sequence::try_collect_error_tag(name)?;
                let payload = self.module.types.try_collect_errors[index].get(tag as usize)?;
                Some((VariantStorage::Tagged(tag), std::slice::from_ref(payload)))
            }
            _ => None,
        }
    }

    fn variant_layout(
        &mut self,
        id: usize,
        ty: ScalarType,
        name: &str,
    ) -> Result<(VariantStorage, Vec<ScalarType>), LowerError> {
        if let Some((storage, types)) = self.builtin_variant(ty, name) {
            return Ok((storage, types.to_vec()));
        }
        let (ordinal, variant) = self
            .sum_variant(ty, name)
            .ok_or_else(|| self.error(id, format!("直和型にコンストラクタ {name} がありません")))?;
        let params = variant.parameters.clone();
        let registered = self
            .module
            .types
            .constructor_tags
            .get(name)
            .copied()
            .ok_or_else(|| {
                self.error(
                    id,
                    format!("コンストラクタ {name} のネイティブタグがありません"),
                )
            })?;
        let tag = i32::try_from(ordinal).map_err(|_| self.error(id, "直和型のタグが範囲外です"))?;
        if registered != tag {
            return Err(self.error(
                id,
                format!("同名のコンストラクタ {name} は型名で修飾してください"),
            ));
        }
        let types = params
            .iter()
            .map(|token| {
                self.module
                    .types
                    .parse(token, 0)
                    .map_err(|message| self.error(id, message))
            })
            .collect::<Result<_, _>>()?;
        Ok((VariantStorage::Tagged(tag), types))
    }

    pub(super) fn construct_variant(
        &mut self,
        id: usize,
        ty: ScalarType,
        name: &str,
        args: &[usize],
        scope: &Scope,
        depth: usize,
    ) -> Result<Value, LowerError> {
        let (storage, types) = self.variant_layout(id, ty, name)?;
        if args.len() != types.len() {
            return Err(self.error(id, "コンストラクタの引数の個数が一致しません"));
        }
        let mut items = Vec::with_capacity(args.len());
        for (arg, expected) in args.iter().zip(&types) {
            let (value, ty) = self.expression(*arg, scope, depth)?;
            self.check_type(*arg, ty, *expected)?;
            let boxed = self.box_field(value, ty);
            items.push(self.track_temporary(boxed));
        }
        let VariantStorage::Tagged(tag) = storage else {
            return Ok(match items.as_slice() {
                [] => self.constant(0, ty),
                [item] if types[0].is_nullable() => {
                    let result = self.value(ty);
                    self.push(Operation::OptionCall(result, OptionRuntime::Some, *item));
                    result
                }
                [item] => *item,
                _ => unreachable!("Option の引数個数は検査済み"),
            });
        };
        let payload = match items.as_slice() {
            [] => self.constant(0, ScalarType::Boxed),
            [item] => *item,
            _ => self.aggregate(ScalarType::Boxed, AggregateKind::Tuple, items),
        };
        let result = self.value(ty);
        self.push(Operation::AdtNew(result, tag, payload));
        self.release(payload);
        if let ScalarType::Sum(index) = ty {
            let sum = &self.module.types.sums[index];
            let leaf = name.rsplit_once("::").map_or(name, |(_, leaf)| leaf);
            let identity = format!("{}\u{1f}{leaf}", sum.name);
            let schema = self.module.strings.len();
            self.module.strings.push(identity);
            self.push(Operation::RegisterSourceMetadata(
                result,
                SourceMetadataKind::Variant(args.len() as i64),
                schema,
            ));
        }
        Ok(result)
    }

    pub(super) fn match_expression(
        &mut self,
        id: usize,
        target: usize,
        arms: &[MirMatchArm],
        ty: ScalarType,
        scope: &Scope,
        depth: usize,
    ) -> Result<Value, LowerError> {
        let target = self.expression(target, scope, depth)?;
        self.match_evaluated(id, target, arms, ty, scope, depth)
    }

    pub(super) fn match_evaluated(
        &mut self,
        id: usize,
        (target, target_ty): (Value, ScalarType),
        arms: &[MirMatchArm],
        ty: ScalarType,
        scope: &Scope,
        depth: usize,
    ) -> Result<Value, LowerError> {
        self.track_temporary(target);
        if arms.is_empty() {
            return Err(self.error(id, "match の腕がありません"));
        }
        let input = MatchValue {
            value: target,
            ty: target_ty,
            boxed: false,
        };
        let done = self.new_block();
        let result = self.slot(ty);
        let mut has_incoming = false;
        for arm in arms {
            let entry = self.block;
            let entry_offset = self.function.blocks[entry].operations.len();
            let miss = self.new_block();
            let next_arm = self.new_block();
            let mut bindings = Vec::new();
            let mut temporaries = Vec::new();
            if let Some(alias) = &arm.alias {
                bindings.push((alias.as_str(), input));
            }
            self.test_pattern(
                id,
                &arm.pattern,
                input,
                miss,
                &mut bindings,
                &mut temporaries,
            )?;
            // All ownership slots must be readable even when a choice or leading element fails to match.
            let mut initialize = Vec::new();
            let mut empty_string = None;
            for &slot in &temporaries {
                let ty = self.function.slots[slot];
                let value = self.value(ty);
                if ty == ScalarType::Str {
                    let index = *empty_string.get_or_insert_with(|| {
                        let index = self.module.strings.len();
                        self.module.strings.push(String::new());
                        index
                    });
                    initialize.push(Operation::StringConstant(value, index));
                } else {
                    initialize.push(Operation::Constant(value, 0));
                }
                initialize.push(Operation::Store(slot, value));
            }
            self.function.blocks[entry]
                .operations
                .splice(entry_offset..entry_offset, initialize);
            let (arm_scope, owned) = self.bind_match_values(id, scope, bindings)?;
            self.release_pattern_temporaries(&temporaries);
            let mark = self.owners.len();
            self.owners.extend(owned.iter().copied().map(Owner::Local));
            let arm_result = (|| {
                if let Some(guard) = arm.guard {
                    let (test, actual) = self.expression(guard, &arm_scope, depth)?;
                    self.check_type(guard, actual, ScalarType::Bool)?;
                    let yes = self.new_block();
                    let no = self.new_block();
                    self.terminate(Terminator::Branch(test, yes, no));
                    self.block = no;
                    self.release_match_bindings(&owned);
                    self.terminate(Terminator::Jump(next_arm));
                    self.block = yes;
                }
                self.expression(arm.body, &arm_scope, depth)
            })();
            self.owners.truncate(mark);
            match arm_result {
                Ok((value, actual)) => {
                    self.check_type(arm.body, actual, ty)?;
                    self.push(Operation::Store(result, value));
                    self.release_match_bindings(&owned);
                    self.terminate(Terminator::Jump(done));
                    has_incoming = true;
                }
                Err(LowerError::Returned) => {}
                Err(error) => return Err(error),
            }
            self.block = miss;
            self.release_pattern_temporaries(&temporaries);
            self.terminate(Terminator::Jump(next_arm));
            self.block = next_arm;
        }
        self.terminate(Terminator::Trap);
        self.block = done;
        if !has_incoming {
            self.terminate(Terminator::Trap);
            return Err(LowerError::Returned);
        }
        self.release(target);
        Ok(self.load(result))
    }

    fn test_pattern<'p>(
        &mut self,
        id: usize,
        pattern: &'p MirPattern,
        input: MatchValue,
        miss: BlockId,
        bindings: &mut Vec<(&'p str, MatchValue)>,
        temporaries: &mut Vec<Slot>,
    ) -> Result<(), LowerError> {
        match &pattern.kind {
            MirPatternKind::Active(active) => {
                use reml_mir::{active_pattern_symbol, MirActivePatternKind};
                let name = active_pattern_symbol(&active.name);
                let Some(signature) = self
                    .module
                    .signatures
                    .get(name.as_str())
                    .filter(|_| self.module.active_kinds.get(&name) == Some(&active.kind))
                else {
                    return Err(self.error(
                        id,
                        format!("アクティブパターン {} の宣言を解決できません", active.name),
                    ));
                };
                self.check_type(id, input.ty, signature.params[0])?;
                let (index, ty) = (signature.index, signature.result);
                let argument = self.unbox_match_value(input);
                let result = self.value(ty);
                self.call_operation(Operation::Call(result, index, vec![argument]))?;
                if ty.is_owned() {
                    let slot = self.slot(self.function.values[result]);
                    self.push(Operation::Store(slot, result));
                    temporaries.push(slot);
                }
                let payload = if active.kind == MirActivePatternKind::Partial {
                    let ScalarType::Option(layout) = ty else {
                        return Err(
                            self.error(id, "部分アクティブパターンには Option<T> が必要です")
                        );
                    };
                    let some = self.value(ScalarType::Bool);
                    let null = self.constant(0, ScalarType::Boxed);
                    self.push(Operation::Compare(some, Comparison::Ne, result, null));
                    let success = self.new_block();
                    self.terminate(Terminator::Branch(some, success, miss));
                    self.block = success;
                    let ty = self.module.types.options[layout];
                    let value = if ty.is_nullable() {
                        let payload = self.value(ScalarType::Boxed);
                        self.push(Operation::OptionCall(
                            payload,
                            OptionRuntime::Payload,
                            result,
                        ));
                        payload
                    } else {
                        result
                    };
                    MatchValue {
                        value,
                        ty,
                        boxed: true,
                    }
                } else {
                    MatchValue {
                        value: result,
                        ty,
                        boxed: false,
                    }
                };
                if let Some(pattern) = &active.argument {
                    self.test_pattern(id, pattern, payload, miss, bindings, temporaries)?;
                }
                if let Some(name) = &active.input_binding {
                    bindings.push((name.as_str(), input));
                }
            }
            MirPatternKind::Tagged(MirTaggedPatternKind::Wildcard) => {}
            MirPatternKind::Tagged(MirTaggedPatternKind::Var { name }) => {
                bindings.push((name, input))
            }
            MirPatternKind::Tagged(MirTaggedPatternKind::Binding { name, pattern, .. }) => {
                bindings.push((name, input));
                self.test_pattern(id, pattern, input, miss, bindings, temporaries)?;
            }
            MirPatternKind::Tagged(MirTaggedPatternKind::Constructor { name, args }) => {
                let (storage, types) = self.variant_layout(id, input.ty, name)?;
                if args.len() != types.len() {
                    return Err(self.error(id, "コンストラクタとパターンの要素数が一致しません"));
                }
                let test = self.test_variant(input.value, storage, !args.is_empty());
                let yes = self.new_block();
                self.terminate(Terminator::Branch(test, yes, miss));
                self.block = yes;
                if args.is_empty() {
                    return Ok(());
                }
                let payload = self.borrow_variant_payload(input.value, storage, types[0]);
                for (index, (pattern, ty)) in args.iter().zip(types).enumerate() {
                    let value = if args.len() == 1 {
                        payload
                    } else {
                        let field = self.value(ScalarType::Boxed);
                        self.push(Operation::AggregateGet(
                            field,
                            AggregateKind::Tuple,
                            payload,
                            index,
                        ));
                        field
                    };
                    self.test_pattern(
                        id,
                        pattern,
                        MatchValue {
                            value,
                            ty,
                            boxed: true,
                        },
                        miss,
                        bindings,
                        temporaries,
                    )?;
                }
            }
            MirPatternKind::Tagged(MirTaggedPatternKind::Tuple { elements }) => {
                let ScalarType::Tuple(index) = input.ty else {
                    return Err(self.error(id, "タプルパターンの対象がタプル型ではありません"));
                };
                let types = self.module.types.tuples[index].clone();
                if elements.len() != types.len() {
                    return Err(self.error(id, "タプルパターンの要素数が一致しません"));
                }
                for (index, (pattern, ty)) in elements.iter().zip(types).enumerate() {
                    let element = self.match_field(input.value, AggregateKind::Tuple, index, ty);
                    self.test_pattern(id, pattern, element, miss, bindings, temporaries)?;
                }
            }
            MirPatternKind::Tagged(MirTaggedPatternKind::Record { fields, .. }) => {
                let ScalarType::Record(index) = input.ty else {
                    return Err(self.error(id, "レコードパターンの対象がレコード型ではありません"));
                };
                let mut keys = BTreeSet::new();
                for field in fields {
                    if !keys.insert(&field.key) {
                        return Err(self.error(id, "レコードパターンのフィールドが重複しています"));
                    }
                    let layout = &self.module.types.records[index];
                    let field_index = layout
                        .iter()
                        .position(|(name, _)| name == &field.key)
                        .ok_or_else(|| {
                            self.error(
                                id,
                                format!("レコードにフィールド {} がありません", field.key),
                            )
                        })?;
                    let field_value = self.match_field(
                        input.value,
                        AggregateKind::Record,
                        field_index,
                        layout[field_index].1,
                    );
                    if let Some(pattern) = &field.value {
                        self.test_pattern(id, pattern, field_value, miss, bindings, temporaries)?;
                    } else {
                        bindings.push((&field.key, field_value));
                    }
                }
            }
            MirPatternKind::Tagged(MirTaggedPatternKind::Literal { value }) => {
                let literal = self.literal(id, input.ty, value)?;
                if input.ty != ScalarType::Unit {
                    let value = self.unbox_match_value(input);
                    let test = self.value(ScalarType::Bool);
                    if input.ty == ScalarType::Str {
                        self.push(Operation::StringCall(
                            Some(test),
                            StringRuntime::RawEqual,
                            vec![value, literal],
                        ));
                    } else {
                        self.push(Operation::Compare(test, Comparison::Eq, value, literal));
                    }
                    let success = self.new_block();
                    self.terminate(Terminator::Branch(test, success, miss));
                    self.block = success;
                }
            }
            MirPatternKind::Tagged(MirTaggedPatternKind::Range {
                start,
                end,
                inclusive,
            }) => {
                if !matches!(input.ty, ScalarType::Int(_)) {
                    return Err(self.error(id, "この型の範囲パターンは未対応です"));
                }
                let value = self.unbox_match_value(input);
                for (bound, comparison) in [
                    (start, Comparison::Ge),
                    (
                        end,
                        if *inclusive {
                            Comparison::Le
                        } else {
                            Comparison::Lt
                        },
                    ),
                ] {
                    let Some(bound) = bound else { continue };
                    let MirPatternKind::Tagged(MirTaggedPatternKind::Literal { value: bound }) =
                        &bound.kind
                    else {
                        return Err(self.error(id, "範囲パターンの境界には整数リテラルが必要です"));
                    };
                    let bound = self.literal(id, input.ty, bound)?;
                    let test = self.value(ScalarType::Bool);
                    self.push(Operation::Compare(test, comparison, value, bound));
                    let success = self.new_block();
                    self.terminate(Terminator::Branch(test, success, miss));
                    self.block = success;
                }
            }
            MirPatternKind::Tagged(MirTaggedPatternKind::Or { variants }) => {
                self.test_pattern_choices(id, variants, input, miss, bindings, temporaries)?;
            }
            MirPatternKind::Tagged(MirTaggedPatternKind::Slice(slice)) => {
                self.test_array_pattern(id, slice, input, miss, bindings, temporaries)?;
            }
            MirPatternKind::Tagged(MirTaggedPatternKind::Regex { pattern }) => {
                self.check_type(id, input.ty, ScalarType::Str)?;
                let target = self.unbox_match_value(input);
                let table = reml_pattern_table::compile(pattern, reml_pattern_table::Unit::Scalar)
                    .map_err(|error| self.error(id, error.to_string()))?;
                let index = self.module.pattern_tables.len();
                self.module.pattern_tables.push(table);
                let test = self.value(ScalarType::Bool);
                self.push(Operation::RegexMatch(test, target, index));
                let success = self.new_block();
                self.terminate(Terminator::Branch(test, success, miss));
                self.block = success;
            }
        }
        Ok(())
    }

    fn test_pattern_choices<'p>(
        &mut self,
        id: usize,
        variants: &'p [MirPattern],
        input: MatchValue,
        miss: BlockId,
        bindings: &mut Vec<(&'p str, MatchValue)>,
        temporaries: &mut Vec<Slot>,
    ) -> Result<(), LowerError> {
        if variants.is_empty() {
            return Err(self.error(id, "選択パターンに選択肢がありません"));
        }
        let done = self.new_block();
        let mut slots = BTreeMap::new();
        for (index, variant) in variants.iter().enumerate() {
            let next = if index + 1 == variants.len() {
                miss
            } else {
                self.new_block()
            };
            let mut choices = Vec::new();
            self.test_pattern(id, variant, input, next, &mut choices, temporaries)?;
            let mut seen = BTreeSet::new();
            for (name, selected) in choices {
                if !seen.insert(name) {
                    return Err(
                        self.error(id, format!("選択パターンの束縛 {name} が重複しています"))
                    );
                }
                if index == 0 {
                    slots.insert(name, (selected.ty, self.slot(selected.ty)));
                }
                let Some(&(ty, slot)) = slots.get(name) else {
                    return Err(self.error(id, "選択肢の束縛名が一致しません"));
                };
                self.check_type(id, selected.ty, ty)?;
                let value = self.unbox_match_value(selected);
                self.push(Operation::Store(slot, value));
            }
            if seen.len() != slots.len() {
                return Err(self.error(id, "選択肢の束縛名が一致しません"));
            }
            self.terminate(Terminator::Jump(done));
            self.block = next;
        }
        self.block = done;
        for (name, (ty, slot)) in slots {
            bindings.push((
                name,
                MatchValue {
                    value: self.load(slot),
                    ty,
                    boxed: false,
                },
            ));
        }
        Ok(())
    }

    fn test_array_pattern<'p>(
        &mut self,
        id: usize,
        slice: &'p MirSlicePattern,
        input: MatchValue,
        miss: BlockId,
        bindings: &mut Vec<(&'p str, MatchValue)>,
        temporaries: &mut Vec<Slot>,
    ) -> Result<(), LowerError> {
        let Some((layout, element_ty)) = self.module.types.sequence_layout(input.ty) else {
            return Err(self.error(id, "列パターンの対象はリストか配列が必要です"));
        };
        let int = ScalarType::Int(INT64);
        let length = self.value(int);
        self.push(Operation::SequenceLength(length, input.value, layout));
        let required = self.constant((slice.head.len() + slice.tail.len()) as i64, int);
        let test = self.value(ScalarType::Bool);
        let comparison = if slice.rest.is_some() {
            Comparison::Ge
        } else {
            Comparison::Eq
        };
        self.push(Operation::Compare(test, comparison, length, required));
        let success = self.new_block();
        self.terminate(Terminator::Branch(test, success, miss));
        self.block = success;

        for (index, item) in slice.head.iter().chain(&slice.tail).enumerate() {
            let index = if index < slice.head.len() {
                self.constant(index as i64, int)
            } else {
                let offset =
                    self.constant((slice.head.len() + slice.tail.len() - index) as i64, int);
                let index = self.value(int);
                self.push(Operation::ScalarRuntimeCall(
                    index,
                    ScalarRuntime::SliceSubtract,
                    vec![length, offset],
                    Vec::new(),
                ));
                index
            };
            let value = self.value(ScalarType::Boxed);
            self.push(Operation::ArrayGet(
                value,
                input.value,
                index,
                match layout {
                    SequenceKind::Array => super::ArrayAccess::Pattern,
                    SequenceKind::List => super::ArrayAccess::ListPattern,
                },
            ));
            self.test_pattern(
                id,
                item,
                MatchValue {
                    value,
                    ty: element_ty,
                    boxed: true,
                },
                miss,
                bindings,
                temporaries,
            )?;
        }
        if let Some(name) = slice.rest.as_ref().and_then(|rest| rest.binding.as_deref()) {
            let value = self.value(input.ty);
            self.push(Operation::SequenceSlice(
                value,
                input.value,
                slice.head.len(),
                slice.tail.len(),
                layout,
            ));
            let owner = self.slot(input.ty);
            self.push(Operation::Store(owner, value));
            temporaries.push(owner);
            bindings.push((
                name,
                MatchValue {
                    value,
                    ty: input.ty,
                    boxed: false,
                },
            ));
        }
        Ok(())
    }

    fn release_pattern_temporaries(&mut self, temporaries: &[Slot]) {
        for slot in temporaries.iter().rev() {
            let value = self.load(*slot);
            self.release(value);
        }
    }

    fn match_field(
        &mut self,
        aggregate: Value,
        kind: AggregateKind,
        index: usize,
        ty: ScalarType,
    ) -> MatchValue {
        let value = self.value(ScalarType::Boxed);
        self.push(Operation::AggregateGet(value, kind, aggregate, index));
        MatchValue {
            value,
            ty,
            boxed: true,
        }
    }

    fn unbox_match_value(&mut self, input: MatchValue) -> Value {
        if !input.boxed || input.ty.is_aggregate() {
            input.value
        } else if input.ty == ScalarType::Unit {
            self.constant(0, input.ty)
        } else {
            let value = self.value(input.ty);
            self.push(Operation::Unbox(value, input.value));
            value
        }
    }

    fn bind_match_values(
        &mut self,
        id: usize,
        scope: &Scope,
        bindings: Vec<(&str, MatchValue)>,
    ) -> Result<(Scope, Vec<Slot>), LowerError> {
        let mut scope = scope.clone();
        let mut names = BTreeSet::new();
        let mut owned = Vec::new();
        // Borrow the payload until the tag check succeeds, then acquire an arm reference when binding.
        for (name, input) in bindings {
            if !names.insert(name) {
                return Err(self.error(id, "パターンの束縛名が重複しています"));
            }
            let value = self.unbox_match_value(input);
            let slot = self.slot(input.ty);
            if input.ty.is_owned() {
                self.retain(value);
                owned.push(slot);
            }
            self.push(Operation::Store(slot, value));
            scope.insert(
                name.to_string(),
                Binding {
                    slot,
                    ty: input.ty,
                    mutable: false,
                },
            );
        }
        Ok((scope, owned))
    }

    fn release_match_bindings(&mut self, bindings: &[Slot]) {
        for slot in bindings.iter().rev() {
            let value = self.load(*slot);
            self.release(value);
        }
    }
}
