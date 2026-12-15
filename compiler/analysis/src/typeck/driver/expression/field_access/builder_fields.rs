//! Builds parser and builder field types independently of the environment, solver, and diagnostics.
use super::super::super::{BuiltinType, Ident, Type, TypeVarGen};
pub(super) fn result_type(
    target_ty: &Type,
    field: &Ident,
    var_gen: &mut TypeVarGen,
) -> Option<Type> {
    let int_ty = Type::builtin(BuiltinType::Int);
    let parser_of = |ty| Type::app("Parser", vec![ty]);
    let run_config_builder_ty = Type::app("RunConfigBuilder", Vec::new());
    let run_config_ty = Type::app("RunConfig", Vec::new());
    let op_builder_ty = Type::app("OpBuilder", Vec::new());
    let precedence_payload_ty = match target_ty {
        Type::App {
            constructor,
            arguments,
        } if constructor.as_ref() == "PrecedenceBuilder" && arguments.len() == 1 => {
            arguments.first().cloned()
        }
        _ => None,
    };
    let op_level_payload_ty = match target_ty {
        Type::App {
            constructor,
            arguments,
        } if constructor.as_ref() == "OpLevel" && arguments.len() == 1 => {
            arguments.first().cloned()
        }
        _ => None,
    };
    let parser_payload_ty = match target_ty {
        Type::App {
            constructor,
            arguments,
        } if constructor.as_ref() == "Parser" && arguments.len() == 1 => arguments.first().cloned(),
        _ => None,
    };
    if let Some(payload_ty) = parser_payload_ty {
        let result_ty = match field.name.as_str() {
            "map" | "map_with" => {
                let mapped_ty = var_gen.fresh_type();
                Some(Type::arrow(
                    vec![Type::arrow(vec![payload_ty], mapped_ty.clone())],
                    parser_of(mapped_ty),
                ))
            }
            "then" | "then_" => {
                let rhs_ty = var_gen.fresh_type();
                Some(Type::arrow(
                    vec![parser_of(rhs_ty.clone())],
                    parser_of(Type::app("Tuple", vec![payload_ty, rhs_ty])),
                ))
            }
            "then_skip" => {
                let rhs_ty = var_gen.fresh_type();
                Some(Type::arrow(vec![parser_of(rhs_ty)], parser_of(payload_ty)))
            }
            _ => None,
        };
        if let Some(result_ty) = result_ty {
            return Some(result_ty);
        }
    }
    if *target_ty == run_config_builder_ty {
        let payload_ty = var_gen.fresh_type();
        let result_ty = match field.name.as_str() {
            "with_extension" => Type::arrow(
                vec![Type::builtin(BuiltinType::Str), payload_ty],
                run_config_builder_ty,
            ),
            "finish" => Type::arrow(Vec::new(), run_config_ty),
            _ => var_gen.fresh_type(),
        };
        return Some(result_ty);
    }
    if let Some(payload_ty) = precedence_payload_ty {
        let level_ty = Type::app("OpLevel", vec![payload_ty.clone()]);
        let result_ty = match field.name.as_str() {
            "level" => Some(Type::arrow(
                vec![Type::arrow(vec![level_ty.clone()], level_ty)],
                Type::app("PrecedenceBuilder", vec![payload_ty]),
            )),
            "build" => Some(Type::arrow(Vec::new(), parser_of(payload_ty))),
            _ => None,
        };
        if let Some(result_ty) = result_ty {
            return Some(result_ty);
        }
    }
    if let Some(payload_ty) = op_level_payload_ty {
        let argument_ty = match field.name.as_str() {
            "prefix" | "postfix" => Some(parser_of(Type::arrow(
                vec![payload_ty.clone()],
                payload_ty.clone(),
            ))),
            "infixl" | "infixr" | "infixn" => Some(parser_of(Type::arrow(
                vec![payload_ty.clone(), payload_ty.clone()],
                payload_ty.clone(),
            ))),
            "ternary" => {
                let separator = parser_of(Type::builtin(BuiltinType::Unit));
                Some(Type::record([
                    ("head".into(), separator.clone()),
                    ("mid".into(), separator),
                    (
                        "build".into(),
                        Type::arrow(vec![payload_ty.clone(); 3], payload_ty.clone()),
                    ),
                ]))
            }
            _ => None,
        };
        if let Some(argument_ty) = argument_ty {
            let result_ty = Type::arrow(vec![argument_ty], Type::app("OpLevel", vec![payload_ty]));
            return Some(result_ty);
        }
    }
    if *target_ty == op_builder_ty {
        let result_ty = match field.name.as_str() {
            "level" => Type::arrow(
                vec![
                    int_ty.clone(),
                    var_gen.fresh_type(),
                    Type::slice(Type::builtin(BuiltinType::Str)),
                ],
                Type::app("OpBuilder", Vec::new()),
            ),
            "build" => {
                let payload_ty = var_gen.fresh_type();
                Type::arrow(vec![parser_of(payload_ty.clone())], parser_of(payload_ty))
            }
            _ => var_gen.fresh_type(),
        };
        return Some(result_ty);
    }
    None
}
