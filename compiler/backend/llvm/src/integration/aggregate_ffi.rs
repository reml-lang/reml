//! C コンパイラで値渡し・値返しの ABI を選ぶための境界関数を生成する。

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use reml_mir::c_scalar::{
    CFunctionPointer, CIntegerType, CObjectPointer, CReturnType, CScalarType,
};
use reml_contracts::target_layout::c_struct::{CStructDeclaration, CStructFieldType};

use super::{MirModuleSpec, SharedExternBinding};
use crate::type_mapping::TypeMappingContext;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AggregateValue {
    Scalar(CScalarType),
    Address(CObjectPointer),
    /// 関数の番地。
    FunctionPointer { nullable: bool },
    Struct(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AggregateCall {
    pub symbol: String,
    pub params: Vec<AggregateValue>,
    pub result: Option<AggregateValue>,
}

impl AggregateCall {
    pub fn describe(binding: &SharedExternBinding, structs: &[CStructDeclaration]) -> Option<Self> {
        if !binding.ownership_contracts.is_empty()
            || binding.ownership.is_some()
            || binding.varargs
            || !matches!(binding.calling_convention.as_deref(), None | Some("c"))
            || binding.abi != reml_mir::MirExternAbi::C
            || !c_identifier(&binding.symbol)
        {
            return None;
        }
        let resolve = |token: &str| {
            if let Some(scalar) = CScalarType::from_type_token(token) {
                Some(AggregateValue::Scalar(scalar))
            } else if let Some(address) = CObjectPointer::from_type_token(token) {
                Some(AggregateValue::Address(address))
            } else if let Some((_, nullable)) = CFunctionPointer::from_address_type_token(token) {
                Some(AggregateValue::FunctionPointer { nullable })
            } else {
                structs
                    .iter()
                    .find(|declaration| declaration.name == token)
                    .map(|declaration| AggregateValue::Struct(declaration.name.clone()))
            }
        };
        let params = binding
            .params
            .iter()
            .map(|param| resolve(&param.ty))
            .collect::<Option<Vec<_>>>()?;
        let result_token = binding.return_type.as_deref()?;
        let result = if CReturnType::from_type_token(result_token) == Some(CReturnType::Void) {
            None
        } else {
            Some(resolve(result_token)?)
        };
        std::iter::once(result.as_ref())
            .flatten()
            .chain(&params)
            .any(|value| matches!(value, AggregateValue::Struct(_)))
            .then(|| Self {
                symbol: binding.symbol.clone(),
                params,
                result,
            })
    }

    /// 境界関数の名前。同じ C 関数を別の型で呼ぶときは、型ごとに分ける。
    pub fn bridge_symbol(&self) -> String {
        let mut name = format!("__reml_c_value_{}", self.symbol);
        for value in self.result.iter().chain(&self.params) {
            name.push('_');
            name.push_str(&value.label());
        }
        if self.result.is_none() {
            name.push_str("_void");
        }
        name
    }
}

impl AggregateValue {
    /// 呼び出し規約を分ける目印。ポインタは、指す型が違っても同じ渡し方になる。
    fn label(&self) -> String {
        match self {
            Self::Scalar(CScalarType::Integer(integer)) => {
                format!("{}{}", if integer.signed { 'i' } else { 'u' }, integer.bits)
            }
            Self::Scalar(CScalarType::Float32) => "f32".into(),
            Self::Scalar(CScalarType::Float64) => "f64".into(),
            Self::Scalar(CScalarType::Bool) => "bool".into(),
            Self::Address(_) | Self::FunctionPointer { .. } => "ptr".into(),
            Self::Struct(name) => {
                let name = crate::codegen::sanitize_llvm_ident(name);
                format!("s{}{name}", name.len())
            }
        }
    }
}

fn c_identifier(name: &str) -> bool {
    let mut chars = name.bytes();
    chars
        .next()
        .is_some_and(|ch| ch == b'_' || ch.is_ascii_alphabetic())
        && chars.all(|ch| ch == b'_' || ch.is_ascii_alphanumeric())
}

fn scalar_c_type(scalar: CScalarType) -> String {
    match scalar {
        CScalarType::Integer(integer) => {
            let prefix = if integer.signed { "int" } else { "uint" };
            format!("{prefix}{}_t", integer.bits)
        }
        CScalarType::Float32 => "float".into(),
        CScalarType::Float64 => "double".into(),
        CScalarType::Bool => "_Bool".into(),
    }
}

fn address_c_type(target: &str, mutable: bool, names: &BTreeMap<&str, String>) -> String {
    let pointee = if let Some(ty) = names.get(target) {
        ty.clone()
    } else if let Some(integer) = CIntegerType::from_mir_token(target) {
        integer.c_name().into()
    } else if let Some(scalar) = CScalarType::from_type_token(target) {
        scalar_c_type(scalar)
    } else if let Some(pointer) = CObjectPointer::from_type_token(target) {
        address_c_type(&pointer.target, pointer.mutable, names)
    } else {
        "void".into()
    };
    let access = if mutable { "" } else { " const" };
    format!("{pointee}{access} *")
}

pub(super) fn source(
    module: &MirModuleSpec,
    mapping: &TypeMappingContext,
) -> Result<Option<String>, String> {
    let mut calls = BTreeMap::new();
    for binding in &module.externs {
        let Some(call) = AggregateCall::describe(binding, &module.c_structs) else {
            continue;
        };
        calls.entry(call.bridge_symbol()).or_insert(call);
    }
    if calls.is_empty() {
        return Ok(None);
    }
    let names = module
        .c_structs
        .iter()
        .enumerate()
        .map(|(index, declaration)| {
            (
                declaration.name.as_str(),
                format!("struct reml_c_type_{index}"),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let declarations = module
        .c_structs
        .iter()
        .map(|declaration| (declaration.name.as_str(), declaration))
        .collect::<BTreeMap<_, _>>();
    let mut written = BTreeSet::new();
    let mut output = "#include <stddef.h>\n#include <stdint.h>\n\n".to_owned();
    let symbols = calls.values().map(|call| &call.symbol).collect::<BTreeSet<_>>();
    if symbols.len() != calls.len() {
        // 同じ関数を別の型で呼ぶと、最適化が片方の型に揃えて値を壊すことがある。
        output.push_str("#pragma clang optimize off\n");
    }
    output.push_str(
        "#define REML_TEXT_(value) #value\n\
         #define REML_TEXT(value) REML_TEXT_(value)\n\
         #define REML_SYMBOL(name) __asm__(REML_TEXT(__USER_LABEL_PREFIX__) name)\n\n",
    );
    for name in names.values() {
        writeln!(output, "{name};").expect("String の書き込み");
    }
    for call in calls.values() {
        for value in call.params.iter().chain(&call.result) {
            if let AggregateValue::Struct(name) = value {
                append_structure(
                    name,
                    &declarations,
                    &names,
                    &mut written,
                    &mut output,
                    mapping,
                )?;
            }
        }
        append_shim(call, &names, &mut output);
    }
    Ok(Some(output))
}

fn append_structure<'a>(
    name: &'a str,
    declarations: &BTreeMap<&'a str, &'a CStructDeclaration>,
    names: &BTreeMap<&str, String>,
    written: &mut BTreeSet<&'a str>,
    output: &mut String,
    mapping: &TypeMappingContext,
) -> Result<(), String> {
    if !written.insert(name) {
        return Ok(());
    }
    let declaration = declarations
        .get(name)
        .ok_or_else(|| format!("構造体 `{name}` の宣言がありません"))?;
    let layout = &mapping
        .c_struct(name)
        .ok_or_else(|| format!("構造体 `{name}` の配置がありません"))?
        .0;
    let mut fields = Vec::with_capacity(declaration.fields.len());
    for (index, field) in declaration.fields.iter().enumerate() {
        let mut shape = &field.ty;
        let mut label = format!("f{index}");
        while let CStructFieldType::Array { element, length } = shape {
            write!(label, "[{length}]").expect("String の書き込み");
            shape = element;
        }
        let base = match shape {
            CStructFieldType::Scalar { scalar } => scalar_c_type(*scalar),
            CStructFieldType::CInteger { integer } => integer.c_name().into(),
            CStructFieldType::Pointer { target, mutable, .. } => address_c_type(target, *mutable, names),
            CStructFieldType::FunctionPointer { .. } => address_c_type("Unit", true, names),
            CStructFieldType::Struct { name } => {
                append_structure(name, declarations, names, written, output, mapping)?;
                names[name.as_str()].clone()
            }
            CStructFieldType::Array { .. } => unreachable!("配列の要素を取り出した"),
        };
        fields.push(format!("    {base} {label};"));
    }
    let ty = &names[name];
    writeln!(output, "{ty} {{\n{}\n}};", fields.join("\n")).expect("String の書き込み");
    writeln!(
        output,
        "_Static_assert(sizeof({ty}) == {}, \"C struct size\");",
        layout.value.size
    )
    .expect("String の書き込み");
    writeln!(
        output,
        "_Static_assert(_Alignof({ty}) == {}, \"C struct alignment\");",
        layout.value.alignment
    )
    .expect("String の書き込み");
    for (index, offset) in layout.field_offsets.iter().enumerate() {
        writeln!(
            output,
            "_Static_assert(offsetof({ty}, f{index}) == {offset}, \"C field offset\");"
        )
        .expect("String の書き込み");
    }
    Ok(())
}

fn append_shim(call: &AggregateCall, names: &BTreeMap<&str, String>, output: &mut String) {
    let c_type = |value: &AggregateValue| match value {
        AggregateValue::Scalar(scalar) => scalar_c_type(*scalar),
        AggregateValue::Address(pointer) => address_c_type(&pointer.target, pointer.mutable, names),
        AggregateValue::FunctionPointer { .. } => address_c_type("Unit", true, names),
        AggregateValue::Struct(name) => names[name.as_str()].clone(),
    };
    let result = call.result.as_ref().map_or_else(|| "void".into(), c_type);
    let params = call.params.iter().map(c_type).collect::<Vec<_>>();
    let original = if params.is_empty() {
        "void".into()
    } else {
        params.join(", ")
    };
    let bridge = call.bridge_symbol();
    let target = format!("{bridge}_target");
    writeln!(
        output,
        "extern {result} {target}({original}) REML_SYMBOL(\"{}\");",
        call.symbol
    )
    .expect("String の書き込み");
    let mut bridge_params = Vec::new();
    if call.result.is_some() {
        bridge_params.push("void *result".into());
    }
    bridge_params.extend(
        params
            .iter()
            .enumerate()
            .map(|(index, _)| format!("const void *p{index}")),
    );
    writeln!(
        output,
        "void {bridge}({}) {{",
        bridge_params.join(", ")
    )
    .expect("String の書き込み");
    for (index, ty) in params.iter().enumerate() {
        writeln!(
            output,
            "    {ty} a{index};\n    __builtin_memcpy(&a{index}, p{index}, sizeof(a{index}));"
        )
        .expect("String の書き込み");
    }
    let arguments = params
        .iter()
        .enumerate()
        .map(|(index, _)| format!("a{index}"))
        .collect::<Vec<_>>();
    if call.result.is_some() {
        writeln!(
            output,
            "    {result} value = {target}({});\n    __builtin_memcpy(result, &value, sizeof(value));",
            arguments.join(", ")
        )
        .expect("String の書き込み");
    } else {
        writeln!(output, "    {target}({});", arguments.join(", "))
            .expect("String の書き込み");
    }
    writeln!(output, "}}\n").expect("String の書き込み");
}
