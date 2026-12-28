//! Infers `asm` expressions.
//!
//! The expression becomes a block. It copies each operand into a variable of its own, runs one
//! assembly statement with numbered operands, and returns the results.
use super::super::{
    comptime, expand_type_aliases, finalize_typed_expr, infer_expr_with_state, make_typed,
    type_from_annotation, typed, AsmInputDraft, AsmOutputDraft, BuiltinType, Expr, ExprKind,
    InferState, Type, TypeAnnot, TypecheckViolation, TypedExprDraft, TypedExprKindDraft,
};
use crate::parser::asm_template::{asm_named_labels, asm_template_parts, AsmTemplatePart};
use crate::parser::ast::{
    AsmExpr, AsmOperand, AsmOperandMode, AsmRegister, Decl, DeclKind, Ident, Literal, LiteralKind,
    Pattern, PatternKind, Stmt, StmtKind, TypeKind, UnaryOp, Visibility,
};
use crate::span::Span;
use crate::typeck::env::NativeTargetContext;
use std::collections::HashSet;

/// Reports what the target alone decides about a template: labels, and operands named for a
/// target without a register table.
pub(in crate::typeck::driver) fn check_template(
    asm: &AsmExpr,
    target: Option<&NativeTargetContext>,
) -> Vec<TypecheckViolation> {
    let apple = target.is_some_and(|target| matches!(target.os.as_str(), "macos" | "ios"));
    let mut violations: Vec<_> = asm_named_labels(&asm.template.text, apple)
        .into_iter()
        .map(|label| {
            TypecheckViolation::asm_invalid(
                asm.template.span_of(label.clone()),
                "native.asm.named_label",
                format!(
                    "ラベル `{}` は使えません。命令文が複製されると名前が重なるため、`1:` と `1b`、`1f` を使ってください。",
                    &asm.template.text[label]
                ),
            )
        })
        .collect();
    let named = asm_template_parts(&asm.template.text)
        .into_iter()
        .find(|(_, part)| matches!(part, AsmTemplatePart::Reference { .. }));
    let unsupported = target.filter(|target| target.arch != "aarch64");
    violations.extend(named.zip(unsupported).map(|((range, _), target)| {
        TypecheckViolation::asm_invalid(
            asm.template.span_of(range),
            "native.asm.target_unsupported",
            format!(
                "`{}` では、命令文から `$名前` を参照できません。固定レジスタだけで書いてください。",
                target.arch
            ),
        )
    }));
    violations
}

/// How a value is held in a register.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RegisterClass {
    /// A general register with this many significant bits.
    General(u32),
    /// A floating-point register: the constraint class and the default form.
    Simd(&'static str),
}

impl RegisterClass {
    fn of(ty: &Type) -> Option<Self> {
        Some(match ty {
            Type::Builtin(BuiltinType::Int | BuiltinType::UInt) => Self::General(64),
            Type::Builtin(BuiltinType::Int32 | BuiltinType::UInt32) => Self::General(32),
            Type::Builtin(BuiltinType::Int16 | BuiltinType::UInt16) => Self::General(16),
            Type::Builtin(BuiltinType::Int8 | BuiltinType::UInt8) => Self::General(8),
            Type::Builtin(BuiltinType::Float) => Self::Simd("d"),
            Type::Builtin(BuiltinType::Float32) => Self::Simd("s"),
            Type::App { constructor, .. }
                if matches!(
                    constructor.as_str(),
                    "Ptr" | "MutPtr" | "ConstPtr" | "NonNullPtr"
                ) =>
            {
                Self::General(64)
            }
            _ => return None,
        })
    }

    fn constraint(self) -> &'static str {
        match self {
            Self::General(_) => "r",
            Self::Simd(_) => "w",
        }
    }

    /// The form of the register when the template gives none. Empty means the full register.
    fn form(self) -> &'static str {
        match self {
            Self::General(64) => "",
            Self::General(_) => "w",
            Self::Simd(form) => form,
        }
    }

    fn modifiers(self) -> &'static [&'static str] {
        match self {
            Self::General(_) => &["w", "x"],
            Self::Simd(_) => &["b", "h", "s", "d", "q", "v"],
        }
    }

    /// Spells a fixed register for this class. Registers of other targets stay as written.
    fn pinned(self, register: &str) -> Option<String> {
        let Some((kind, index)) = register
            .split_at_checked(1)
            .filter(|(_, index)| !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit()))
        else {
            return Some(register.to_string());
        };
        match (self, kind) {
            (Self::General(64), "x" | "w") => Some(format!("x{index}")),
            (Self::General(_), "x" | "w") => Some(format!("w{index}")),
            (Self::Simd(_), "b" | "h" | "s" | "d" | "q" | "v") => Some(format!("v{index}")),
            (_, "x" | "w" | "b" | "h" | "s" | "d" | "q" | "v") => None,
            _ => Some(register.to_string()),
        }
    }
}

/// What a name in the template expands to.
enum Expansion {
    Output(usize),
    Input(usize),
    Constant(i128),
}

/// A value or place that the assembly reads.
struct Input {
    value: Expr,
    register: Option<Ident>,
    memory: bool,
}

struct Name {
    /// Absent for a fixed register that the template does not refer to.
    name: Option<Ident>,
    expansion: Expansion,
    /// Absent for memory places and constants, which take no modifier.
    class: Option<RegisterClass>,
    pinned: bool,
}

struct Output {
    constraint: String,
    target: Expr,
    /// The type of a place is known only after the operands have been evaluated.
    class: Option<RegisterClass>,
}

/// Collects the parts of the generated block.
struct Lowering {
    span: Span,
    names: Vec<Name>,
    statements: Vec<Stmt>,
    outputs: Vec<Output>,
    inputs: Vec<Input>,
}

impl Lowering {
    /// Names a generated variable. `$` keeps it apart from names in the source, and the position
    /// keeps it apart from other `asm` expressions in the function.
    fn variable(&self) -> Ident {
        Ident {
            name: format!("asm${}_{}", self.span.start, self.statements.len()),
            span: self.span,
        }
    }

    fn declare(&mut self, value: Expr, ty: Option<TypeAnnot>, mutable: bool) -> Expr {
        let name = self.variable();
        let pattern = Pattern {
            span: name.span,
            kind: PatternKind::Var(name.clone()),
        };
        let kind = if mutable {
            DeclKind::Var {
                pattern,
                value,
                type_annotation: ty,
            }
        } else {
            DeclKind::Let {
                comptime: false,
                pattern,
                value,
                type_annotation: ty,
            }
        };
        self.statements.push(Stmt {
            kind: StmtKind::Decl {
                decl: Box::new(Decl {
                    attrs: Vec::new(),
                    visibility: Visibility::Private,
                    kind,
                    span: self.span,
                }),
            },
            span: self.span,
            terminated_with_semicolon: false,
        });
        Expr::identifier(name)
    }

    /// Evaluates the index of an element once and checks it, in the order of the operands.
    fn place(&mut self, place: &Expr) -> Expr {
        let mut place = place.clone();
        if let ExprKind::Index { index, .. } = &mut place.kind {
            if !is_integer_literal(index) {
                **index = self.declare((**index).clone(), None, false);
            }
            // An ordinary read stops the program outside the bounds, which runs `defer`. The
            // assembly statement has no way to do that.
            self.declare(place.clone(), None, false);
        }
        place
    }

    /// Adds a result or scratch register, held in a variable while the assembly runs.
    fn register(
        &mut self,
        item: &AsmRegister,
        shared: bool,
        state: &mut InferState<'_, '_>,
    ) -> Option<Expr> {
        let (annotation, ty) = if is_simd(&item.ty) {
            let mut annotation = item.ty.clone();
            if let TypeKind::Ident { name } = &mut annotation.kind {
                name.name = "f64".into();
            }
            (annotation, Type::builtin(BuiltinType::Float))
        } else {
            let ty = type_from_annotation(
                &item.ty,
                state.context.type_generics,
                state.env,
                state.violations,
            )?;
            let ty = expand_type_aliases(&ty, state.env, state.violations);
            (item.ty.clone(), ty)
        };
        // An assembly result has no way to join the registry that raw pointers go through.
        let class = RegisterClass::of(&ty).filter(|_| matches!(ty, Type::Builtin(_)));
        let Some(mut class) = class else {
            state
                .violations
                .push(operand_type(item.ty.span, &ty, "結果と作業用"));
            return None;
        };
        let zero = match class {
            RegisterClass::General(_) => Expr::int(0, "0".into(), self.span),
            RegisterClass::Simd(_) => Expr::float("0.0", self.span),
        };
        if is_simd(&item.ty) {
            class = RegisterClass::Simd("");
        }
        let constraint = constraint(class, item.register.as_ref(), state)?;
        // The assembly may write a result before it reads every input, so they stay apart
        // unless the program names one register for both.
        let prefix = if shared { "=" } else { "=&" };
        let target = self.declare(zero, Some(annotation), true);
        self.names.push(Name {
            name: Some(item.name.clone()),
            expansion: Expansion::Output(self.outputs.len()),
            class: Some(class),
            pinned: item.register.is_some(),
        });
        self.outputs.push(Output {
            constraint: format!("{prefix}{constraint}"),
            target: target.clone(),
            class: Some(class),
        });
        Some(target)
    }

    /// Reads back a register that the assembly destroys after taking its input from it.
    ///
    /// LLVM assumes that an input keeps its value, and a result is how it learns otherwise.
    fn destroyed(&mut self, register: &Ident, state: &mut InferState<'_, '_>) {
        let (class, zero) = if RegisterClass::General(64).pinned(&register.name).is_some() {
            let zero = Expr::int(0, "0".into(), self.span);
            (RegisterClass::General(64), zero)
        } else {
            (RegisterClass::Simd("d"), Expr::float("0.0", self.span))
        };
        let Some(constraint) = constraint(class, Some(register), state) else {
            return;
        };
        let target = self.declare(zero, None, true);
        self.outputs.push(Output {
            constraint: format!("={constraint}"),
            target,
            class: Some(class),
        });
    }
}

fn is_simd(ty: &TypeAnnot) -> bool {
    matches!(&ty.kind, TypeKind::Ident { name } if name.name == "simd")
}

/// A variable or a field of one, which needs no evaluation of its own.
fn is_path(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Identifier(_) => true,
        ExprKind::FieldAccess { target, .. } => is_path(target),
        _ => false,
    }
}

fn is_integer_literal(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Literal(Literal {
            value: LiteralKind::Int { .. },
        }) => true,
        ExprKind::Unary {
            operator: UnaryOp::Neg,
            expr,
        } => is_integer_literal(expr),
        _ => false,
    }
}

fn operand_type(span: Span, ty: &Type, role: &str) -> TypecheckViolation {
    TypecheckViolation::asm_invalid(
        span,
        "native.asm.operand_type",
        format!(
            "`asm` の{role}に `{}` は使えません。整数か浮動小数点数を使ってください。",
            ty.label()
        ),
    )
}

/// Renders the register part of a constraint.
fn constraint(
    class: RegisterClass,
    register: Option<&Ident>,
    state: &mut InferState<'_, '_>,
) -> Option<String> {
    let Some(register) = register else {
        return Some(class.constraint().into());
    };
    let pinned = class.pinned(&register.name);
    if pinned.is_none() {
        state.violations.push(TypecheckViolation::asm_invalid(
            register.span,
            "native.asm.operand_type",
            format!(
                "レジスタ `{}` の種類が、入れる値の型と合いません。",
                register.name
            ),
        ));
    }
    pinned.map(|register| format!("{{{register}}}"))
}

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Asm(asm) = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    if !state.context.in_unsafe_block {
        state
            .violations
            .push(TypecheckViolation::native_unsafe_required(
                expr.span(),
                "asm",
            ));
    }
    let reported = state.violations.len();
    check_names(asm, state);
    let options = lower_options(asm, state);
    if state.violations.len() > reported {
        return rejected(expr, state);
    }
    let mut lowering = Lowering {
        span: expr.span,
        names: Vec::new(),
        statements: Vec::new(),
        outputs: Vec::new(),
        inputs: Vec::new(),
    };
    for operand in &asm.operands {
        lower_operand(operand, &mut lowering, state);
    }
    let mut results = Vec::new();
    for item in &asm.results {
        let shared = item
            .register
            .as_ref()
            .is_some_and(|register| is_input(asm, register));
        results.extend(lowering.register(item, shared, state));
    }
    for item in &asm.scratch {
        lowering.register(item, false, state);
    }
    for register in asm.clobbers.iter().filter(|name| is_input(asm, name)) {
        lowering.destroyed(register, state);
    }
    if state.violations.len() > reported {
        return rejected(expr, state);
    }
    let tail = match results.len() {
        1 => results.remove(0),
        0 => Expr::literal(
            Literal {
                value: LiteralKind::Unit,
            },
            expr.span,
        ),
        _ => Expr::literal(
            Literal {
                value: LiteralKind::Tuple { elements: results },
            },
            expr.span,
        ),
    };
    let Lowering {
        names,
        statements,
        outputs,
        inputs,
        ..
    } = lowering;
    super::block::infer_generated(
        expr,
        &statements,
        |state| infer_statement(expr, asm, names, outputs, inputs, options, state),
        &tail,
        state,
    )
}

/// Stands in for a rejected expression. It stays an assembly expression, so that the effects the
/// function declares for it are not reported as unused, and fits any type.
fn rejected(expr: &Expr, state: &mut InferState<'_, '_>) -> TypedExprDraft {
    make_typed(
        expr,
        TypedExprKindDraft::Asm {
            template: String::new(),
            outputs: Vec::new(),
            inputs: Vec::new(),
            clobbers: Vec::new(),
            options: Vec::new(),
        },
        state.var_gen.fresh_type(),
        Vec::new(),
    )
}

/// Tells whether the register holds an input that is not written back.
fn is_input(asm: &AsmExpr, register: &Ident) -> bool {
    asm.operands
        .iter()
        .filter(|operand| operand.mode == AsmOperandMode::Value)
        .filter_map(|operand| operand.register.as_ref())
        .any(|input| same_register(&input.name, &register.name))
}

/// `x0` and `w0` are two views of one register.
fn same_register(left: &str, right: &str) -> bool {
    let normalize = |name: &str| {
        RegisterClass::General(64)
            .pinned(name)
            .or_else(|| RegisterClass::Simd("").pinned(name))
    };
    normalize(left) == normalize(right)
}

/// Checks what the names alone decide, before any operand is evaluated.
fn check_names(asm: &AsmExpr, state: &mut InferState<'_, '_>) {
    let mut report = |span, code, message: String| {
        state
            .violations
            .push(TypecheckViolation::asm_invalid(span, code, message));
    };
    let mut seen = HashSet::new();
    let operands = asm
        .operands
        .iter()
        .filter_map(|operand| operand.name.as_ref());
    let registers = asm.results.iter().chain(&asm.scratch);
    for name in operands.chain(registers.clone().map(|item| &item.name)) {
        if !seen.insert(name.name.as_str()) {
            report(
                name.span,
                "native.asm.duplicate_name",
                format!("`asm` の名前 `{}` が重複しています。", name.name),
            );
        }
    }
    for item in registers {
        if state.env.lookup_local(&item.name.name).is_some() {
            report(
                item.name.span,
                "native.asm.result_shadows",
                format!(
                    "`{}` は見えている変数と同じ名前です。命令文がどちらを指すか分からなくなるため、別の名前にしてください。",
                    item.name.name
                ),
            );
        }
    }
    let implicit = asm.operands.iter().filter(|operand| operand.implicit);
    for name in implicit.filter_map(|operand| operand.name.as_ref()) {
        if state.env.lookup_local(&name.name).is_none() {
            report(
                name.span,
                "native.asm.unknown_name",
                format!(
                    "命令文の `${}` に当たるオペランドも変数も見つかりません。",
                    name.name
                ),
            );
        }
    }
    let parts = asm_template_parts(&asm.template.text);
    for (range, part) in &parts {
        if let AsmTemplatePart::Invalid(text) = part {
            report(
                asm.template.span_of(range.clone()),
                "native.asm.reference",
                format!("命令文の `{text}` は名前ではありません。オペランドは `$名前`、`$` の文字は `$$` と書いてください。"),
            );
        }
    }
    if parts
        .iter()
        .any(|(_, part)| matches!(part, AsmTemplatePart::Invalid(_)))
    {
        return;
    }
    let used = |name: &Ident| {
        parts.iter().any(
            |(_, part)| matches!(part, AsmTemplatePart::Reference { name: used, .. } if *used == name.name),
        )
    };
    let operands = asm
        .operands
        .iter()
        .filter_map(|operand| Some((operand.name.as_ref()?, &operand.register)));
    let registers = asm
        .results
        .iter()
        .chain(&asm.scratch)
        .map(|item| (&item.name, &item.register));
    for (name, register) in operands.chain(registers) {
        if register.is_none() && !used(name) {
            report(
                name.span,
                "native.asm.unused_operand",
                format!("`{}` を命令文で使っていません。", name.name),
            );
        }
    }
}

struct Effects {
    clobbers: Vec<String>,
    options: Vec<String>,
}

/// Assembly reads and writes memory, changes the flags, and has other effects unless told otherwise.
fn lower_options(asm: &AsmExpr, state: &mut InferState<'_, '_>) -> Effects {
    for option in &asm.options {
        if !matches!(
            option.name.as_str(),
            "pure" | "nomem" | "preserves_flags" | "alignstack"
        ) {
            state.violations.push(TypecheckViolation::asm_invalid(
                option.span,
                "native.asm.option",
                format!(
                    "`{}` という指定はありません。`pure`、`nomem`、`preserves_flags`、`alignstack` を使えます。",
                    option.name
                ),
            ));
        }
    }
    let find = |name: &str| asm.options.iter().find(|option| option.name == name);
    let has = |mode| asm.operands.iter().any(|operand| operand.mode == mode);
    if let Some(option) = find("pure") {
        let invalid = if has(AsmOperandMode::VarMem) {
            Some((
                "native.asm.pure_memory_write",
                "`var mem` でメモリに書き込む `asm` には `pure` を指定できません。",
            ))
        } else if asm.results.is_empty() && !has(AsmOperandMode::Var) {
            Some((
                "native.asm.pure_without_result",
                "結果も `var` もない `asm` に `pure` を指定すると、何もしない命令になります。",
            ))
        } else {
            None
        };
        state.violations.extend(invalid.map(|(code, message)| {
            TypecheckViolation::asm_invalid(option.span, code, message.into())
        }));
    }
    // A register that also holds an input is read back instead. See `Lowering::destroyed`.
    let mut clobbers: Vec<String> = asm
        .clobbers
        .iter()
        .filter(|register| !is_input(asm, register))
        .map(|register| register.name.clone())
        .collect();
    let mut add = |name: &str, needed: bool| {
        if needed && !clobbers.iter().any(|clobber| clobber == name) {
            clobbers.push(name.into());
        }
    };
    add("memory", find("pure").or(find("nomem")).is_none());
    add("cc", find("preserves_flags").is_none());
    let mut options = Vec::new();
    if find("pure").is_none() {
        options.push("volatile".into());
    }
    if find("alignstack").is_some() {
        options.push("alignstack".into());
    }
    Effects { clobbers, options }
}

fn lower_operand(operand: &AsmOperand, lowering: &mut Lowering, state: &mut InferState<'_, '_>) {
    let expansion = match operand.mode {
        AsmOperandMode::Value => {
            let value = lowering.declare(operand.value.clone(), None, false);
            lowering.inputs.push(Input {
                value,
                register: operand.register.clone(),
                memory: false,
            });
            Expansion::Input(lowering.inputs.len() - 1)
        }
        AsmOperandMode::Mem => {
            let mut place = operand.value.clone();
            if let ExprKind::Index { target, .. } = &mut place.kind {
                if !is_path(target) {
                    **target = lowering.declare((**target).clone(), None, false);
                }
            }
            let value = lowering.place(&place);
            lowering.inputs.push(Input {
                value,
                register: None,
                memory: true,
            });
            Expansion::Input(lowering.inputs.len() - 1)
        }
        AsmOperandMode::Var | AsmOperandMode::VarMem => {
            let target = lowering.place(&operand.value);
            // The register is chosen in `infer_statement`, where the type of the place is known.
            let constraint = match (operand.mode, &operand.register) {
                (AsmOperandMode::VarMem, _) => "+Q".into(),
                (_, Some(register)) => register.name.clone(),
                (_, None) => String::new(),
            };
            lowering.outputs.push(Output {
                constraint,
                target,
                class: None,
            });
            Expansion::Output(lowering.outputs.len() - 1)
        }
        AsmOperandMode::Const => {
            let Some(value) = constant(&operand.value, state) else {
                state.violations.push(TypecheckViolation::asm_invalid(
                    operand.value.span,
                    "native.asm.const_operand",
                    format!(
                        "{}の値がコンパイル時に決まりません。`const` を外して値で渡してください。",
                        operand
                            .name
                            .as_ref()
                            .map(|name| format!("`{}` ", name.name))
                            .unwrap_or_default()
                    ),
                ));
                return;
            };
            Expansion::Constant(value)
        }
    };
    lowering.names.push(Name {
        name: operand.name.clone(),
        expansion,
        class: None,
        pinned: operand.register.is_some(),
    });
}

/// Evaluates an integer that the template spells out.
fn constant(value: &Expr, state: &mut InferState<'_, '_>) -> Option<i128> {
    let draft = infer_expr_with_state(value, state);
    let value = finalize_typed_expr(draft, state.solver.substitution(), state.env);
    match comptime::pattern_constant(&value, state.env)?.kind {
        typed::TypedExprKind::Literal(Literal {
            value: LiteralKind::Int { value, .. },
        }) => Some(value),
        _ => None,
    }
}

/// Infers the assembly statement once the operands are variables with known types.
fn infer_statement(
    expr: &Expr,
    asm: &AsmExpr,
    mut names: Vec<Name>,
    outputs: Vec<Output>,
    inputs: Vec<Input>,
    effects: Effects,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let mut dicts = Vec::new();
    let mut output_drafts = Vec::new();
    for (index, output) in outputs.into_iter().enumerate() {
        let reported = state.violations.len();
        let (mut target, writable) = super::assign::infer_asm_output(&output.target, state);
        let name = names
            .iter_mut()
            .find(|name| matches!(name.expansion, Expansion::Output(at) if at == index));
        if !writable && state.violations.len() == reported {
            state.violations.push(TypecheckViolation::asm_invalid(
                output.target.span,
                "native.asm.place",
                "`asm` が書き込める場所ではありません。`var` の変数か、代入できる配列の要素を指定してください。".into(),
            ));
        }
        dicts.extend(target.dict_ref_ids.clone());
        let class = resolve(&mut target, state);
        let constraint = match (output.class, class) {
            (Some(_), _) => Some(output.constraint),
            (None, None) => {
                let ty = target.ty.clone();
                state
                    .violations
                    .push(operand_type(output.target.span, &ty, "オペランド"));
                None
            }
            (None, Some(_)) if output.constraint == "+Q" => Some(output.constraint),
            (None, Some(class)) => {
                if let Some(name) = name {
                    name.class = Some(class);
                }
                let register = (!output.constraint.is_empty()).then(|| Ident {
                    name: output.constraint,
                    span: output.target.span,
                });
                constraint(class, register.as_ref(), state).map(|register| format!("+&{register}"))
            }
        };
        output_drafts.push(AsmOutputDraft {
            constraint: constraint.unwrap_or_default(),
            target: Box::new(target),
        });
    }
    let mut input_drafts = Vec::new();
    for (index, input) in inputs.into_iter().enumerate() {
        let span = input.value.span;
        let mut value = if input.memory {
            let reported = state.violations.len();
            let (value, addressable) = super::assign::infer_asm_read(&input.value, state);
            if !addressable && state.violations.len() == reported {
                state.violations.push(TypecheckViolation::asm_invalid(
                    span,
                    "native.asm.place",
                    "`mem` で番地を渡せる場所ではありません。変数か、固定長配列・整数 slice の要素を指定してください。".into(),
                ));
            }
            value
        } else {
            infer_expr_with_state(&input.value, state)
        };
        dicts.extend(value.dict_ref_ids.clone());
        let class = resolve(&mut value, state);
        let mut rendered = String::new();
        let name = names
            .iter_mut()
            .find(|name| matches!(name.expansion, Expansion::Input(at) if at == index));
        if let Some(class) = class {
            rendered = if input.memory {
                "*Q".into()
            } else {
                constraint(class, input.register.as_ref(), state).unwrap_or_default()
            };
        }
        let mut span = span;
        if let Some(name) = name {
            name.class = class.filter(|_| !input.memory);
            span = name.name.as_ref().map_or(span, |name| name.span);
        }
        if class.is_none() {
            state
                .violations
                .push(operand_type(span, &value.ty, "オペランド"));
        }
        input_drafts.push(AsmInputDraft {
            constraint: rendered,
            expr: Box::new(value),
        });
    }
    check_registers(asm, state);
    let template = render_template(asm, &names, output_drafts.len(), state);
    let mut statement = make_typed(
        expr,
        TypedExprKindDraft::Asm {
            template,
            outputs: output_drafts,
            inputs: input_drafts,
            clobbers: effects.clobbers,
            options: effects.options,
        },
        Type::builtin(BuiltinType::Unit),
        dicts,
    );
    // The position of the statement leads the assembler's errors back to the template.
    statement.span = asm.template.span;
    statement
}

/// Replaces an alias with the type it names, which decides the register and the ABI type.
fn resolve(value: &mut TypedExprDraft, state: &mut InferState<'_, '_>) -> Option<RegisterClass> {
    let ty = state.solver.substitution().apply(&value.ty);
    value.ty = expand_type_aliases(&ty, state.env, state.violations);
    RegisterClass::of(&value.ty)
}

/// Rejects one register given to two values. An input may share its register with a result or a
/// clobber, which both say what happens to the register afterwards.
fn check_registers(asm: &AsmExpr, state: &mut InferState<'_, '_>) {
    let operands = asm.operands.iter().filter_map(|operand| {
        let writes = operand.mode == AsmOperandMode::Var;
        Some((operand.register.as_ref()?, true, writes))
    });
    let results = asm
        .results
        .iter()
        .filter_map(|item| Some((item.register.as_ref()?, false, true)));
    let others = asm
        .scratch
        .iter()
        .filter_map(|item| Some((item.register.as_ref()?, true, true)))
        .chain(asm.clobbers.iter().map(|register| (register, false, true)));
    let mut taken: Vec<(&Ident, bool, bool)> = Vec::new();
    for (register, reads, writes) in operands.chain(results).chain(others) {
        let conflict = taken.iter().any(|(other, other_reads, other_writes)| {
            same_register(&other.name, &register.name)
                && ((reads && *other_reads) || (writes && *other_writes))
        });
        if conflict {
            state.violations.push(TypecheckViolation::asm_invalid(
                register.span,
                "native.asm.register_conflict",
                format!("レジスタ `{}` を2か所で指定しています。", register.name),
            ));
        }
        taken.push((register, reads, writes));
    }
}

/// Replaces the names in the template with the numbers of the operands.
fn render_template(
    asm: &AsmExpr,
    names: &[Name],
    outputs: usize,
    state: &mut InferState<'_, '_>,
) -> String {
    let mut rendered = String::new();
    for (range, part) in asm_template_parts(&asm.template.text) {
        let (name, modifier) = match part {
            AsmTemplatePart::Text(text) => {
                rendered.push_str(text);
                continue;
            }
            AsmTemplatePart::Dollar => {
                rendered.push_str("$$");
                continue;
            }
            AsmTemplatePart::Reference { name, modifier } => (name, modifier),
            AsmTemplatePart::Invalid(_) => continue,
        };
        let Some(entry) = names.iter().find(|entry| {
            entry
                .name
                .as_ref()
                .is_some_and(|declared| declared.name == name)
        }) else {
            continue;
        };
        let allowed = entry.class.map_or(&[][..], RegisterClass::modifiers);
        if let Some(modifier) = modifier.filter(|modifier| !allowed.contains(modifier)) {
            let choices = if allowed.is_empty() {
                "修飾は付けられません。".to_string()
            } else {
                format!("使える修飾は {} です。", allowed.join("、"))
            };
            state.violations.push(TypecheckViolation::asm_invalid(
                asm.template.span_of(range),
                "native.asm.modifier",
                format!("`{name}` に修飾 `{modifier}` は合いません。{choices}"),
            ));
        }
        let index = match entry.expansion {
            Expansion::Constant(value) => {
                rendered.push_str(&value.to_string());
                continue;
            }
            Expansion::Output(index) => index,
            Expansion::Input(index) => outputs + index,
        };
        let form = modifier.unwrap_or_else(|| entry.class.map_or("", RegisterClass::form));
        // `x` and `v` are how the full registers print without a modifier.
        match form {
            "" | "x" | "v" => rendered.push_str(&format!("${{{index}}}")),
            form => rendered.push_str(&format!("${{{index}:{form}}}")),
        }
    }
    rendered
}
