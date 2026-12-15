//! Schema operations. The shared entry point handles events and capability checks.
use super::super::*;

impl Machine<'_> {
    pub(in crate::eval) fn call_schema_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        match name {
            "std.encode.schema.schema" => match args.as_slice() {
                [MirValue::String(name), MirValue::Closure(build)] if !name.trim().is_empty() => {
                    let builder = adt(
                        "@SchemaBuilder",
                        vec![MirValue::Record(BTreeMap::from([
                            ("name".into(), MirValue::String(name.clone())),
                            ("fields".into(), MirValue::Array(Vec::new())),
                        ]))],
                    );
                    let result = self.call_closure(build.clone(), vec![builder])?;
                    if result != MirValue::Unit {
                        return Err(at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "Schema.schema builder callback must return Unit",
                        ));
                    }
                    self.allocate(adt(
                        "@Schema",
                        vec![MirValue::Record(BTreeMap::from([
                            ("name".into(), MirValue::String(name.clone())),
                            ("fields".into(), MirValue::Array(Vec::new())),
                        ]))],
                    ))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "Schema.schema requires a non-empty name and builder callback",
                )),
            },
            "std.db.migration.validate_migration" => match args.as_slice() {
                [old, new] => {
                    let Some(old) = mir_schema_state(old) else {
                        return Err(at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "Migration.validate_migration old schema is invalid",
                        ));
                    };
                    let Some(new) = mir_schema_state(new) else {
                        return Err(at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "Migration.validate_migration new schema is invalid",
                        ));
                    };
                    let old_name = mir_record_string(&old, "name").unwrap_or_default();
                    let new_name = mir_record_string(&new, "name").unwrap_or_default();
                    if old_name != new_name {
                        self.allocate(adt(
                            "Err",
                            vec![MirValue::Record(BTreeMap::from([
                                ("kind".into(), adt("SchemaNameMismatch", Vec::new())),
                                (
                                    "message".into(),
                                    MirValue::String("migration schema names differ".into()),
                                ),
                                (
                                    "diagnostic_key".into(),
                                    MirValue::String("migration.schema.name_mismatch".into()),
                                ),
                            ]))],
                        ))
                    } else {
                        self.allocate(adt(
                            "Ok",
                            vec![adt(
                                "@MigrationPlan",
                                vec![MirValue::Record(BTreeMap::from([
                                    ("old".into(), MirValue::Record(old)),
                                    ("new".into(), MirValue::Record(new)),
                                    ("changes".into(), MirValue::Array(Vec::new())),
                                ]))],
                            )],
                        ))
                    }
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "Migration.validate_migration requires two Schema<T> values",
                )),
            },
            _ => Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.operation_unresolved",
                format!("operation is unsupported: {name}"),
            )),
        }
    }
}
