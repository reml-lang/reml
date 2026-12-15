//! Shared lowering for registering and releasing C callbacks and building signature descriptors.

use super::{LowerError, Lowerer, Operation, ScalarType, Scope, TypeTable, Value};
use reml_api_ids::StdApiId;
use reml_mir::c_scalar::{CFunctionPointer, C_CALLBACK_BIND, C_CALLBACK_FREE};

const BIND: StdApiId = StdApiId::from_canonical_path(C_CALLBACK_BIND);
const FREE: StdApiId = StdApiId::from_canonical_path(C_CALLBACK_FREE);
const SIGNATURE: StdApiId = StdApiId::from_canonical_path("std.interop.c.dsl.fn_sig");
const DOUBLE: StdApiId = StdApiId::from_canonical_path("std.interop.c.dsl.double");
const INT: StdApiId = StdApiId::from_canonical_path("std.interop.c.dsl.int");
const VOID: StdApiId = StdApiId::from_canonical_path("std.interop.c.dsl.void");
pub(super) const BORROW_SYMBOL: &str = "reml_extern_pointer_call_add_callback_v1";
pub(super) const FINISH_SYMBOL: &str = "reml_extern_pointer_call_finish_v2";

#[derive(Clone, Copy)]
pub(super) enum Api {
    Bind,
    Free,
    Signature,
    Double,
    Int,
    Void,
}

impl Api {
    pub(super) fn from_id(id: StdApiId) -> Option<Self> {
        match id {
            BIND => Some(Self::Bind),
            FREE => Some(Self::Free),
            SIGNATURE => Some(Self::Signature),
            DOUBLE => Some(Self::Double),
            INT => Some(Self::Int),
            VOID => Some(Self::Void),
            _ => None,
        }
    }

    pub(super) fn descriptor_constant(id: StdApiId) -> Option<Self> {
        match id {
            DOUBLE | INT | VOID => Self::from_id(id),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Descriptor {
    pub(super) data: usize,
    pub(super) arity: usize,
    pub(super) result: u8,
}

impl Descriptor {
    pub(super) fn new(strings: &mut Vec<String>, signature: &CFunctionPointer) -> Option<Self> {
        let (params, result) = signature.ffi_descriptor_tags()?;
        let data = strings.len();
        let arity = params.len();
        strings.push(String::from_utf8(params).ok()?);
        Some(Self {
            data,
            arity,
            result,
        })
    }
}

#[derive(Clone, Copy)]
pub(super) enum RuntimeCall {
    Bind(Descriptor),
    Free,
    Signature,
    Double,
    Int,
    Void,
}

impl RuntimeCall {
    pub(super) fn symbol(self) -> &'static str {
        match self {
            Self::Bind(_) => "reml_extern_callback_bind_v2",
            Self::Free => "reml_extern_callback_free_v2",
            Self::Signature => "reml_std_interop_c_dsl_fn_sig",
            Self::Double => "reml_std_interop_c_dsl_double",
            Self::Int => "reml_std_interop_c_dsl_int",
            Self::Void => "reml_std_interop_c_dsl_void",
        }
    }
}

impl TypeTable {
    fn is_ffi_parameter_list(&self, ty: ScalarType) -> bool {
        matches!(self.sequence_layout(ty), Some((_, ScalarType::FfiType)))
    }
}

impl Lowerer<'_> {
    pub(super) fn lower_callback_api(
        &mut self,
        id: usize,
        api: Api,
        args: &[usize],
        ty: ScalarType,
        scope: &Scope,
        depth: usize,
    ) -> Result<Value, LowerError> {
        let first_owner = self.owners.len();
        let mut arguments = Vec::with_capacity(args.len());
        let mut types = Vec::with_capacity(args.len());
        for &arg in args {
            let (value, ty) = self.expression(arg, scope, depth)?;
            self.track_temporary(value);
            arguments.push(value);
            types.push(ty);
        }
        let call = match (api, types.as_slice(), ty) {
            (
                Api::Bind,
                [ScalarType::Closure(_), ScalarType::FfiSignature, fallback],
                ScalarType::Result(layout),
            ) => {
                let closure = self.expr(args[0])?;
                let signature = CFunctionPointer::from_callable_type_token(&closure.ty)
                    .ok_or_else(|| self.error(id, "C コールバックの関数署名が未対応です"))?;
                let fallback_type = &self.expr(args[2])?.ty;
                if !CFunctionPointer::from_signature([], fallback_type)
                    .is_some_and(|value| value.result == signature.result)
                {
                    return Err(self.error(id, "コールバックの失敗時の戻り値型が一致しません"));
                }
                arguments[2] = self.box_field(arguments[2], *fallback);
                self.track_temporary(arguments[2]);
                let owner = self.module.types.callback_handle(signature.clone());
                if self.module.types.results[layout] != [owner, ScalarType::FfiError] {
                    return Err(self.error(id, "コールバックのハンドルに必要な型が一致しません"));
                }
                let tags = Descriptor::new(&mut self.module.strings, &signature)
                    .ok_or_else(|| self.error(id, "C コールバックの ABI 記述子が無効です"))?;
                RuntimeCall::Bind(tags)
            }
            (Api::Free, [ScalarType::CallbackHandle(_)], ScalarType::Result(layout))
                if self.module.types.results[layout]
                    == [ScalarType::Unit, ScalarType::FfiError] =>
            {
                RuntimeCall::Free
            }
            (
                Api::Signature,
                [params, ScalarType::FfiType, ScalarType::Bool],
                ScalarType::FfiSignature,
            ) if self.module.types.is_ffi_parameter_list(*params) => RuntimeCall::Signature,
            (Api::Double, [], ScalarType::FfiType) => RuntimeCall::Double,
            (Api::Int, [], ScalarType::FfiType) => RuntimeCall::Int,
            (Api::Void, [], ScalarType::FfiType) => RuntimeCall::Void,
            _ => return Err(self.error(id, "C コールバック API の引数または戻り値型が不正です")),
        };
        let result = self.value(ty);
        self.push(Operation::CallbackRuntime(result, call, arguments));
        self.release_owners(first_owner..self.owners.len());
        self.owners.truncate(first_owner);
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fn_sig_accepts_ffi_type_lists_and_legacy_arrays_only() {
        let mut types = TypeTable::default();
        for (token, accepted) in [
            ("List<FfiType>", true),
            ("Array<FfiType>", true),
            ("List<i32>", false),
            ("Array<i32>", false),
            ("Vec<FfiType>", false),
            ("FfiType", false),
        ] {
            let ty = types.parse(token, 0).unwrap();
            assert_eq!(types.is_ffi_parameter_list(ty), accepted, "{token}");
        }
    }
}
