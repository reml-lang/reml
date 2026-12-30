//! `Task` と `TaskScope` が、起動した `scope` の外へ漏れる経路を調べる。
//!
//! 型は推論の途中では決まらないので、漏れうる場所を記録し、関数の推論が終わってから判定する。
use super::{
    apply_substitution_fully, expand_type_aliases, lookup_named_type_decl,
    type_from_annotation_with_alias_args, HashMap, HashSet, InferState, LambdaCaptureDraft, Span,
    Type, TypeAnnot, TypeDeclBody, TypeDeclVariantPayload, TypeEnv, TypecheckViolation,
};

/// 値が `scope` の外へ出る経路。
#[derive(Clone)]
pub(super) enum Route {
    /// `scope` か `race` の枝の値。
    Value,
    /// `scope` の外で宣言した変数への代入。
    Assign(String),
    Return,
    Break,
    /// `try` が外へ返す `Err`。
    Error,
    /// 捕捉しても関数の型に現れない。
    Capture(String),
    /// 外側で作った、`Task` を後から入れられる値。
    Sink(String),
    /// 効果の操作へ渡す値と、`yield` する値。
    Effect,
    /// モジュールの変数。
    Module,
}

pub(super) struct Candidate {
    ty: Type,
    span: Span,
    route: Route,
}

pub(super) fn record(ty: Type, span: Span, route: Route, state: &mut InferState<'_, '_>) {
    state.stats.task_escapes.push(Candidate { ty, span, route });
}

/// `scope` の中から外へ抜ける値を記録する。
pub(super) fn leaving(ty: &Type, span: Span, route: Route, state: &mut InferState<'_, '_>) {
    if !state.loop_context.scopes.is_empty() {
        record(ty.clone(), span, route, state);
    }
}

/// ラムダの捕捉を記録する。
pub(super) fn captured(captures: &[LambdaCaptureDraft], state: &mut InferState<'_, '_>) {
    for capture in captures {
        let route = Route::Capture(capture.name.clone());
        record(capture.ty.clone(), capture.span, route, state);
    }
}

/// 記録した経路を判定する。関数の型の推論が終わってから呼ぶ。
pub(super) fn report(state: &mut InferState<'_, '_>) {
    let mut reported = HashSet::new();
    for Candidate { ty, span, route } in std::mem::take(&mut state.stats.task_escapes) {
        let ty = apply_substitution_fully(state.solver.substitution(), &ty);
        let mut walk = Walk {
            env: state.env,
            visiting: Vec::new(),
            hiders: false,
        };
        let escapes = match route {
            Route::Sink(_) => walk.takes(&ty),
            Route::Module => walk.gives(&ty) || walk.takes(&ty),
            _ => walk.gives(&ty),
        };
        // 入れ子のラムダは、同じ捕捉をそれぞれ記録する。
        if escapes && !reported.insert(span) {
            continue;
        }
        let label = ty.label();
        if !escapes {
            // 総称関数を通すと、捕捉した `Task` の型が消える（`hold(t, wait)` の型は `() -> int`）。
            // 中身を確かめられない値は、`scope` の外へ出さない。
            walk.hiders = true;
            let leaves = matches!(
                route,
                Route::Value | Route::Assign(_) | Route::Return | Route::Break | Route::Error
            );
            if leaves && walk.gives(&ty) {
                let mut violation = TypecheckViolation::record_field_error(
                    span,
                    "language.task.may_escape_scope",
                    format!("型 `{label}` の値は、`Task` を隠して持てるため、`scope` の外へ出せません。関数は `scope` の外で作り、遅延する列は中で集めてください"),
                );
                violation.notes.clear();
                state.violations.push(violation);
            }
            continue;
        }
        let message = match route {
            Route::Value => format!("この値の型 `{label}` は `Task` か `TaskScope` を含むため、`scope` の外へ出せません。`join` した値を返してください"),
            Route::Assign(name) => format!("`{name}` は `scope` の外で宣言した変数です。中で起動した `Task` を代入できません"),
            Route::Return => format!("`scope` の中から型 `{label}` の値を `return` すると、`Task` が外へ出ます。`join` した値を返してください"),
            Route::Break => format!("`scope` の中から型 `{label}` の値を `break` すると、`Task` が外へ出ます。`join` した値を渡してください"),
            Route::Error => format!("失敗の値の型 `{label}` が `Task` を含むため、`scope` の外へ返せません"),
            Route::Capture(name) => format!("ラムダは `{name}`（型 `{label}`）を捕捉できません。捕捉した `Task` は関数の型に現れず、`scope` の外へ出るおそれがあります。引数で渡すか、`join` した値を捕捉してください"),
            Route::Sink(name) => format!("`{name}`（型 `{label}`）は `scope` の外で作った値で、中で起動した `Task` を入れられます。`scope` の中で作ってください"),
            Route::Effect => format!("型 `{label}` の値を `scope` の外の処理へ渡すと、`Task` が外へ出ます"),
            Route::Module => format!("モジュールの変数の型 `{label}` に `Task` を含められません"),
        };
        let mut violation =
            TypecheckViolation::record_field_error(span, "language.task.escapes_scope", message);
        violation.notes.clear();
        state.violations.push(violation);
    }
}

struct Walk<'a> {
    env: &'a TypeEnv,
    visiting: Vec<(String, Vec<Type>, bool)>,
    /// 関数と遅延する値も、`Task` を持つものとして数えるか。
    hiders: bool,
}

impl Walk<'_> {
    /// この型の値から `Task` を取り出せるか。
    fn gives(&mut self, ty: &Type) -> bool {
        self.check(ty, true)
    }

    /// この型の値へ、後から `Task` を入れられるか。
    fn takes(&mut self, ty: &Type) -> bool {
        self.check(ty, false)
    }

    fn check(&mut self, ty: &Type, gives: bool) -> bool {
        match ty {
            Type::Var(_) | Type::Bound { .. } | Type::Builtin(_) => false,
            Type::Forall { body, .. } => self.check(body, gives),
            Type::Arrow { .. }
            | Type::ExecutionGraph(_)
            | Type::PlanBuilder(_)
                if self.hiders && gives =>
            {
                true
            }
            Type::Arrow {
                parameters, result, ..
            } => parameters.iter().any(|ty| self.check(ty, !gives)) || self.check(result, gives),
            Type::Record { fields } => fields.values().any(|ty| self.check(ty, gives)),
            Type::FixedArray { element, .. } => self.check(element, gives),
            Type::Slice { element } => self.gives(element) || self.takes(element),
            Type::Ref { target, mutable } => {
                self.check(target, gives) || *mutable && self.check(target, !gives)
            }
            Type::ExecutionGraph(graph) => {
                self.check(&graph.input, !gives) || self.check(&graph.output, gives)
            }
            Type::PlanBuilder(builder) => self.check(&builder.input, !gives),
            Type::App {
                constructor,
                arguments,
            } => self.application(constructor.as_str(), arguments, gives),
        }
    }

    fn application(&mut self, name: &str, arguments: &[Type], gives: bool) -> bool {
        if name == "Tuple" {
            return arguments.iter().any(|ty| self.check(ty, gives));
        }
        let declaration = lookup_named_type_decl(self.env, name);
        // 標準ライブラリの型は、本体の位置を持たない。
        let standard = declaration.is_none_or(|item| item.span == Span::default());
        if standard {
            return match name.rsplit(['.', ':']).next().unwrap_or(name) {
                "Task" => gives || arguments.iter().any(|ty| self.check(ty, false)),
                "TaskScope" => gives,
                "Iter" | "AsyncStream" | "Parser" if self.hiders && gives => true,
                "Option" | "Result" | "List" | "Map" | "Set" | "Box" | "Iter" => {
                    arguments.iter().any(|ty| self.check(ty, gives))
                }
                // `Buffer`、`Table`、`Slot`、通信路など。中身を後から変えられるものとして扱う。
                _ => arguments.iter().any(|ty| self.gives(ty) || self.takes(ty)),
            };
        }
        let Some(declaration) = declaration.cloned() else {
            return false;
        };
        let key = (name.to_owned(), arguments.to_vec(), gives);
        if self.visiting.contains(&key) {
            return false;
        }
        // 型引数が増え続ける再帰は、中身を調べずに拒否する。
        if self.visiting.len() >= 64 {
            return true;
        }
        self.visiting.push(key);
        let alias_args = declaration
            .generics
            .iter()
            .cloned()
            .zip(arguments.iter().cloned())
            .collect::<HashMap<_, _>>();
        let mut found = declaration
            .record_fields
            .iter()
            .any(|field| self.field(&field.ty, &alias_args, gives));
        found = found
            || match &declaration.body {
                Some(TypeDeclBody::Alias { ty } | TypeDeclBody::Newtype { ty }) => {
                    self.field(ty, &alias_args, gives)
                }
                Some(TypeDeclBody::Sum { variants }) => {
                    variants.iter().any(|variant| match &variant.payload {
                        Some(TypeDeclVariantPayload::Tuple { elements }) => elements
                            .iter()
                            .any(|item| self.field(&item.ty, &alias_args, gives)),
                        Some(TypeDeclVariantPayload::Record { fields, .. }) => fields
                            .iter()
                            .any(|field| self.field(&field.ty, &alias_args, gives)),
                        None => false,
                    })
                }
                // 中身を公開しない型は、型引数だけで判定する。
                None if declaration.record_fields.is_empty() => {
                    arguments.iter().any(|ty| self.gives(ty) || self.takes(ty))
                }
                None => false,
            };
        self.visiting.pop();
        found
    }

    fn field(
        &mut self,
        annotation: &TypeAnnot,
        arguments: &HashMap<String, Type>,
        gives: bool,
    ) -> bool {
        let ty = type_from_annotation_with_alias_args(
            annotation,
            None,
            Some(arguments),
            self.env,
            &mut Vec::new(),
        );
        ty.is_some_and(|ty| self.check(&expand_type_aliases(&ty, self.env, &mut Vec::new()), gives))
    }
}
