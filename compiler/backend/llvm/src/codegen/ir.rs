//! Represents and formats LLVM-style IR and attaches MIR locations independently of lowering state.

use super::MirExprId;
use crate::bridge_metadata::BridgeMetadataContext;
use crate::diagnostics::LoweringDiagnostic;
use crate::ffi_lowering::LoweredFfiCall;
use crate::intrinsics::IntrinsicUse;
use crate::target_diagnostics::TargetDiagnosticContext;
use crate::target_machine::{TargetMachine, WindowsToolchainConfig};
use crate::type_mapping::TypeLayout;
use crate::unstable::UnstableUse;

/// LLVM-style representation of a generated function.
#[derive(Clone, Debug)]
pub struct GeneratedFunction {
    /// Original function name.
    pub name: String,
    /// Return value layout.
    pub layout: TypeLayout,
    /// Calling convention.
    pub calling_conv: String,
    /// Attached attributes.
    pub attributes: Vec<String>,
    /// Lowering results for FFI calls.
    pub lowered_calls: Vec<LoweredFfiCall>,
    /// Log of the match branch plan.
    pub branch_plans: Vec<String>,
    /// Simplified basic block.
    pub basic_blocks: Vec<BasicBlock>,
    /// LLVM-style block.
    pub llvm_blocks: Vec<LlvmBlock>,
    /// LLVM instructions associated with MIR expression IDs.
    pub located_llvm_blocks: Vec<LocatedLlvmBlock>,
    /// Rendered LLVM IR.
    pub llvm_ir: String,
}

impl GeneratedFunction {
    /// Summarizes the generated function as a string.
    pub fn describe(&self) -> String {
        format!(
            "{} -> {} via {} {:?}",
            self.name, self.layout.description, self.calling_conv, self.attributes
        )
    }
}

/// Simplified basic block model for conversion to LLVM IR.
#[derive(Clone, Debug)]
pub struct BasicBlock {
    /// Block label.
    pub label: String,
    /// Instructions in the block.
    pub instrs: Vec<String>,
    /// Terminator.
    pub terminator: String,
}

impl BasicBlock {
    /// Formats a brief description of the block.
    pub fn describe(&self) -> String {
        self.describe_llvm()
    }

    /// Formats the block in LLVM syntax.
    pub fn describe_llvm(&self) -> String {
        if self.instrs.is_empty() {
            format!("{}: {}", self.label, render_terminator(&self.terminator))
        } else {
            format!(
                "{}:\n  {}",
                self.label,
                render_block_body(&self.instrs, &self.terminator).join("\n  ")
            )
        }
    }
}

/// Renders the instructions and terminator as lines of LLVM-style text.
fn render_block_body(instrs: &[String], term: &str) -> Vec<String> {
    let mut lines: Vec<String> = instrs.iter().map(|i| render_instr(i)).collect();
    lines.push(render_terminator(term));
    lines
}

/// Formats a pseudo-instruction as a line of LLVM-style text.
fn render_instr(instr: &str) -> String {
    if let Some(rest) = instr.strip_prefix("len(") {
        return format!("%tmp_len = call i64 @len({rest}");
    }
    if instr.contains(" = icmp_") {
        // keep as-is but add type marker
        return format!("{instr} : i1");
    }
    if instr.contains(" = and ") {
        return format!("{instr} : i1");
    }
    if instr.contains("option_is_some") {
        return instr.replace("option_is_some", "icmp_ne ptr null");
    }
    if instr.contains("slice_bind") {
        return format!("; {}", instr);
    }
    if instr.contains("call active") {
        return instr.replace("call active", "call %active");
    }
    if instr.starts_with("check ") {
        return format!("; {}", instr);
    }
    format!("; {}", instr)
}

/// Formats a simplified terminator as an LLVM branch.
fn render_terminator(term: &str) -> String {
    if let Some(rest) = term.strip_prefix("br_if ") {
        let mut parts = rest.split_whitespace();
        let cond = parts.next().unwrap_or("cond");
        let then = parts.nth(1).unwrap_or("then");
        let else_lbl = parts.next().unwrap_or("else");
        return format!("br i1 {cond}, label %{then}, label %{else_lbl}");
    }
    if let Some(rest) = term.strip_prefix("br ") {
        return format!("br label %{rest}");
    }
    if term.starts_with("ret ") {
        return term.to_string();
    }
    term.to_string()
}

/// Structured LLVM-style IR block.
#[derive(Clone, Debug)]
pub struct LlvmBlock {
    /// Block label.
    pub label: String,
    /// Instructions in the block.
    pub instrs: Vec<LlvmInstr>,
    /// Terminator.
    pub terminator: LlvmTerminator,
}

/// LLVM instruction associated with a MIR expression ID.
#[derive(Clone, Debug)]
pub struct LocatedLlvmInstr {
    /// LLVM instruction.
    pub instr: LlvmInstr,
    /// Corresponding MIR expression ID.
    pub debug_expr_id: Option<MirExprId>,
}

impl LocatedLlvmInstr {
    /// Creates an instruction without a debug location.
    pub fn new(instr: LlvmInstr) -> Self {
        Self {
            instr,
            debug_expr_id: None,
        }
    }

    /// Attaches a MIR expression ID.
    pub fn with_debug_expr_id(mut self, expr_id: MirExprId) -> Self {
        self.debug_expr_id = Some(expr_id);
        self
    }

    /// Formats the instruction in LLVM syntax.
    pub fn describe(&self) -> String {
        self.instr.describe()
    }
}

impl From<LlvmInstr> for LocatedLlvmInstr {
    fn from(instr: LlvmInstr) -> Self {
        Self::new(instr)
    }
}

/// LLVM block with MIR expression locations.
#[derive(Clone, Debug)]
pub struct LocatedLlvmBlock {
    /// Block label.
    pub label: String,
    /// Instructions in the block.
    pub instrs: Vec<LocatedLlvmInstr>,
    /// Terminator.
    pub terminator: LlvmTerminator,
    /// MIR expression ID associated with the terminator.
    pub terminator_debug_expr_id: Option<MirExprId>,
}

impl LlvmBlock {
    /// Formats the LLVM block as a string.
    pub fn describe(&self) -> String {
        let mut buf = Vec::new();
        buf.push(format!("{}:", sanitize_llvm_label(&self.label)));
        for instr in &self.instrs {
            buf.push(format!("  {}", instr.describe()));
        }
        buf.push(format!("  {}", self.terminator.describe()));
        buf.join("\n")
    }

    /// Uses comment markers as hints when attaching MIR expression IDs to instructions.
    pub fn locate_by_markers(&self) -> LocatedLlvmBlock {
        let mut current_expr_id = None;
        self.locate_with_current_expr_id(&mut current_expr_id)
    }

    fn locate_with_current_expr_id(
        &self,
        current_expr_id: &mut Option<MirExprId>,
    ) -> LocatedLlvmBlock {
        let instrs = self
            .instrs
            .iter()
            .cloned()
            .map(|instr| {
                if let LlvmInstr::Comment(text) = &instr {
                    if let Some(expr_id) = debug_expr_id_from_marker(text) {
                        *current_expr_id = Some(expr_id);
                    }
                    LocatedLlvmInstr::new(instr)
                } else {
                    let explicit_expr_id = instr.debug_expr_id();
                    if let Some(expr_id) = explicit_expr_id {
                        *current_expr_id = Some(expr_id);
                    }
                    let mut located = LocatedLlvmInstr::new(instr);
                    located.debug_expr_id = explicit_expr_id.or(*current_expr_id);
                    located
                }
            })
            .collect();
        LocatedLlvmBlock {
            label: self.label.clone(),
            instrs,
            terminator: self.terminator.clone(),
            terminator_debug_expr_id: self.terminator.debug_expr_id().or(*current_expr_id),
        }
    }
}

pub(super) fn locate_llvm_blocks(blocks: &[LlvmBlock]) -> Vec<LocatedLlvmBlock> {
    let mut current_expr_id = None;
    blocks
        .iter()
        .map(|block| block.locate_with_current_expr_id(&mut current_expr_id))
        .collect()
}

fn debug_expr_id_from_marker(text: &str) -> Option<MirExprId> {
    for marker in [
        "expr#",
        "body#",
        "call#",
        "binary#",
        "ifelse#",
        "propagate#",
        "match#",
        "block#",
    ] {
        if let Some(index) = text.find(marker) {
            let start = index + marker.len();
            let digits = text[start..]
                .chars()
                .take_while(|ch| ch.is_ascii_digit())
                .collect::<String>();
            if let Ok(id) = digits.parse::<MirExprId>() {
                return Some(id);
            }
        }
    }
    None
}

/// Simplified LLVM function.
#[derive(Clone, Debug)]
pub struct LlvmFunction {
    /// Function name including the `@` prefix.
    pub name: String,
    /// Parameter types and SSA names.
    pub params: Vec<String>,
    /// Return type.
    pub ret: String,
    /// Function attributes passed to the LLVM optimizer.
    pub attributes: Vec<String>,
    /// Blocks in the function.
    pub blocks: Vec<LlvmBlock>,
}

impl LlvmFunction {
    /// Formats the LLVM function as a string.
    pub fn describe(&self) -> String {
        self.describe_with_linkage("")
    }

    pub(super) fn describe_with_linkage(&self, linkage: &str) -> String {
        let mut buf = Vec::new();
        let name = if self.name.starts_with('@') {
            self.name.clone()
        } else {
            format!("@{}", self.name)
        };
        let attributes = if self.attributes.is_empty() {
            String::new()
        } else {
            format!(" {}", self.attributes.join(" "))
        };
        buf.push(format!(
            "define {linkage}{} {}({}){} {{",
            self.ret,
            name,
            self.params.join(", "),
            attributes
        ));
        for block in &self.blocks {
            buf.push(block.describe());
        }
        buf.push("}".into());
        buf.join("\n")
    }
}

/// Simplified LLVM-style instruction.
#[derive(Clone, Debug)]
pub enum LlvmInstr {
    /// Comment line.
    Comment(String),
    /// `alloca`.
    Alloca { result: String, ty: String },
    /// 関数入口に置く固定サイズの `alloca`。
    EntryAlloca { result: String, ty: String },
    /// `load`.
    Load {
        result: String,
        ty: String,
        ptr: String,
    },
    /// `store`.
    Store {
        ty: String,
        ptr: String,
        value: String,
    },
    /// `store` with explicit ABI alignment.
    StoreAligned {
        ty: String,
        ptr: String,
        value: String,
        align: u64,
    },
    /// Binary operation.
    BinOp {
        result: String,
        op: String,
        ty: String,
        lhs: String,
        rhs: String,
    },
    /// Integer comparison.
    Icmp {
        result: String,
        pred: String,
        ty: String,
        lhs: String,
        rhs: String,
    },
    /// Floating-point comparison.
    Fcmp {
        result: String,
        pred: String,
        ty: String,
        lhs: String,
        rhs: String,
    },
    /// `and`.
    And {
        result: String,
        lhs: String,
        rhs: String,
    },
    /// `or`.
    Or {
        result: String,
        lhs: String,
        rhs: String,
    },
    /// `select`.
    Select {
        result: String,
        cond: String,
        ty: String,
        then_val: String,
        else_val: String,
    },
    /// `call`.
    Call {
        result: Option<String>,
        ret_ty: String,
        callee: String,
        args: Vec<(String, String)>,
    },
    /// Inline assembly call.
    Asm {
        result: Option<String>,
        ret_ty: String,
        template: String,
        constraints: String,
        args: Vec<(String, String)>,
        sideeffect: bool,
        alignstack: bool,
        /// Marks that lead the assembler's errors back to the source, one for each line.
        line_marks: Vec<u64>,
    },
    /// `extractvalue`.
    ExtractValue {
        result: String,
        aggregate_ty: String,
        aggregate: String,
        index: usize,
    },
    /// Instruction represented as raw text.
    Raw(String),
    /// `phi`.
    Phi {
        result: String,
        ty: String,
        incomings: Vec<(String, String)>,
    },
    /// LLVM instruction associated with a MIR expression ID.
    Located {
        instr: Box<LlvmInstr>,
        debug_expr_id: MirExprId,
    },
}

impl LlvmInstr {
    /// Attaches a fallback MIR expression ID to an instruction without an explicit ID.
    pub fn with_fallback_debug_expr_id(self, debug_expr_id: MirExprId) -> Self {
        if matches!(self, LlvmInstr::Comment(_)) || self.debug_expr_id().is_some() {
            return self;
        }
        LlvmInstr::Located {
            instr: Box::new(self),
            debug_expr_id,
        }
    }

    /// Returns the explicitly attached MIR expression ID.
    pub fn debug_expr_id(&self) -> Option<MirExprId> {
        match self {
            LlvmInstr::Located { debug_expr_id, .. } => Some(*debug_expr_id),
            _ => None,
        }
    }

    /// Formats the instruction in LLVM syntax.
    pub fn describe(&self) -> String {
        match self {
            LlvmInstr::Comment(text) => format!("; {text}"),
            LlvmInstr::Alloca { result, ty } | LlvmInstr::EntryAlloca { result, ty } => {
                format!("{result} = alloca {ty}")
            }
            LlvmInstr::Load { result, ty, ptr } => {
                format!("{result} = load {ty}, ptr {ptr}")
            }
            LlvmInstr::Store { ty, ptr, value } => {
                format!("store {ty} {value}, ptr {ptr}")
            }
            LlvmInstr::StoreAligned {
                ty,
                ptr,
                value,
                align,
            } => format!("store {ty} {value}, ptr {ptr}, align {align}"),
            LlvmInstr::BinOp {
                result,
                op,
                ty,
                lhs,
                rhs,
            } => format!("{result} = {op} {ty} {lhs}, {rhs}"),
            LlvmInstr::Icmp {
                result,
                pred,
                ty,
                lhs,
                rhs,
            } => format!("{result} = icmp {pred} {ty} {lhs}, {rhs}"),
            LlvmInstr::Fcmp {
                result,
                pred,
                ty,
                lhs,
                rhs,
            } => format!("{result} = fcmp {pred} {ty} {lhs}, {rhs}"),
            LlvmInstr::And { result, lhs, rhs } => {
                format!("{result} = and i1 {lhs}, {rhs}")
            }
            LlvmInstr::Or { result, lhs, rhs } => format!("{result} = or i1 {lhs}, {rhs}"),
            LlvmInstr::Select {
                result,
                cond,
                ty,
                then_val,
                else_val,
            } => format!("{result} = select i1 {cond}, {ty} {then_val}, {ty} {else_val}"),
            LlvmInstr::Call {
                result,
                ret_ty,
                callee,
                args,
            } => {
                let args_rendered = args
                    .iter()
                    .map(|(ty, val)| format!("{ty} {val}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                if let Some(var) = result {
                    format!("{var} = call {ret_ty} {callee}({args_rendered})")
                } else {
                    format!("call {ret_ty} {callee}({args_rendered})")
                }
            }
            LlvmInstr::Asm {
                result,
                ret_ty,
                template,
                constraints,
                args,
                sideeffect,
                alignstack,
                line_marks,
            } => {
                let args_rendered = args
                    .iter()
                    .map(|(ty, val)| format!("{ty} {val}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                let mut flags = Vec::new();
                if *sideeffect {
                    flags.push("sideeffect");
                }
                if *alignstack {
                    flags.push("alignstack");
                }
                let flags = if flags.is_empty() {
                    String::new()
                } else {
                    format!(" {}", flags.join(" "))
                };
                let template = escape_llvm_string(template);
                let constraints = escape_llvm_string(constraints);
                let marks = if line_marks.is_empty() {
                    String::new()
                } else {
                    let marks: Vec<_> = line_marks
                        .iter()
                        .map(|mark| format!("i64 {mark}"))
                        .collect();
                    format!(", !srcloc !{{{}}}", marks.join(", "))
                };
                if let Some(var) = result {
                    format!(
                        "{var} = call {ret_ty} asm{flags} \"{template}\", \"{constraints}\"({args_rendered}){marks}"
                    )
                } else {
                    format!(
                        "call {ret_ty} asm{flags} \"{template}\", \"{constraints}\"({args_rendered}){marks}"
                    )
                }
            }
            LlvmInstr::ExtractValue {
                result,
                aggregate_ty,
                aggregate,
                index,
            } => format!("{result} = extractvalue {aggregate_ty} {aggregate}, {index}"),
            LlvmInstr::Raw(text) => text.clone(),
            LlvmInstr::Phi {
                result,
                ty,
                incomings,
            } => {
                let inputs = incomings
                    .iter()
                    .map(|(val, lbl)| format!("[ {val}, %{} ]", sanitize_llvm_label(lbl)))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{result} = phi {ty} {inputs}")
            }
            LlvmInstr::Located { instr, .. } => instr.describe(),
        }
    }
}

/// LLVM-style terminator.
#[derive(Clone, Debug)]
pub enum LlvmTerminator {
    /// Unconditional branch.
    Br { target: String },
    /// Conditional branch.
    BrCond {
        cond: String,
        then_bb: String,
        else_bb: String,
    },
    /// `ret`.
    Ret(Option<String>),
    /// Explicit `return` with cleanup for the scopes being exited.
    ExplicitReturn(Option<String>),
    /// `unreachable`.
    Unreachable,
    /// Terminator associated with a MIR expression ID.
    Located {
        terminator: Box<LlvmTerminator>,
        debug_expr_id: MirExprId,
    },
}

impl LlvmTerminator {
    /// Wraps a terminator with a MIR expression ID.
    pub fn with_debug_expr_id(self, debug_expr_id: MirExprId) -> Self {
        if self.debug_expr_id().is_some() {
            return self;
        }
        LlvmTerminator::Located {
            terminator: Box::new(self),
            debug_expr_id,
        }
    }

    /// Returns the explicitly attached MIR expression ID.
    pub fn debug_expr_id(&self) -> Option<MirExprId> {
        match self {
            LlvmTerminator::Located { debug_expr_id, .. } => Some(*debug_expr_id),
            _ => None,
        }
    }

    /// Returns the operand of a `ret`, which is empty for `ret void`.
    pub(super) fn returned_value_mut(&mut self) -> Option<&mut Option<String>> {
        match self {
            Self::Ret(value) | Self::ExplicitReturn(value) => Some(value),
            Self::Located { terminator, .. } => terminator.returned_value_mut(),
            _ => None,
        }
    }

    pub(super) fn is_explicit_return(&self) -> bool {
        match self {
            Self::ExplicitReturn(_) => true,
            Self::Located { terminator, .. } => terminator.is_explicit_return(),
            _ => false,
        }
    }

    pub(super) fn branches_to(&self, label: &str) -> bool {
        match self {
            Self::Br { target } => target == label,
            Self::BrCond {
                then_bb, else_bb, ..
            } => then_bb == label || else_bb == label,
            Self::Located { terminator, .. } => terminator.branches_to(label),
            _ => false,
        }
    }

    /// Returns the labels that the terminator can branch to.
    pub(super) fn targets(&self) -> Vec<&str> {
        match self {
            Self::Br { target } => vec![target],
            Self::BrCond {
                then_bb, else_bb, ..
            } => vec![then_bb, else_bb],
            Self::Located { terminator, .. } => terminator.targets(),
            _ => Vec::new(),
        }
    }

    /// Formats the terminator in LLVM syntax.
    pub fn describe(&self) -> String {
        match self {
            LlvmTerminator::Br { target } => {
                format!("br label %{}", sanitize_llvm_label(target))
            }
            LlvmTerminator::BrCond {
                cond,
                then_bb,
                else_bb,
            } => format!(
                "br i1 {cond}, label %{}, label %{}",
                sanitize_llvm_label(then_bb),
                sanitize_llvm_label(else_bb)
            ),
            LlvmTerminator::Ret(Some(val)) | LlvmTerminator::ExplicitReturn(Some(val)) => {
                format!("ret {}", val)
            }
            LlvmTerminator::Ret(None) | LlvmTerminator::ExplicitReturn(None) => "ret void".into(),
            LlvmTerminator::Unreachable => "unreachable".into(),
            LlvmTerminator::Located { terminator, .. } => terminator.describe(),
        }
    }
}

/// Information used to log inline assembly.
#[derive(Clone, Debug)]
pub struct AsmUse {
    /// Function name.
    pub function: String,
    /// Stable MIR expression ID.
    pub expr_id: MirExprId,
    /// Frontend source span, if present.
    pub source_span: Option<(u32, u32)>,
    /// Template string.
    pub template: String,
    /// Hash of the normalized template.
    pub template_hash: String,
    /// Constraints.
    pub constraints: Vec<String>,
    /// Input and output operand constraints, excluding clobbers.
    pub operand_constraints: Vec<String>,
    /// Clobber names supplied by the frontend.
    pub clobbers: Vec<String>,
    /// Options before normalization.
    pub options: Vec<String>,
    /// Whether the frontend attached a typed ABI contract to every operand.
    pub typed_contract_present: bool,
    /// Mismatches between operand ABI types and writeback modes.
    pub writeback_mismatches: Vec<String>,
    /// Output ABI alignment from the target data layout.
    pub output_alignments: Vec<u64>,
    /// Whether alignment was resolved for every output.
    pub alignment_resolved: bool,
}

/// Information used to log embedded raw LLVM IR.
#[derive(Clone, Debug)]
pub struct LlvmIrUse {
    /// Function name.
    pub function: String,
    /// Stable MIR expression ID.
    pub expr_id: MirExprId,
    /// Frontend source span, if present.
    pub source_span: Option<(u32, u32)>,
    /// Template string.
    pub template: String,
    /// Hash of the normalized template.
    pub template_hash: String,
    /// Input value summaries.
    pub inputs: Vec<String>,
    /// Result type.
    pub result_type: String,
    /// Whether there is a result.
    pub has_result: bool,
    /// Invalid placeholder indices.
    pub invalid_placeholders: Vec<usize>,
    /// Whether the frontend attached a typed ABI contract to every operand.
    pub typed_contract_present: bool,
    /// Mismatches between the template's LLVM types and the operand ABI types.
    pub operand_type_mismatches: Vec<String>,
    /// Mismatch between the template result type and the declared ABI type.
    pub result_type_mismatch: Option<String>,
}

/// LLVM-style module IR.
#[derive(Clone, Debug)]
pub struct ModuleIr {
    /// Module name.
    pub name: String,
    /// Target information.
    pub target: TargetMachine,
    /// Generated functions.
    pub functions: Vec<GeneratedFunction>,
    /// LLVM-style functions.
    pub llvm_functions: Vec<LlvmFunction>,
    /// External declarations.
    pub llvm_decls: Vec<String>,
    /// Global definitions.
    pub llvm_globals: Vec<String>,
    /// Module metadata.
    pub metadata: Vec<String>,
    /// Intrinsic usage.
    pub intrinsic_uses: Vec<IntrinsicUse>,
    /// Unstable API usage.
    pub unstable_uses: Vec<UnstableUse>,
    /// Inline assembly usage.
    pub asm_uses: Vec<AsmUse>,
    /// Raw LLVM IR usage.
    pub llvm_ir_uses: Vec<LlvmIrUse>,
    /// Windows toolchain configuration.
    pub windows_toolchain: Option<WindowsToolchainConfig>,
    /// Target diagnostic context.
    pub target_context: TargetDiagnosticContext,
    /// Bridge metadata.
    pub bridge_metadata: BridgeMetadataContext,
    /// Structured diagnostics collected during MIR lowering.
    pub lowering_diagnostics: Vec<LoweringDiagnostic>,
}

impl ModuleIr {
    /// Summarizes the module as a string.
    pub fn describe(&self) -> String {
        let mut summary = Vec::new();
        summary.push(format!(
            "module {} (target: {})",
            self.name,
            self.target.describe()
        ));
        if let Some(toolchain) = &self.windows_toolchain {
            summary.push(format!("windows_toolchain({})", toolchain.toolchain_name));
        }
        summary.push(format!("functions: {}", self.functions.len()));
        summary.push(format!("llvm_functions: {}", self.llvm_functions.len()));
        if !self.llvm_decls.is_empty() {
            summary.push(format!("llvm_decls: {}", self.llvm_decls.len()));
        }
        if !self.llvm_globals.is_empty() {
            summary.push(format!("llvm_globals: {}", self.llvm_globals.len()));
        }
        if self.bridge_metadata.has_stubs() {
            summary.push(format!(
                "bridge stubs: {}",
                self.bridge_metadata.stub_count()
            ));
        }
        if !self.intrinsic_uses.is_empty() {
            summary.push(format!("intrinsics: {}", self.intrinsic_uses.len()));
        }
        if !self.unstable_uses.is_empty() {
            summary.push(format!("unstable: {}", self.unstable_uses.len()));
        }
        self.metadata
            .iter()
            .cloned()
            .for_each(|item| summary.push(item));
        summary.join(" | ")
    }
}

/// Normalizes a name for use as an LLVM label.
pub(super) fn sanitize_llvm_label(source: &str) -> String {
    let mut buf = String::new();
    for ch in source.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '.' {
            buf.push(ch);
        } else {
            buf.push('_');
        }
    }
    if buf.is_empty() {
        return "_label".to_string();
    }
    if buf
        .chars()
        .next()
        .map(|c| c.is_ascii_digit())
        .unwrap_or(false)
    {
        buf.insert(0, '_');
    }
    shorten_llvm_label(buf)
}

/// Longest label emitted as is. LLVM rejects local names over 1,024 bytes.
const MAX_LLVM_LABEL_LEN: usize = 160;

/// Labels grow with each nested or chained expression. Long ones keep a readable prefix
/// and are told apart by a 128-bit FNV-1a hash of the whole label, so every reference to
/// a block yields the same name without a rename table.
fn shorten_llvm_label(label: String) -> String {
    if label.len() <= MAX_LLVM_LABEL_LEN {
        return label;
    }
    let hash = label.bytes().fold(
        0x6c62_272e_07bb_0142_62b8_2175_6295_c58d_u128,
        |hash, byte| {
            (hash ^ u128::from(byte)).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b)
        },
    );
    // `sanitize_llvm_label` leaves only ASCII, so the prefix ends on a character boundary.
    format!("{}.h{hash:032x}", &label[..96])
}

#[cfg(test)]
mod label_tests {
    use super::sanitize_llvm_label;

    #[test]
    fn long_labels_are_short_stable_and_distinct() {
        let chain = "entry.call_ok".repeat(400);
        let first = sanitize_llvm_label(&format!("{chain}.a"));
        let second = sanitize_llvm_label(&format!("{chain}.b"));
        assert!(first.len() < 1024);
        assert_ne!(first, second);
        assert_eq!(first, sanitize_llvm_label(&format!("{chain}.a")));
        assert_eq!(sanitize_llvm_label("entry.stmt1"), "entry.stmt1");
    }
}

fn escape_llvm_string(value: &str) -> String {
    let mut escaped = String::new();
    for ch in value.chars() {
        match ch {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' => escaped.push_str("\\0A"),
            '\r' => escaped.push_str("\\0D"),
            '\t' => escaped.push_str("\\09"),
            _ => escaped.push(ch),
        }
    }
    escaped
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markers_cross_blocks_and_explicit_locations_take_precedence() {
        let blocks = vec![
            LlvmBlock {
                label: "entry".into(),
                instrs: vec![LlvmInstr::Comment("expr#17".into())],
                terminator: LlvmTerminator::Br {
                    target: "next".into(),
                },
            },
            LlvmBlock {
                label: "next".into(),
                instrs: vec![
                    LlvmInstr::Raw("%x = add i64 1, 2".into()),
                    LlvmInstr::Raw("%y = add i64 %x, 3".into()).with_fallback_debug_expr_id(23),
                    LlvmInstr::Raw("%z = add i64 %y, 4".into()),
                ],
                terminator: LlvmTerminator::Ret(Some("i64 %z".into())).with_debug_expr_id(29),
            },
        ];
        let located = locate_llvm_blocks(&blocks);
        assert_eq!(located[0].instrs[0].debug_expr_id, None);
        assert_eq!(located[0].terminator_debug_expr_id, Some(17));
        assert_eq!(
            located[1]
                .instrs
                .iter()
                .map(|i| i.debug_expr_id)
                .collect::<Vec<_>>(),
            vec![Some(17), Some(23), Some(23)]
        );
        assert_eq!(located[1].terminator_debug_expr_id, Some(29));
        // Rewrapping an explicit location preserves the original accepted location.
        assert_eq!(
            blocks[1].instrs[1]
                .clone()
                .with_fallback_debug_expr_id(99)
                .debug_expr_id(),
            Some(23)
        );
    }
}
