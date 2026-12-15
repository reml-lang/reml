//! Shared mapping contract between Reml public types and WebAssembly Component Model WIT types.

use serde::{Deserialize, Serialize};

/// Version of the WIT boundary type mapping contract.
pub const WASM_COMPONENT_TYPE_CONTRACT_VERSION: &str = "reml.wit-types/0.2";

/// Reml types supported by the initial Component Model boundary.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RemlComponentType {
    Unit,
    Bool,
    Int,
    Float,
    Char,
    String,
    List {
        item: Box<Self>,
    },
    Tuple {
        items: Vec<Self>,
    },
    Named {
        name: String,
    },
    Option {
        item: Box<Self>,
    },
    Result {
        ok: Option<Box<Self>>,
        err: Option<Box<Self>>,
    },
    Pointer,
    Closure,
    Effect,
    Generic {
        parameter: String,
    },
    Resource {
        ownership: ResourceOwnership,
    },
}

/// WIT resource ownership. The initial lane rejects both ownership modes.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceOwnership {
    Own,
    Borrow,
}

/// Field in a named WIT type.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RemlComponentField {
    pub name: String,
    pub ty: RemlComponentType,
}

/// Case in a named WIT type.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RemlComponentCase {
    pub name: String,
    pub payload: Option<RemlComponentType>,
}

/// Named WIT declarations the initial lane can generate.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RemlComponentDeclaration {
    Record {
        name: String,
        fields: Vec<RemlComponentField>,
    },
    Variant {
        name: String,
        cases: Vec<RemlComponentCase>,
    },
    Enum {
        name: String,
        cases: Vec<String>,
    },
    Flags {
        name: String,
        flags: Vec<String>,
    },
}

/// Reports types that cannot cross the Component Model boundary using stable error codes.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct WitMappingError {
    pub code: String,
    pub path: String,
    pub message: String,
}

fn mapping_error(path: &str, kind: &str) -> WitMappingError {
    WitMappingError {
        code: "target.wasm.unsupported_wit_type".into(),
        path: path.into(),
        message: format!("{kind} cannot cross the initial WIT component boundary"),
    }
}

/// Deterministically maps Reml lower snake case identifiers to WIT kebab-case.
pub fn reml_name_to_wit(name: &str) -> Result<String, WitMappingError> {
    let valid = !name.is_empty()
        && !name.starts_with('_')
        && !name.ends_with('_')
        && !name.contains("__")
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        && name.as_bytes().first().is_some_and(u8::is_ascii_lowercase);
    if !valid {
        return Err(WitMappingError {
            code: "target.wasm.invalid_wit_name".into(),
            path: name.into(),
            message: "component boundary names must use lower snake_case".into(),
        });
    }
    Ok(name.replace('_', "-"))
}

impl RemlComponentType {
    /// Maps to an inline WIT type. `Unit` maps to `None` because the function has no result.
    pub fn to_wit_type(&self, path: &str) -> Result<Option<String>, WitMappingError> {
        let mapped = match self {
            Self::Unit => return Ok(None),
            Self::Bool => "bool".into(),
            Self::Int => "s64".into(),
            Self::Float => "f64".into(),
            Self::Char => "char".into(),
            Self::String => "string".into(),
            Self::List { item } => format!(
                "list<{}>",
                item.to_wit_type(&format!("{path}.item"))?
                    .ok_or_else(|| mapping_error(path, "unit list element"))?
            ),
            Self::Tuple { items } => {
                let mut mapped = Vec::with_capacity(items.len());
                for (index, item) in items.iter().enumerate() {
                    mapped.push(
                        item.to_wit_type(&format!("{path}.{index}"))?
                            .ok_or_else(|| mapping_error(path, "unit tuple element"))?,
                    );
                }
                format!("tuple<{}>", mapped.join(", "))
            }
            Self::Named { name } => reml_name_to_wit(name)?,
            Self::Option { item } => format!(
                "option<{}>",
                item.to_wit_type(&format!("{path}.some"))?
                    .ok_or_else(|| mapping_error(path, "unit option payload"))?
            ),
            Self::Result { ok, err } => {
                let ok = map_result_payload(ok.as_deref(), &format!("{path}.ok"))?;
                let err = map_result_payload(err.as_deref(), &format!("{path}.err"))?;
                format!("result<{ok}, {err}>")
            }
            Self::Pointer => return Err(mapping_error(path, "pointer")),
            Self::Closure => return Err(mapping_error(path, "closure")),
            Self::Effect => return Err(mapping_error(path, "effect")),
            Self::Generic { parameter } => {
                return Err(mapping_error(
                    path,
                    &format!("generic parameter {parameter}"),
                ))
            }
            Self::Resource { ownership } => {
                return Err(mapping_error(path, &format!("resource {ownership:?}")))
            }
        };
        Ok(Some(mapped))
    }
}

fn map_result_payload(
    payload: Option<&RemlComponentType>,
    path: &str,
) -> Result<String, WitMappingError> {
    match payload {
        None | Some(RemlComponentType::Unit) => Ok("_".into()),
        Some(ty) => ty
            .to_wit_type(path)?
            .ok_or_else(|| mapping_error(path, "unit result payload")),
    }
}

impl RemlComponentDeclaration {
    /// Renders WIT declarations with canonical names and rejects duplicate names.
    pub fn render_wit(&self) -> Result<String, WitMappingError> {
        match self {
            Self::Record { name, fields } => {
                let name = reml_name_to_wit(name)?;
                let mut seen = std::collections::BTreeSet::new();
                let mut body = Vec::new();
                for field in fields {
                    let wit_name = reml_name_to_wit(&field.name)?;
                    if !seen.insert(wit_name.clone()) {
                        return Err(mapping_error(&field.name, "duplicate record field"));
                    }
                    let ty = field
                        .ty
                        .to_wit_type(&format!("{name}.{wit_name}"))?
                        .ok_or_else(|| mapping_error(&field.name, "unit record field"))?;
                    body.push(format!("{wit_name}: {ty}"));
                }
                Ok(format!("record {name} {{ {} }}", body.join(", ")))
            }
            Self::Variant { name, cases } => {
                let name = reml_name_to_wit(name)?;
                let mut seen = std::collections::BTreeSet::new();
                let mut body = Vec::new();
                for case in cases {
                    let wit_name = reml_name_to_wit(&case.name)?;
                    if !seen.insert(wit_name.clone()) {
                        return Err(mapping_error(&case.name, "duplicate variant case"));
                    }
                    let rendered = match &case.payload {
                        None | Some(RemlComponentType::Unit) => wit_name,
                        Some(ty) => format!(
                            "{wit_name}({})",
                            ty.to_wit_type(&format!("{name}.{wit_name}"))?
                                .ok_or_else(|| mapping_error(&case.name, "unit variant payload"))?
                        ),
                    };
                    body.push(rendered);
                }
                Ok(format!("variant {name} {{ {} }}", body.join(", ")))
            }
            Self::Enum { name, cases } => render_names("enum", name, cases),
            Self::Flags { name, flags } => render_names("flags", name, flags),
        }
    }
}

fn render_names(kind: &str, name: &str, values: &[String]) -> Result<String, WitMappingError> {
    let name = reml_name_to_wit(name)?;
    let mut seen = std::collections::BTreeSet::new();
    let mut rendered = Vec::new();
    for value in values {
        let wit_name = reml_name_to_wit(value)?;
        if !seen.insert(wit_name.clone()) {
            return Err(mapping_error(value, &format!("duplicate {kind} case")));
        }
        rendered.push(wit_name);
    }
    Ok(format!("{kind} {name} {{ {} }}", rendered.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_structural_types_map_to_canonical_wit() {
        let ty = RemlComponentType::Result {
            ok: Some(Box::new(RemlComponentType::List {
                item: Box::new(RemlComponentType::String),
            })),
            err: Some(Box::new(RemlComponentType::Named {
                name: "parse_error".into(),
            })),
        };
        assert_eq!(
            ty.to_wit_type("return").unwrap().as_deref(),
            Some("result<list<string>, parse-error>")
        );
    }

    #[test]
    fn record_variant_enum_and_flags_render_with_kebab_names() {
        let record = RemlComponentDeclaration::Record {
            name: "source_span".into(),
            fields: vec![RemlComponentField {
                name: "start_byte".into(),
                ty: RemlComponentType::Int,
            }],
        };
        assert_eq!(
            record.render_wit().unwrap(),
            "record source-span { start-byte: s64 }"
        );
        let variant = RemlComponentDeclaration::Variant {
            name: "parse_result".into(),
            cases: vec![
                RemlComponentCase {
                    name: "ok".into(),
                    payload: Some(RemlComponentType::String),
                },
                RemlComponentCase {
                    name: "end_of_input".into(),
                    payload: None,
                },
            ],
        };
        assert_eq!(
            variant.render_wit().unwrap(),
            "variant parse-result { ok(string), end-of-input }"
        );
    }

    #[test]
    fn internal_and_unstable_types_fail_closed() {
        for ty in [
            RemlComponentType::Pointer,
            RemlComponentType::Closure,
            RemlComponentType::Effect,
            RemlComponentType::Generic {
                parameter: "T".into(),
            },
            RemlComponentType::Resource {
                ownership: ResourceOwnership::Borrow,
            },
        ] {
            assert_eq!(
                ty.to_wit_type("parameter").unwrap_err().code,
                "target.wasm.unsupported_wit_type"
            );
        }
    }

    #[test]
    fn boundary_names_require_lower_snake_case() {
        assert_eq!(reml_name_to_wit("read_file").unwrap(), "read-file");
        for name in ["ReadFile", "read-file", "_read", "read__file"] {
            assert_eq!(
                reml_name_to_wit(name).unwrap_err().code,
                "target.wasm.invalid_wit_name"
            );
        }
    }
}
