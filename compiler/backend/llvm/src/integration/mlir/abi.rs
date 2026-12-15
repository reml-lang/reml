//! 公開 Reml 関数と C 呼び出しで許す署名を別々に検査する。
use super::super::{native_aot_externs, CParameterType, CReturnType, CScalarType};
use super::*;
use std::collections::BTreeMap;

pub(super) type Foreign = BTreeMap<String, Signature>;

fn reserved(symbol: &str) -> bool {
    symbol.starts_with("reml_")
        || symbol.starts_with("__reml_")
        || symbol.starts_with("std_u002E")
        || matches!(symbol, "main" | "inc_ref" | "dec_ref" | "mem_alloc")
}

pub(super) fn public_symbol(
    function: &Function,
    params: &[ValueType],
    result: &ValueType,
) -> Result<String, String> {
    fn scalar(ty: &ValueType) -> bool {
        matches!(
            ty,
            ValueType::Int(FixedIntegerType { bits: 32 | 64, .. }) | ValueType::F64
        )
    }
    let symbol = crate::codegen::sanitize_llvm_ident(&function.name);
    if reserved(&symbol)
        || !params.iter().all(scalar)
        || (*result != ValueType::Unit && !scalar(result))
    {
        return Err(format!(
            "公開関数 {} のシンボルまたは ABI は未対応です",
            function.name
        ));
    }
    Ok(format!("@{symbol}"))
}

fn c_scalar(ty: CScalarType) -> Option<ValueType> {
    match ty {
        CScalarType::Integer(i) if matches!(i.bits, 32 | 64) => Some(ValueType::Int(i)),
        CScalarType::Float64 => Some(ValueType::F64),
        _ => None,
    }
}

pub(super) fn foreign_functions(
    spec: &MirModuleSpec,
    target: &TargetMachine,
) -> Result<Foreign, String> {
    if spec.externs.is_empty() {
        return Ok(Foreign::new());
    }
    let functions = native_aot_externs(spec, target.triple)?;
    if spec.externs.iter().any(|decl| decl.varargs) {
        return Err("可変長引数の外部呼び出しは未対応です".into());
    }
    if functions.len() != spec.externs.len() {
        return Err("外部関数の宣言が重複しています".into());
    }
    functions
        .into_iter()
        .map(|(name, binding)| {
            let unsupported = || format!("外部関数 {name} の C ABI は未対応です");
            if binding.params.len() > 2 || reserved(&binding.symbol) {
                return Err(unsupported());
            }
            let params = binding
                .params
                .iter()
                .map(|p| match p {
                    CParameterType::Scalar(s) => c_scalar(*s),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()
                .ok_or_else(unsupported)?;
            let result = match binding.result {
                CReturnType::Void => ValueType::Unit,
                CReturnType::Scalar(s) => c_scalar(s).ok_or_else(unsupported)?,
                _ => return Err(unsupported()),
            };
            Ok((
                name,
                Signature {
                    public: false,
                    symbol: format!("@{}", binding.symbol),
                    params,
                    result,
                },
            ))
        })
        .collect()
}

fn parameters(signature: &Signature) -> String {
    signature
        .params
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

pub(super) fn declare(module: &mut String, functions: &Foreign) {
    let mut seen = HashSet::new();
    for signature in functions.values() {
        if seen.insert(&signature.symbol) {
            let result = if signature.result == ValueType::Unit {
                String::new()
            } else {
                format!(" -> {}", signature.result)
            };
            writeln!(
                module,
                "  llvm.func {}({}){result}",
                signature.symbol,
                parameters(signature)
            )
            .unwrap();
        }
    }
}

impl<'a> FunctionEmitter<'a, '_> {
    pub(super) fn foreign_call(
        &mut self,
        expr: &MirWireExpr,
        binding: &str,
        args: &[usize],
        locals: &Scope<'a>,
        expected: &ValueType,
    ) -> Emit<Option<Value>> {
        if !self.in_unsafe {
            return Err(self.error(expr, "外部呼び出しには unsafe が必要です"));
        }
        let signature = self
            .runtime
            .foreign
            .get(binding)
            .ok_or_else(|| self.error(expr, "外部関数の宣言がありません"))?
            .clone();
        if signature.params.len() != args.len() || signature.result != *expected {
            return Err(self.error(expr, "外部関数の署名が一致しません"));
        }
        let mut values = vec![];
        for (id, ty) in args.iter().zip(&signature.params) {
            let argument = self.value(*id, locals)?;
            if argument.ty != *ty {
                return Err(self.error(expr, "外部関数の引数型が一致しません"));
            }
            values.push(argument.to_string());
        }
        let call = format!(
            "llvm.call {}({}) : ({})",
            signature.symbol,
            values.join(", "),
            parameters(&signature)
        );
        if *expected == ValueType::Unit {
            self.line(format_args!("{call} -> ()"));
            Ok(None)
        } else {
            let result = self.fresh(expected.clone());
            self.line(format_args!("{result} = {call} -> {expected}"));
            Ok(Some(result))
        }
    }
}
