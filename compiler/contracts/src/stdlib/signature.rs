use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PrimitiveType {
    Unit,
    Bool,
    Int,
    Float,
    Char,
    String,
    Bytes,
    Never,
    Any,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TypeExpr {
    Primitive {
        primitive: PrimitiveType,
    },
    Variable {
        name: String,
    },
    Named {
        path: String,
        arguments: Vec<TypeExpr>,
    },
    Tuple {
        elements: Vec<TypeExpr>,
    },
    Record {
        fields: Vec<StructuralRecordField>,
    },
    Function {
        parameters: Vec<TypeExpr>,
        result: Box<TypeExpr>,
        effects: EffectSet,
    },
}

impl TypeExpr {
    pub fn primitive(primitive: PrimitiveType) -> Self {
        Self::Primitive { primitive }
    }

    pub fn variable(name: impl Into<String>) -> Self {
        Self::Variable { name: name.into() }
    }

    pub fn named(path: impl Into<String>, arguments: Vec<Self>) -> Self {
        Self::Named {
            path: path.into(),
            arguments,
        }
    }

    pub fn record(fields: Vec<StructuralRecordField>) -> Self {
        Self::Record { fields }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StructuralRecordField {
    pub name: String,
    pub ty: TypeExpr,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeParameter {
    pub name: String,
    pub constraints: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Parameter {
    pub name: String,
    pub ty: TypeExpr,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectSet {
    pub effects: Vec<String>,
    pub open_row: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Ownership {
    Copy,
    Owned,
    Borrowed,
    BorrowedMut,
    OpaqueHandle,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnershipContract {
    pub parameters: Vec<Ownership>,
    pub result: Ownership,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Signature {
    pub id: String,
    pub type_parameters: Vec<TypeParameter>,
    pub parameters: Vec<Parameter>,
    pub result: TypeExpr,
    pub effects: EffectSet,
    pub ownership: OwnershipContract,
}

impl Signature {
    pub fn validate(&self) -> Result<(), String> {
        self.validate_with_external_type_parameters(&[])
    }

    pub fn validate_with_external_type_parameters(
        &self,
        external_type_parameters: &[String],
    ) -> Result<(), String> {
        if self.id.trim().is_empty() {
            return Err("signature IDが空です".into());
        }
        if self.parameters.len() != self.ownership.parameters.len() {
            return Err(format!(
                "parameter count {}とownership count {}が一致しません",
                self.parameters.len(),
                self.ownership.parameters.len()
            ));
        }
        let mut type_parameters = external_type_parameters
            .iter()
            .cloned()
            .collect::<std::collections::BTreeSet<_>>();
        for parameter in &self.type_parameters {
            if parameter.name.trim().is_empty() || !type_parameters.insert(parameter.name.clone()) {
                return Err("type parameterが空または重複しています".into());
            }
        }
        let mut parameter_names = std::collections::BTreeSet::new();
        for parameter in &self.parameters {
            if parameter.name.trim().is_empty() || !parameter_names.insert(&parameter.name) {
                return Err("parameter名が空または重複しています".into());
            }
            validate_type_expr(&parameter.ty, &type_parameters)?;
        }
        validate_type_expr(&self.result, &type_parameters)?;

        let mut effects = std::collections::BTreeSet::new();
        if self
            .effects
            .effects
            .iter()
            .any(|effect| effect.trim().is_empty() || !effects.insert(effect))
        {
            return Err("effect名が空または重複しています".into());
        }
        if self.effects.open_row.as_deref().is_some_and(str::is_empty) {
            return Err("effect open rowが空です".into());
        }
        Ok(())
    }
}

fn validate_type_expr(
    ty: &TypeExpr,
    type_parameters: &std::collections::BTreeSet<String>,
) -> Result<(), String> {
    match ty {
        TypeExpr::Primitive { .. } => Ok(()),
        TypeExpr::Variable { name } => {
            if type_parameters.contains(name) {
                Ok(())
            } else {
                Err(format!("未宣言type variable: {name}"))
            }
        }
        TypeExpr::Named { path, arguments } => {
            if path.trim().is_empty() {
                return Err("named type pathが空です".into());
            }
            for argument in arguments {
                validate_type_expr(argument, type_parameters)?;
            }
            Ok(())
        }
        TypeExpr::Tuple { elements } => {
            for element in elements {
                validate_type_expr(element, type_parameters)?;
            }
            Ok(())
        }
        TypeExpr::Record { fields } => {
            let mut field_names = std::collections::BTreeSet::new();
            for field in fields {
                if field.name.trim().is_empty() || !field_names.insert(&field.name) {
                    return Err("record field名が空または重複しています".into());
                }
                validate_type_expr(&field.ty, type_parameters)?;
            }
            Ok(())
        }
        TypeExpr::Function {
            parameters,
            result,
            effects,
        } => {
            for parameter in parameters {
                validate_type_expr(parameter, type_parameters)?;
            }
            validate_type_expr(result, type_parameters)?;
            if effects
                .effects
                .iter()
                .any(|effect| effect.trim().is_empty())
            {
                return Err("function typeのeffect名が空です".into());
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signature_with_record(fields: Vec<StructuralRecordField>) -> Signature {
        Signature {
            id: "record-signature-v1".into(),
            type_parameters: vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            parameters: vec![Parameter {
                name: "row".into(),
                ty: TypeExpr::record(fields),
            }],
            result: TypeExpr::primitive(PrimitiveType::Unit),
            effects: EffectSet::default(),
            ownership: OwnershipContract {
                parameters: vec![Ownership::Borrowed],
                result: Ownership::Copy,
            },
        }
    }

    #[test]
    fn structural_records_validate_field_types_recursively() {
        signature_with_record(vec![StructuralRecordField {
            name: "input".into(),
            ty: TypeExpr::variable("T"),
        }])
        .validate()
        .unwrap();

        let error = signature_with_record(vec![StructuralRecordField {
            name: "input".into(),
            ty: TypeExpr::variable("U"),
        }])
        .validate()
        .unwrap_err();
        assert!(error.contains("未宣言type variable: U"));
    }

    #[test]
    fn structural_records_reject_empty_names_and_duplicate_fields() {
        for fields in [
            vec![StructuralRecordField {
                name: "".into(),
                ty: TypeExpr::variable("T"),
            }],
            vec![
                StructuralRecordField {
                    name: "input".into(),
                    ty: TypeExpr::variable("T"),
                },
                StructuralRecordField {
                    name: "input".into(),
                    ty: TypeExpr::variable("T"),
                },
            ],
        ] {
            assert!(signature_with_record(fields).validate().is_err());
        }
    }
}
