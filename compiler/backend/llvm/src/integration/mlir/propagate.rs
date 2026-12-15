//! try の成功値の取り出しと、失敗値による早期退出。

use super::*;

enum Container {
    Option,
    Result,
}

impl<'a> FunctionEmitter<'a, '_> {
    pub(super) fn propagate_value(
        &mut self,
        expr: &MirWireExpr,
        operand: usize,
        locals: &Scope<'a>,
    ) -> Emit<Value> {
        let return_type = self.result_type.clone().ok_or_else(|| {
            self.error(
                expr,
                "defer の後始末から try で関数を抜けることはできません",
            )
        })?;
        let success_type = TypeParser::new(self.sum_types)
            .parse_payload(&expr.ty)
            .map_err(|message| self.error(expr, message))?;
        let value = self.in_value_scope(|emitter| {
            let source = emitter.value(operand, locals)?;
            let (container, inner) = match (&source.ty, &return_type) {
                (ValueType::Option(inner), ValueType::Option(_)) => (Container::Option, inner),
                (
                    ValueType::Result { ok, err },
                    ValueType::Result {
                        err: return_err, ..
                    },
                ) => {
                    if err != return_err {
                        return Err(emitter.error(expr, "try のエラー型が戻り値と一致しません"));
                    }
                    (Container::Result, ok)
                }
                _ => {
                    return Err(emitter.error(
                        expr,
                        "try のオペランドと戻り値は同じ種類の Option または Result が必要です",
                    ));
                }
            };
            if **inner != success_type {
                return Err(emitter.error(expr, "try の成功型が一致しません"));
            }

            let predicate = match container {
                Container::Option => emitter.option_is_some(&source),
                Container::Result => emitter.result_is(&source, result_value::Variant::Ok),
            };
            let success = emitter.new_label();
            let failure = emitter.new_label();
            emitter.line(format_args!("cf.cond_br {predicate}, {success}, {failure}"));
            emitter.line(format_args!("{failure}:"));
            // None と Err はそのまま返せる。関数の成功型に合わせて型情報を付け替える。
            emitter.emit_return_value(&Value {
                ty: return_type,
                ..source.clone()
            });
            emitter.line(format_args!("{success}:"));
            Ok(match container {
                Container::Option => emitter.option_payload(&source, &success_type),
                Container::Result => {
                    emitter.result_payload(&source, result_value::Variant::Ok, &success_type)
                }
            })
        })?;
        Ok(self.track_managed(value))
    }
}
