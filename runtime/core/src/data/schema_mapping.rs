//! スキーマ間の対応表を検証し、再利用可能な変換にする。

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::{Field, Schema, SchemaDataType};

pub fn parse_pairs(description: &str) -> Result<Vec<(&str, &str)>, &'static str> {
    let mut pairs = Vec::new();
    let mut sources = BTreeSet::new();
    let mut targets = BTreeSet::new();
    for clause in description.split(',') {
        let Some((source, target)) = clause.split_once("->") else {
            return Err("data.schema.mapping.invalid_syntax");
        };
        let (source, target) = (source.trim(), target.trim());
        if source.is_empty() || target.is_empty() || target.contains("->") {
            return Err("data.schema.mapping.invalid_syntax");
        }
        if !sources.insert(source) || !targets.insert(target) {
            return Err("data.schema.mapping.duplicate_field");
        }
        pairs.push((source, target));
    }
    Ok(pairs)
}

pub fn validate_fields(
    from: &Schema,
    to: &Schema,
    pairs: &[(&str, &str)],
) -> Result<(), &'static str> {
    for &(source, target) in pairs {
        if !from.fields.contains_key(source) {
            return Err("data.schema.mapping.source_missing");
        }
        if !to.fields.contains_key(target) {
            return Err("data.schema.mapping.target_missing");
        }
    }
    if from.fields.is_empty() || to.fields.is_empty() {
        return Err("data.schema.mapping.empty_schema");
    }
    Ok(())
}

#[derive(Debug)]
pub struct ValidatedMapping {
    steps: Vec<Step>,
    defaults: Map<String, Value>,
}

#[derive(Debug)]
struct Step {
    source: String,
    input_type: SchemaDataType,
    input_required: bool,
    target: String,
    output_type: SchemaDataType,
    convert: Option<usize>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct TransformFailure {
    pub code: &'static str,
    pub field: Option<String>,
    pub reason: String,
}

impl ValidatedMapping {
    pub fn prepare(
        from: &Schema,
        to: &Schema,
        description: &str,
        conversions: &[(&str, &str)],
    ) -> Result<Self, &'static str> {
        let pairs = parse_pairs(description)?;
        validate_fields(from, to, &pairs)?;
        let mut converters = BTreeMap::new();
        for (index, &pair) in conversions.iter().enumerate() {
            if !pairs.contains(&pair) {
                return Err("data.schema.mapping.unmapped_conversion");
            }
            if converters.insert(pair, index).is_some() {
                return Err("data.schema.mapping.duplicate_conversion");
            }
        }
        let defaults = target_defaults(to, &pairs)?;
        let mut steps = Vec::with_capacity(pairs.len());
        for (source, target) in pairs {
            let input = &from.fields[source];
            let output = &to.fields[target];
            if !input.required && output.required && !defaults.contains_key(target) {
                return Err("data.schema.mapping.required_target_unfilled");
            }
            let convert = converters.get(&(source, target)).copied();
            if input.data_type != output.data_type && convert.is_none() {
                return Err("data.schema.mapping.conversion_required");
            }
            steps.push(Step {
                source: source.into(),
                input_type: input.data_type.clone(),
                input_required: input.required,
                target: target.into(),
                output_type: output.data_type.clone(),
                convert,
            });
        }
        Ok(Self { steps, defaults })
    }

    pub fn apply(
        &self,
        input: &Value,
        mut convert: impl FnMut(usize, &Value) -> Result<Value, String>,
    ) -> Result<Value, TransformFailure> {
        let input = input.as_object().ok_or_else(|| TransformFailure {
            code: "data.schema.transform.input_not_object",
            field: None,
            reason: "変換元の値をJSONオブジェクトへ変換してください".into(),
        })?;
        let mut output = self.defaults.clone();
        for step in &self.steps {
            let Some(value) = input.get(&step.source) else {
                if step.input_required {
                    return Err(TransformFailure {
                        code: "data.schema.transform.source_missing",
                        field: Some(step.target.clone()),
                        reason: format!("変換元の必須フィールド `{}` がありません", step.source),
                    });
                }
                continue;
            };
            if !accepts(&step.input_type, value) {
                return Err(TransformFailure {
                    code: "data.schema.transform.invalid_field_value",
                    field: Some(step.target.clone()),
                    reason: format!(
                        "変換元のフィールド `{}` の値がスキーマと一致しません",
                        step.source
                    ),
                });
            }
            let result = match step.convert {
                Some(index) => convert(index, value).map_err(|reason| TransformFailure {
                    code: "data.schema.transform.conversion_failed",
                    field: Some(step.target.clone()),
                    reason,
                })?,
                None => value.clone(),
            };
            if !accepts(&step.output_type, &result) {
                return Err(TransformFailure {
                    code: "data.schema.transform.invalid_converted_value",
                    field: Some(step.target.clone()),
                    reason: "変換結果が変換先のフィールド型と一致しません".into(),
                });
            }
            output.insert(step.target.clone(), result);
        }
        Ok(Value::Object(output))
    }
}

fn target_defaults(
    target: &Schema,
    pairs: &[(&str, &str)],
) -> Result<Map<String, Value>, &'static str> {
    let assigned: BTreeSet<_> = pairs.iter().map(|&(_, name)| name).collect();
    let mut defaults = Map::new();
    for (name, field) in &target.fields {
        if let Some(value) = &field.default_value {
            if !accepts(&field.data_type, value) {
                return Err("data.schema.mapping.invalid_target_default");
            }
            defaults.insert(name.clone(), value.clone());
        } else if field.required && !assigned.contains(name.as_str()) {
            return Err("data.schema.mapping.required_target_unfilled");
        }
    }
    Ok(defaults)
}

fn accepts(data_type: &SchemaDataType, value: &Value) -> bool {
    use SchemaDataType::*;

    match data_type {
        Boolean => value.is_boolean(),
        Integer => value.as_i64().is_some(),
        Number => value.is_number(),
        String | Timestamp | Date => value.is_string(),
        Bytes => value.as_array().is_some_and(|bytes| {
            bytes
                .iter()
                .all(|byte| byte.as_u64().is_some_and(|n| n <= u64::from(u8::MAX)))
        }),
        List { items } => value
            .as_array()
            .is_some_and(|values| values.iter().all(|value| accepts(items, value))),
        Map { key, value: item } => value.as_object().is_some_and(|values| {
            values
                .iter()
                .all(|(name, value)| accepts_map_key(key, name) && accepts(item, value))
        }),
        Enum { values } => values.contains(value),
        Object { fields } => value.as_object().is_some_and(|values| {
            fields
                .iter()
                .all(|(name, field)| accepts_field(values, name, field))
        }),
        Reference { .. } => value.is_object(),
        Any => true,
    }
}

fn accepts_map_key(data_type: &SchemaDataType, name: &str) -> bool {
    match data_type {
        SchemaDataType::Integer => name.parse::<i64>().is_ok(),
        SchemaDataType::Number => name.parse::<f64>().is_ok_and(f64::is_finite),
        SchemaDataType::Boolean => matches!(name, "true" | "false"),
        _ => accepts(data_type, &Value::String(name.into())),
    }
}

fn accepts_field(values: &Map<String, Value>, name: &str, field: &Field) -> bool {
    values
        .get(name)
        .map_or(!field.required, |value| accepts(&field.data_type, value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn plan_reuses_conversion_and_reports_target_field() {
        let source = Schema::builder("Source")
            .field(Field::builder("user_id", SchemaDataType::String).finish())
            .finish();
        let target = Schema::builder("Target")
            .field(Field::builder("id", SchemaDataType::Integer).finish())
            .finish();
        let description = "user_id -> id";
        let pair = ("user_id", "id");
        assert_eq!(
            ValidatedMapping::prepare(&source, &target, description, &[]).unwrap_err(),
            "data.schema.mapping.conversion_required"
        );
        assert_eq!(
            ValidatedMapping::prepare(&source, &target, description, &[pair, pair]).unwrap_err(),
            "data.schema.mapping.duplicate_conversion"
        );
        let plan = ValidatedMapping::prepare(&source, &target, description, &[pair]).unwrap();
        for (text, number) in [("42", 42), ("-19", -19)] {
            let output = plan
                .apply(&json!({"user_id": text}), |index, value| {
                    assert_eq!(index, 0);
                    Ok(json!(value.as_str().unwrap().parse::<i64>().unwrap()))
                })
                .unwrap();
            assert_eq!(output, json!({"id": number}));
        }
        let input = json!({"user_id": "unknown"});
        assert_eq!(
            plan.apply(&input, |_, _| Err("整数として読めません".into())),
            Err(TransformFailure {
                code: "data.schema.transform.conversion_failed",
                field: Some("id".into()),
                reason: "整数として読めません".into(),
            })
        );
        assert_eq!(
            plan.apply(&input, |_, value| Ok(value.clone()))
                .unwrap_err()
                .code,
            "data.schema.transform.invalid_converted_value"
        );
    }

    #[test]
    fn missing_optional_input_uses_validated_default() {
        let source = Schema::builder("Source")
            .field(
                Field::builder("name", SchemaDataType::String)
                    .required(false)
                    .finish(),
            )
            .finish();
        let target = |default| {
            Schema::builder("Target")
                .field(
                    Field::builder("display", SchemaDataType::String)
                        .required(true)
                        .default_value(default)
                        .finish(),
                )
                .finish()
        };
        assert_eq!(
            ValidatedMapping::prepare(&source, &target(json!(0)), "name -> display", &[])
                .unwrap_err(),
            "data.schema.mapping.invalid_target_default"
        );
        let plan =
            ValidatedMapping::prepare(&source, &target(json!("ゲスト")), "name -> display", &[])
                .unwrap();
        assert_eq!(
            plan.apply(&json!({}), |_, _| unreachable!()).unwrap(),
            json!({"display": "ゲスト"})
        );
        assert_eq!(
            plan.apply(&json!({"name": "Alice"}), |_, _| unreachable!())
                .unwrap(),
            json!({"display": "Alice"})
        );
    }
}
