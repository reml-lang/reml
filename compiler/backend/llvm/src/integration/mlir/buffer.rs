//! Buffer の走査で使う読み取り借用と格納操作を既存ランタイムに接続する。

use super::*;
use reml_mir::BUFFER_READ_BORROW_SYMBOL;
use reml_contracts::stdlib::v3::{BUFFER_GET, BUFFER_LEN, BUFFER_NEW, BUFFER_SET};

const NEW: StdApiId = StdApiId::from_canonical_path(BUFFER_NEW);
const LEN: StdApiId = StdApiId::from_canonical_path(BUFFER_LEN);
const GET: StdApiId = StdApiId::from_canonical_path(BUFFER_GET);
const SET: StdApiId = StdApiId::from_canonical_path(BUFFER_SET);
const NEW_SYMBOL: &str = "reml_buffer_from_list_checked_v2";
const LEN_SYMBOL: &str = "reml_buffer_len_checked_v1";
const GET_SYMBOL: &str = "reml_buffer_get_checked_v1";
const SET_SYMBOL: &str = "reml_buffer_set_checked_v1";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Operation {
    New,
    ReadBorrow,
    Len,
    Get,
    Set,
}

impl Operation {
    pub(super) fn from_id(id: Option<StdApiId>) -> Option<Self> {
        match id {
            Some(NEW) => Some(Self::New),
            Some(LEN) => Some(Self::Len),
            Some(GET) => Some(Self::Get),
            Some(SET) => Some(Self::Set),
            _ => None,
        }
    }
}

pub(super) fn declare_runtime(module: &mut String) {
    for (symbol, signature) in [
        (NEW_SYMBOL, "(!llvm.ptr) -> !llvm.ptr"),
        (BUFFER_READ_BORROW_SYMBOL, "(!llvm.ptr) -> !llvm.ptr"),
        (LEN_SYMBOL, "(!llvm.ptr) -> i64"),
        (GET_SYMBOL, "(!llvm.ptr, i64) -> !llvm.ptr"),
        (SET_SYMBOL, "(!llvm.ptr, i64, !llvm.ptr)"),
    ] {
        writeln!(module, "  llvm.func @{symbol}{signature}").unwrap();
    }
}

impl<'a> FunctionEmitter<'a, '_> {
    pub(super) fn buffer_operation(
        &self,
        expr: &MirWireExpr,
        callee: &MirWireExpr,
    ) -> Emit<Option<Operation>> {
        let name = match &callee.kind {
            MirWireExprKind::Identifier { ident } => ident["name"].as_str(),
            _ => None,
        };
        if let Some(operation) = Operation::from_id(expr.std_api_id) {
            self.check_expression_contract(callee)?;
            if name.is_none() || callee.std_api_id != expr.std_api_id {
                return Err(self.error(expr, "Buffer の呼び出し先が一致しません"));
            }
            return Ok(Some(operation));
        }
        if expr.std_api_id.is_none()
            && name == Some(BUFFER_READ_BORROW_SYMBOL)
            && !self.signatures.contains_key(BUFFER_READ_BORROW_SYMBOL)
        {
            self.check_expression_contract(callee)?;
            return Ok(Some(Operation::ReadBorrow));
        }
        Ok(None)
    }

    pub(super) fn buffer_value(
        &mut self,
        expr: &MirWireExpr,
        ty: &ValueType,
        operation: Operation,
        args: &[usize],
        locals: &Scope<'a>,
    ) -> Emit<Value> {
        self.runtime.buffer = true;
        let result = self.fresh(ty.clone());
        match (operation, args) {
            (Operation::New, [items]) => {
                let items = self.value(*items, locals)?;
                if !matches!((&items.ty, ty), (ValueType::List(item), ValueType::Buffer(element)) if item == element)
                {
                    return Err(self.error(expr, "Buffer を作る List の要素型が一致しません"));
                }
                self.call_buffer_unary(NEW_SYMBOL, &items, &result);
            }
            (Operation::ReadBorrow, [owner]) => {
                let owner = self.buffer_argument(*owner, locals)?;
                if &owner.ty != ty {
                    return Err(self.error(expr, "Buffer の読み取り借用の型が一致しません"));
                }
                // 借用ハンドルを走査全体のスコープで保持し、最後の解放で読み取り借用を終える。
                self.call_buffer_unary(BUFFER_READ_BORROW_SYMBOL, &owner, &result);
            }
            (Operation::Len, [owner]) if *ty == I64 => {
                let owner = self.buffer_argument(*owner, locals)?;
                self.call_buffer_unary(LEN_SYMBOL, &owner, &result);
            }
            (Operation::Get, [owner, index]) => {
                let owner = self.buffer_argument(*owner, locals)?;
                let index = self.value(*index, locals)?;
                if index.ty != I64
                    || !matches!(&owner.ty, ValueType::Buffer(element) if element.as_ref() == ty)
                {
                    return Err(self.error(expr, "Buffer の要素型または添字の型が一致しません"));
                }
                self.checked_runtime_call(|emitter| {
                    emitter.line(format_args!(
                        "{result} = llvm.call @{GET_SYMBOL}({owner}, {index}) : (!llvm.ptr, i64) -> !llvm.ptr"
                    ));
                });
                let value = self.unbox_runtime_value(result.clone());
                self.line(format_args!(
                    "llvm.call @dec_ref({result}) : (!llvm.ptr) -> ()"
                ));
                return Ok(value);
            }
            _ => {
                return Err(self.error(expr, "Buffer の読み取り・生成の型または引数が一致しません"))
            }
        }
        Ok(self.track_managed(result))
    }

    fn call_buffer_unary(&mut self, symbol: &str, owner: &Value, result: &Value) {
        self.checked_runtime_call(|emitter| {
            emitter.line(format_args!(
                "{result} = llvm.call @{symbol}({owner}) : (!llvm.ptr) -> {}",
                result.ty
            ));
        });
    }

    pub(super) fn buffer_set(
        &mut self,
        expr: &MirWireExpr,
        callee: usize,
        args: &[usize],
        locals: &Scope<'a>,
    ) -> Emit<()> {
        self.buffer_operation(expr, self.expression(callee)?)?;
        let [owner, index, value] = args else {
            return Err(self.error(expr, "Buffer の書き込みにはバッファ・添字・値が必要です"));
        };
        let owner = self.buffer_argument(*owner, locals)?;
        let index = self.value(*index, locals)?;
        let value = self.value(*value, locals)?;
        if index.ty != I64
            || !matches!(&owner.ty, ValueType::Buffer(element) if **element == value.ty)
        {
            return Err(self.error(
                expr,
                "Buffer の書き込みの要素型または添字の型が一致しません",
            ));
        }
        self.runtime.buffer = true;
        let (boxed, owns_box) = self.box_runtime_value(&value);
        self.checked_runtime_call(|emitter| {
            emitter.line(format_args!(
                "llvm.call @{SET_SYMBOL}({owner}, {index}, {boxed}) : (!llvm.ptr, i64, !llvm.ptr) -> ()"
            ));
            if owns_box {
                emitter.line(format_args!("llvm.call @dec_ref({boxed}) : (!llvm.ptr) -> ()"));
            }
        });
        Ok(())
    }

    fn buffer_argument(&mut self, id: usize, locals: &Scope<'a>) -> Emit<Value> {
        let expr = self.expression(id)?;
        if let Some(referent) = expr
            .ty
            .strip_prefix("&write ")
            .or_else(|| expr.ty.strip_prefix('&'))
        {
            self.check_expression_contract(expr)?;
            let referent = TypeParser::new(self.sum_types)
                .parse(referent)
                .map_err(|message| self.error(expr, message))?;
            let owner = self.load_local(expr, locals)?;
            if matches!(referent, ValueType::Buffer(_)) && owner.ty == referent {
                return Ok(owner);
            }
        } else {
            let owner = self.value(id, locals)?;
            if matches!(owner.ty, ValueType::Buffer(_)) {
                return Ok(owner);
            }
        }
        Err(self.error(expr, "格納操作には Buffer のハンドルが必要です"))
    }
}
