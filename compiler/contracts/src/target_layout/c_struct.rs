//! C 構造体の型記述と、対象 ABI のスカラー配置に基づく共通の配置計算。

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use reml_mir::c_scalar::{CFunctionPointer, CIntegerDataModel, CIntegerType, CObjectPointer, CScalarType};

use super::PhysicalTargetLayoutError;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CStructDeclaration {
    pub name: String,
    pub fields: Vec<CStructField>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CStructField {
    pub name: String,
    pub ty: CStructFieldType,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CStructFieldType {
    Scalar {
        scalar: CScalarType,
    },
    CInteger {
        integer: CIntegerType,
    },
    Pointer {
        target: String,
        mutable: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        nullable: bool,
    },
    /// `FnPtr` の番地。`signature` は `FnPtr<引数, 戻り値>` の型名。
    FunctionPointer {
        signature: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        nullable: bool,
    },
    Array {
        element: Box<Self>,
        length: u64,
    },
    Struct {
        name: String,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CValueLayout {
    pub size: u64,
    pub alignment: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CStructLayout {
    pub value: CValueLayout,
    pub field_offsets: Vec<u64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CStructDescription {
    pub name: String,
    pub size: u64,
    pub alignment: u64,
    pub fields: Vec<CStructFieldPlacement>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CStructFieldPlacement {
    pub name: String,
    pub ty: String,
    pub offset: u64,
}

pub fn describe(name: &str, fields: &[CStructField], layout: &CStructLayout) -> CStructDescription {
    CStructDescription {
        name: name.into(),
        size: layout.value.size,
        alignment: layout.value.alignment,
        fields: fields
            .iter()
            .zip(&layout.field_offsets)
            .map(|(field, offset)| CStructFieldPlacement {
                name: field.name.clone(),
                ty: field.ty.source_token(),
                offset: *offset,
            })
            .collect(),
    }
}

impl CStructFieldType {
    pub fn physical_scalar(
        &self,
        c_integer_model: Option<CIntegerDataModel>,
    ) -> Option<CScalarType> {
        match self {
            Self::Scalar { scalar } => Some(*scalar),
            Self::CInteger { integer } => {
                Some(CScalarType::Integer(c_integer_model?.integer(*integer)))
            }
            _ => None,
        }
    }

    /// 番地を1つ置く欄なら、null を許すかを返す。
    pub fn address_nullability(&self) -> Option<bool> {
        match self {
            Self::Pointer { nullable, .. } | Self::FunctionPointer { nullable, .. } => {
                Some(*nullable)
            }
            _ => None,
        }
    }

    pub fn matches_source_token(&self, token: &str) -> bool {
        let token = token.trim();
        match self {
            Self::Scalar { scalar } => CScalarType::from_type_token(token) == Some(*scalar),
            Self::CInteger { integer } => CIntegerType::from_mir_token(token) == Some(*integer),
            Self::Pointer {
                target,
                mutable,
                nullable,
            } => CObjectPointer {
                target: target.clone(),
                mutable: *mutable,
                nullable: *nullable,
            }
            .accepts_type_token(token),
            Self::FunctionPointer {
                signature,
                nullable,
            } => CFunctionPointer::from_type_token(signature).is_some_and(|signature| {
                CFunctionPointer::from_address_type_token(token) == Some((signature, *nullable))
            }),
            Self::Struct { name } => token == name,
            Self::Array { element, length } => token
                .strip_prefix('[')
                .and_then(|token| token.strip_suffix(']'))
                .and_then(|token| token.rsplit_once(';'))
                .is_some_and(|(ty, count)| {
                    count.trim().parse::<u64>() == Ok(*length) && element.matches_source_token(ty)
                }),
        }
    }

    fn source_token(&self) -> String {
        match self {
            Self::Scalar {
                scalar: CScalarType::Integer(integer),
            } => {
                let prefix = if integer.signed { 'i' } else { 'u' };
                format!("{prefix}{}", integer.bits)
            }
            Self::Scalar {
                scalar: CScalarType::Float32,
            } => "f32".into(),
            Self::Scalar {
                scalar: CScalarType::Float64,
            } => "f64".into(),
            Self::Scalar {
                scalar: CScalarType::Bool,
            } => "bool".into(),
            Self::CInteger { integer } => integer.source_name().into(),
            Self::Pointer {
                target,
                mutable,
                nullable,
            } => CObjectPointer {
                target: target.clone(),
                mutable: *mutable,
                nullable: *nullable,
            }
            .type_token(),
            Self::FunctionPointer {
                signature,
                nullable: false,
            } => signature.clone(),
            Self::FunctionPointer { signature, .. } => format!("Option<{signature}>"),
            Self::Struct { name } => name.clone(),
            Self::Array { element, length } => format!("[{}; {length}]", element.source_token()),
        }
    }
}

/// MIR 内部で配置記述を参照する識別子。
pub fn description_name(type_name: &str) -> String {
    format!("type(MemoryLayout<{type_name}>)::repr_c")
}

pub fn description_target(identifier: &str) -> Option<&str> {
    identifier
        .strip_prefix("type(MemoryLayout<")?
        .strip_suffix(">)::repr_c")
}

/// 両方の記述がレイアウトと一致するかを比較する公開操作の内部名。
pub const VALIDATE_C_STRUCT_LAYOUT: &str = "$std.interop.c.struct.validate_layout";

/// 宣言順に配置し、入れ子と配列の要素を同じ対象 ABI で検証する。
pub fn resolve_layouts(
    declarations: &[CStructDeclaration],
    c_integer_model: Option<CIntegerDataModel>,
    pointer_layout: CValueLayout,
    scalar_layout: impl Fn(CScalarType) -> Option<CValueLayout>,
) -> Result<BTreeMap<String, CStructLayout>, PhysicalTargetLayoutError> {
    let mut resolver = Resolver {
        declarations: BTreeMap::new(),
        active: HashSet::new(),
        layouts: BTreeMap::new(),
        c_integer_model,
        pointer_layout,
        scalar_layout,
    };
    for declaration in declarations {
        if declaration.name.is_empty()
            || resolver
                .declarations
                .insert(declaration.name.as_str(), declaration)
                .is_some()
        {
            return Err(invalid(format!(
                "構造体の名前が空か重複しています: {}",
                declaration.name
            )));
        }
    }
    for declaration in declarations {
        resolver.resolve(&declaration.name)?;
    }
    Ok(resolver.layouts)
}

/// MIR の構築命令と宣言を照合する。型名、フィールド名、初期化式の型を検査する。
pub fn validate_constructions<'a>(
    declarations: &[CStructDeclaration],
    bodies: impl IntoIterator<Item = &'a [reml_mir::MirWireExpr]>,
) -> Result<(), PhysicalTargetLayoutError> {
    use reml_mir::MirWireExprKind;

    let by_name = declarations
        .iter()
        .map(|declaration| (declaration.name.as_str(), declaration))
        .collect::<BTreeMap<_, _>>();
    for expressions in bodies {
        let mut by_id = None;
        for expression in expressions {
            let MirWireExprKind::Record {
                fields, c_struct, ..
            } = &expression.kind
            else {
                continue;
            };
            let Some(declaration) = by_name.get(expression.ty.as_str()) else {
                if *c_struct {
                    return Err(invalid(format!(
                        "構造体 `{}` の配置宣言がありません",
                        expression.ty
                    )));
                }
                continue;
            };
            if !*c_struct {
                return Err(invalid(format!(
                    "構造体 `{}` の MIR に値の種類がありません",
                    expression.ty
                )));
            }
            let by_id = by_id.get_or_insert_with(|| {
                expressions
                    .iter()
                    .map(|expr| (expr.id, &expr.ty))
                    .collect::<HashMap<_, _>>()
            });
            let provided = fields
                .iter()
                .map(|field| (field.name.as_str(), field.value))
                .collect::<HashMap<_, _>>();
            if fields.len() != declaration.fields.len() || fields.len() != provided.len() {
                return Err(invalid(format!(
                    "構造体 `{}` のフィールドが配置宣言と一致しません",
                    expression.ty
                )));
            }
            for field in &declaration.fields {
                let initializer = provided
                    .get(field.name.as_str())
                    .and_then(|id| by_id.get(id));
                if !initializer
                    .is_some_and(|ty| ty.as_str() == "Never" || field.ty.matches_source_token(ty))
                {
                    return Err(invalid(format!(
                        "構造体 `{}.{}` の初期化式が配置宣言と一致しません",
                        expression.ty, field.name
                    )));
                }
            }
        }
    }
    Ok(())
}

struct Resolver<'a, F> {
    declarations: BTreeMap<&'a str, &'a CStructDeclaration>,
    active: HashSet<&'a str>,
    layouts: BTreeMap<String, CStructLayout>,
    c_integer_model: Option<CIntegerDataModel>,
    pointer_layout: CValueLayout,
    scalar_layout: F,
}

impl<F> Resolver<'_, F>
where
    F: Fn(CScalarType) -> Option<CValueLayout>,
{
    fn resolve(&mut self, name: &str) -> Result<CValueLayout, PhysicalTargetLayoutError> {
        if let Some(layout) = self.layouts.get(name) {
            return Ok(layout.value);
        }
        let declaration = *self
            .declarations
            .get(name)
            .ok_or_else(|| invalid(format!("構造体 `{name}` の配置宣言がありません")))?;
        if declaration.fields.is_empty() || !self.active.insert(&declaration.name) {
            return Err(invalid(format!("構造体 `{name}` の配置が空か再帰的です")));
        }

        let mut names = HashSet::new();
        let mut field_offsets = Vec::with_capacity(declaration.fields.len());
        let mut end = 0_u64;
        let mut alignment = 1;
        let overflow = || invalid(format!("構造体 `{name}` の配置が範囲を超えました"));
        for field in &declaration.fields {
            if field.name.is_empty() || !names.insert(field.name.as_str()) {
                return Err(invalid(format!(
                    "構造体 `{name}` のフィールド名が空か重複しています: {}",
                    field.name
                )));
            }
            let field_layout = self.field_layout(&field.ty)?;
            alignment = alignment.max(field_layout.alignment);
            let offset = end
                .checked_next_multiple_of(field_layout.alignment)
                .ok_or_else(overflow)?;
            field_offsets.push(offset);
            end = offset.checked_add(field_layout.size).ok_or_else(overflow)?;
        }
        let size = end
            .checked_next_multiple_of(alignment)
            .ok_or_else(overflow)?;
        let value = CValueLayout { size, alignment };
        self.active.remove(declaration.name.as_str());
        self.layouts.insert(
            name.to_owned(),
            CStructLayout {
                value,
                field_offsets,
            },
        );
        Ok(value)
    }

    fn field_layout(
        &mut self,
        ty: &CStructFieldType,
    ) -> Result<CValueLayout, PhysicalTargetLayoutError> {
        match ty {
            CStructFieldType::Scalar { .. } | CStructFieldType::CInteger { .. } => {
                let scalar = ty.physical_scalar(self.c_integer_model).ok_or_else(|| {
                    invalid(format!(
                        "対象 C ABI の整数型を確定できません: {}",
                        ty.source_token()
                    ))
                })?;
                if scalar.ffi_descriptor_tag().is_none() {
                    return Err(invalid(format!(
                        "構造体で未対応の C スカラー型です: {scalar:?}"
                    )));
                }
                (self.scalar_layout)(scalar)
                    .filter(|layout| {
                        layout.size == scalar.byte_size()
                            && layout.alignment.is_power_of_two()
                            && layout.size.is_multiple_of(layout.alignment)
                    })
                    .ok_or_else(|| {
                        invalid(format!("C スカラー型の配置を確定できません: {scalar:?}"))
                    })
            }
            CStructFieldType::Pointer { .. } | CStructFieldType::FunctionPointer { .. } => {
                Ok(self.pointer_layout)
            }
            CStructFieldType::Array { element, length } => {
                let element = self.field_layout(element)?;
                let size = element
                    .size
                    .checked_mul(*length)
                    .filter(|size| *size != 0)
                    .ok_or_else(|| invalid("C 構造体の配列のサイズが 0 か範囲外です".into()))?;
                Ok(CValueLayout {
                    size,
                    alignment: element.alignment,
                })
            }
            CStructFieldType::Struct { name } => self.resolve(name),
        }
    }
}

fn invalid(message: String) -> PhysicalTargetLayoutError {
    PhysicalTargetLayoutError::InvalidField(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(name: &str, token: &str) -> CStructField {
        CStructField {
            name: name.into(),
            ty: CStructFieldType::Scalar {
                scalar: CScalarType::from_type_token(token).unwrap(),
            },
        }
    }

    fn scalar_layout(scalar: CScalarType) -> Option<CValueLayout> {
        let size = scalar.byte_size();
        Some(CValueLayout {
            size,
            alignment: size,
        })
    }

    const POINTER_LAYOUT: CValueLayout = CValueLayout {
        size: 8,
        alignment: 8,
    };

    #[test]
    fn retains_declaration_order_and_array_stride() {
        let declarations = [
            CStructDeclaration {
                name: "Reading".into(),
                fields: vec![field("z", "u8"), field("value", "u32"), field("a", "u8")],
            },
            CStructDeclaration {
                name: "Packet".into(),
                fields: vec![
                    field("count", "u16"),
                    CStructField {
                        name: "readings".into(),
                        ty: CStructFieldType::Array {
                            element: Box::new(CStructFieldType::Struct {
                                name: "Reading".into(),
                            }),
                            length: 2,
                        },
                    },
                ],
            },
        ];
        let layouts = resolve_layouts(&declarations, None, POINTER_LAYOUT, scalar_layout).unwrap();
        assert_eq!(
            layouts["Reading"],
            CStructLayout {
                value: CValueLayout {
                    size: 12,
                    alignment: 4
                },
                field_offsets: vec![0, 4, 8]
            }
        );
        assert_eq!(
            layouts["Packet"],
            CStructLayout {
                value: CValueLayout {
                    size: 28,
                    alignment: 4
                },
                field_offsets: vec![0, 4]
            }
        );
    }

    #[test]
    fn rejects_incomplete_or_unrepresentable_layouts() {
        for ty in [
            CStructFieldType::Struct {
                name: "Unknown".into(),
            },
            CStructFieldType::Struct {
                name: "Packet".into(),
            },
            CStructFieldType::Array {
                element: Box::new(field("item", "u32").ty),
                length: 0,
            },
            CStructFieldType::Array {
                element: Box::new(field("item", "u32").ty),
                length: u64::MAX,
            },
        ] {
            let declaration = CStructDeclaration {
                name: "Packet".into(),
                fields: vec![CStructField {
                    name: "item".into(),
                    ty,
                }],
            };
            assert!(resolve_layouts(&[declaration], None, POINTER_LAYOUT, scalar_layout).is_err());
        }
    }

    #[test]
    fn recursive_pointer_fields_follow_the_target_pointer_layout() {
        for (nullable, expected) in [(true, "Option<CMutPtr<Node>>"), (false, "CMutPtr<Node>")] {
            let declaration = CStructDeclaration {
                name: "Node".into(),
                fields: vec![
                    field("value", "i32"),
                    CStructField {
                        name: "next".into(),
                        ty: CStructFieldType::Pointer {
                            target: "Node".into(),
                            mutable: true,
                            nullable,
                        },
                    },
                ],
            };
            for width in [4, 8] {
                let pointer = CValueLayout {
                    size: width,
                    alignment: width,
                };
                let layouts = resolve_layouts(
                    std::slice::from_ref(&declaration),
                    None,
                    pointer,
                    scalar_layout,
                )
                .unwrap();
                let node = &layouts["Node"];
                assert_eq!(node.value.size, 2 * width);
                assert_eq!(node.value.alignment, width);
                assert_eq!(node.field_offsets, [0, width]);
                assert_eq!(
                    describe("Node", &declaration.fields, node).fields[1].ty,
                    expected
                );
            }
        }
    }
}
