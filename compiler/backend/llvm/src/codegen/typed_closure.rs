//! Entry points and calls that pass closure arguments without boxing them.
//!
//! Every closure keeps the uniform entry that takes an array of boxes. When all parameters and the
//! result are numbers, `bool`, `char`, C addresses, or small structs, the closure also stores a second
//! entry that takes and returns the values themselves, with a number that identifies those types. A call site
//! that knows the types goes through one shared helper per signature. The helper compares the
//! numbers and falls back to the uniform entry, so a closure without the second entry still works.
use super::{
    coerce_emitted_value_to_llvm_type, emit_call_args_ptr,
    ensure_typed_call_arg_pointer, instantiated_function_type, is_char_type_token, map_type_token_to_llvm,
    panic_flow, release_inline_arc, sanitize_llvm_global, sanitize_llvm_ident, EmittedValue,
    LlvmBlock, LlvmBuilder, LlvmFunction, LlvmInstr, LlvmTerminator, MirExprId, MirLambdaCapture,
    MirLambdaParam,
};
use crate::type_mapping::{c_address_llvm_type, c_address_nullability, struct_llvm_type};
use std::borrow::Cow;

/// Suffix of the function that holds the body of a lambda with a typed entry.
pub(super) const BODY_SUFFIX: &str = "_typed";
const CONSTRUCTOR: &str = "@reml_closure_new_with_typed_entry_v1";
/// `REML_TAG_CLOSURE` in the runtime header.
const REML_TAG_CLOSURE: u32 = 7;
/// Layout of `reml_closure_t` in the runtime header.
const CLOSURE_LAYOUT: &str = "{ptr, ptr, i8, i8, ptr, ptr, i64}";
/// Each type takes four bits of the signature number, and the result takes one of them.
const MAX_PARAMETERS: usize = 15;
/// Code of a small struct. The four bits cannot say which struct it is, so a signature that has one is
/// numbered by a hash of its types instead.
const STRUCT_CODE: u64 = 15;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Unboxed {
    code: u64,
    llvm: String,
    /// A spelling of the type shared by all aliases, so equal signatures render the same text.
    token: Cow<'static, str>,
}

impl Unboxed {
    fn from_type_token(token: &str, ssa: &LlvmBuilder) -> Option<Self> {
        if let Some(nullable) = c_address_nullability(token) {
            return Some(Self {
                code: 13 + u64::from(nullable),
                llvm: c_address_llvm_type(nullable).into(),
                token: if nullable { "Option<CPtr<Unit>>" } else { "CPtr<Unit>" }.into(),
            });
        }
        if let Some(name) = ssa.type_mapping.small_struct(token) {
            return Some(Self {
                code: STRUCT_CODE,
                llvm: struct_llvm_type(name),
                token: Cow::Owned(name.to_owned()),
            });
        }
        let llvm = map_type_token_to_llvm(token, ssa)?;
        let (code, token) = if llvm == ssa.bool_type() && super::is_bool_type_token(token) {
            (1, "bool")
        } else if llvm == "i32" && is_char_type_token(token) {
            (2, "char")
        } else if llvm == "float" {
            (11, "f32")
        } else if llvm == "double" {
            (12, "f64")
        } else {
            let integer = super::boxed_integer_type(token, &ssa.type_mapping)?;
            if llvm != format!("i{}", integer.bits) {
                return None;
            }
            match (integer.bits, integer.signed) {
                (8, true) => (3, "i8"),
                (8, false) => (4, "u8"),
                (16, true) => (5, "i16"),
                (16, false) => (6, "u16"),
                (32, true) => (7, "i32"),
                (32, false) => (8, "u32"),
                (64, true) => (9, "i64"),
                (64, false) => (10, "u64"),
                _ => return None,
            }
        };
        Some(Self {
            code,
            llvm,
            token: token.into(),
        })
    }

    fn unbox(&self, value: EmittedValue, ssa: &mut LlvmBuilder) -> EmittedValue {
        coerce_emitted_value_to_llvm_type(value, &self.llvm, Some(&self.token), ssa, "typed closure")
    }
}

/// The unboxed calling convention of a closure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Signature {
    params: Vec<Unboxed>,
    result: Unboxed,
}

impl Signature {
    /// Reads a function type. Returns `None` when any part has to stay boxed.
    pub(super) fn from_type_token(function_type: &str, ssa: &LlvmBuilder) -> Option<Self> {
        if ssa.is_wasm_target() || !ssa.panic_propagation {
            return None;
        }
        let (params, result) = instantiated_function_type(function_type)?;
        if params.len() > MAX_PARAMETERS {
            return None;
        }
        Some(Self {
            params: params
                .iter()
                .map(|token| Unboxed::from_type_token(token, ssa))
                .collect::<Option<_>>()?,
            result: Unboxed::from_type_token(result, ssa)?,
        })
    }

    /// The signature for the body of a lambda. The site that creates the closure and the site that
    /// generates the body must agree, so both decide here.
    pub(super) fn of_lambda(
        expr_id: MirExprId,
        function_type: &str,
        params: &[MirLambdaParam],
        captures: &[MirLambdaCapture],
        ssa: &LlvmBuilder,
    ) -> Option<Self> {
        let signature = Self::from_type_token(function_type, ssa)?;
        let has_layouts = !ssa.callable_layout_types(expr_id).is_empty()
            || ssa
                .function_layout_requirements(&ssa.source_function_name)
                .is_some_and(|layouts| !layouts.is_empty());
        let consumes_capture = captures
            .iter()
            .any(|capture| ssa.ctor_registry.owns_sync(&capture.ty));
        let same_params = params.len() == signature.params.len()
            && params.iter().zip(&signature.params).all(|(param, scalar)| {
                Unboxed::from_type_token(&param.ty, ssa).as_ref() == Some(scalar)
            });
        (!has_layouts && !consumes_capture && same_params).then_some(signature)
    }

    fn number(&self) -> u64 {
        if self.types().any(|ty| ty.code == STRUCT_CODE) {
            // FNV-1a. No other signature has the struct code in its highest bits.
            let hash = self
                .types()
                .flat_map(|ty| ty.token.bytes().chain(std::iter::once(0)))
                .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
                    (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
                });
            return hash | STRUCT_CODE << 60;
        }
        self.params
            .iter()
            .fold(self.result.code, |number, param| number << 4 | param.code)
    }

    fn types(&self) -> impl Iterator<Item = &Unboxed> {
        self.params.iter().chain(std::iter::once(&self.result))
    }

    pub(super) fn parameter_type(&self, index: usize) -> &str {
        &self.params[index].llvm
    }

    pub(super) fn result_type(&self) -> &str {
        &self.result.llvm
    }

    /// Parameters of the typed entry, after `%env`.
    pub(super) fn entry_params(&self, ssa: &LlvmBuilder) -> Vec<String> {
        std::iter::once(format!("{} %env", ssa.pointer_type()))
            .chain(
                self.params
                    .iter()
                    .enumerate()
                    .map(|(index, param)| format!("{} {}", param.llvm, argument(index))),
            )
            .collect()
    }

    /// Checks the types of a function that the typed entry calls directly.
    fn matches(&self, params: &[String], result: &str) -> bool {
        self.result.llvm == result
            && self.params.len() == params.len()
            && self
                .params
                .iter()
                .zip(params)
                .all(|(param, ty)| param.llvm == *ty)
    }
}

pub(super) fn argument(index: usize) -> String {
    format!("%typed_arg{index}")
}

pub(super) fn body_symbol(uniform: &str) -> String {
    format!("{uniform}{BODY_SUFFIX}")
}

/// Converts the result of a lambda body to the type returned by its typed entry.
pub(super) fn body_result(
    value: EmittedValue,
    signature: &Signature,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let boxed = (value.ty == ssa.pointer_type()).then(|| value.operand.clone());
    let mut value = signature.result.unbox(value, ssa);
    if let Some(owner) = boxed.filter(|owner| owner != "null") {
        value.instrs.push(release_inline_arc(owner, ssa));
    }
    value
}

/// Builds the uniform entry of a lambda, which unboxes the arguments and calls the typed entry.
pub(super) fn uniform_entry(
    name: String,
    signature: &Signature,
    ssa: &mut LlvmBuilder,
) -> LlvmFunction {
    let ptr = ssa.pointer_type();
    let mut instrs = Vec::new();
    let mut args = vec![(ptr.clone(), "%env".to_owned())];
    for (index, param) in signature.params.iter().enumerate() {
        let slot = ssa.new_tmp("argv_ptr");
        instrs.push(LlvmInstr::Raw(format!(
            "{slot} = getelementptr inbounds ptr, ptr %argv, i64 {index}"
        )));
        let boxed = ssa.new_tmp("argv");
        instrs.push(LlvmInstr::Load {
            result: boxed.clone(),
            ty: ptr.clone(),
            ptr: slot,
        });
        let value = param.unbox(emitted(ptr.clone(), boxed), ssa);
        instrs.extend(value.instrs);
        args.push((value.ty, value.operand));
    }
    let before = panic_flow::generation(ssa, &mut instrs);
    let result = ssa.new_tmp("call");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: signature.result.llvm.clone(),
        callee: sanitize_llvm_global(&body_symbol(&name)),
        args,
    });
    let boxed = ensure_typed_call_arg_pointer(
        emitted(signature.result.llvm.clone(), result),
        Some(&signature.result.token),
        ssa,
    );
    let blocks = return_unless_panicked("entry", before, instrs, boxed, ssa);
    LlvmFunction {
        name,
        params: vec![
            format!("{ptr} %env"),
            "i64 %argc".into(),
            format!("{ptr} %argv"),
        ],
        ret: ptr,
        attributes: Vec::new(),
        blocks,
    }
}

/// Returns the constructor and the arguments that follow the environment and the uniform entry.
pub(super) fn constructor(
    signature: &Signature,
    entry: String,
    ssa: &mut LlvmBuilder,
) -> (&'static str, [(String, String); 2]) {
    let ptr = ssa.pointer_type();
    ssa.register_decl(format!(
        "declare {ptr} {CONSTRUCTOR}({ptr}, {ptr}, {ptr}, i64)"
    ));
    (
        CONSTRUCTOR,
        [
            (ptr, entry),
            // LLVM reads the number as a signed literal of the same 64 bits.
            ("i64".into(), (signature.number() as i64).to_string()),
        ],
    )
}

/// Builds the typed entry of a named function that is used as a value.
pub(super) fn function_entry(
    name: &str,
    function_type: &str,
    params: Option<&[String]>,
    result: Option<&str>,
    ssa: &mut LlvmBuilder,
) -> Option<(Signature, String)> {
    let signature = Signature::from_type_token(function_type, ssa)?;
    if name == "main"
        || ssa
            .function_layout_requirements(name)
            .is_some_and(|layouts| !layouts.is_empty())
        || !signature.matches(params?, result?)
    {
        return None;
    }
    let entry = format!("@__reml_typed_entry_{}", sanitize_llvm_ident(name));
    let args = signature
        .params
        .iter()
        .enumerate()
        .map(|(index, param)| (param.llvm.clone(), argument(index)))
        .collect();
    let ret = signature.result.llvm.clone();
    let function = LlvmFunction {
        name: entry.clone(),
        params: signature.entry_params(ssa),
        ret: ret.clone(),
        attributes: Vec::new(),
        blocks: vec![LlvmBlock {
            label: "entry".into(),
            instrs: vec![LlvmInstr::Call {
                result: Some("%result".into()),
                ret_ty: ret.clone(),
                callee: sanitize_llvm_global(name),
                args,
            }],
            terminator: LlvmTerminator::Ret(Some(format!("{ret} %result"))),
        }],
    };
    ssa.register_decl(function.describe_with_linkage("internal "));
    Some((signature, entry))
}

/// Registers the helper that calls a closure with this signature and returns its name.
/// The caller checks for a panic after the call.
fn register_invoke(signature: &Signature, ssa: &mut LlvmBuilder) -> String {
    let number = signature.number();
    let invoke = format!("@__reml_closure_invoke_{number:x}");
    let uniform = format!("@__reml_closure_invoke_boxed_{number:x}");
    let ret = &signature.result.llvm;
    let typed_params = signature
        .params
        .iter()
        .enumerate()
        .map(|(index, param)| format!(", {} {}", param.llvm, argument(index)))
        .collect::<String>();
    ssa.register_decl(uniform_call(uniform.clone(), signature, ssa).describe_with_linkage("internal "));
    ssa.register_decl(format!(
        "define internal {ret} {invoke}(ptr %closure{typed_params}) {{\n\
         entry:\n  %missing = icmp eq ptr %closure, null\n  br i1 %missing, label %uniform, label %present\n\
         present:\n  %tag_ptr = getelementptr inbounds i8, ptr %closure, i64 -4\n  %raw_tag = load i32, ptr %tag_ptr, align 4\n  %tag = and i32 %raw_tag, 65535\n  %is_closure = icmp eq i32 %tag, {REML_TAG_CLOSURE}\n  br i1 %is_closure, label %compare, label %uniform\n\
         compare:\n  %signature_ptr = getelementptr inbounds {CLOSURE_LAYOUT}, ptr %closure, i32 0, i32 6\n  %signature = load i64, ptr %signature_ptr\n  %same = icmp eq i64 %signature, {}\n  br i1 %same, label %typed, label %uniform\n\
         typed:\n  %env = load ptr, ptr %closure\n  %entry_ptr = getelementptr inbounds {CLOSURE_LAYOUT}, ptr %closure, i32 0, i32 5\n  %typed_entry = load ptr, ptr %entry_ptr\n  %typed_result = call {ret} %typed_entry(ptr %env{typed_params})\n  ret {ret} %typed_result\n\
         uniform:\n  %uniform_result = call {ret} {uniform}(ptr %closure{typed_params})\n  ret {ret} %uniform_result\n}}",
        number as i64
    ));
    invoke
}

/// Calls the uniform entry. It is kept out of line because the typed entry is the usual one.
fn uniform_call(name: String, signature: &Signature, ssa: &LlvmBuilder) -> LlvmFunction {
    let mut ssa = LlvmBuilder::new(&ssa.shared_context(), &name);
    let ptr = ssa.pointer_type();
    let mut instrs = Vec::new();
    let mut boxes = Vec::new();
    for (index, param) in signature.params.iter().enumerate() {
        let boxed = ensure_typed_call_arg_pointer(
            emitted(param.llvm.clone(), argument(index)),
            Some(&param.token),
            &mut ssa,
        );
        instrs.extend(boxed.instrs);
        boxes.push(emitted(boxed.ty, boxed.operand));
    }
    let owners = boxes
        .iter()
        .map(|value| value.operand.clone())
        .collect::<Vec<_>>();
    let (argv, argument_instrs) = emit_call_args_ptr(boxes, &mut ssa);
    instrs.extend(argument_instrs);
    let before = panic_flow::generation(&mut ssa, &mut instrs);
    let callee = "@reml_call_propagating";
    ssa.register_decl(format!("declare {ptr} {callee}({ptr}, i64, {ptr})"));
    let result = ssa.new_tmp("call");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ptr.clone(),
        callee: callee.into(),
        args: vec![
            (ptr.clone(), "%closure".into()),
            ("i64".into(), signature.params.len().to_string()),
            (ptr.clone(), argv),
        ],
    });
    for owner in owners {
        instrs.push(release_inline_arc(owner, &mut ssa));
    }
    let mut value = signature
        .result
        .unbox(emitted(ptr.clone(), result.clone()), &mut ssa);
    value.instrs.push(release_inline_arc(result, &mut ssa));
    let blocks = return_unless_panicked("entry", before, instrs, value, &mut ssa);
    let mut params = signature.entry_params(&ssa);
    params[0] = format!("{ptr} %closure");
    LlvmFunction {
        name,
        params,
        ret: signature.result.llvm.clone(),
        attributes: vec!["cold".into(), "noinline".into()],
        blocks,
    }
}

/// Returns `value`, or a placeholder when a panic started after `before` was read.
fn return_unless_panicked(
    label: &str,
    before: String,
    mut instrs: Vec<LlvmInstr>,
    value: EmittedValue,
    ssa: &mut LlvmBuilder,
) -> Vec<LlvmBlock> {
    let failed = panic_flow::changed(before, ssa, &mut instrs);
    vec![
        LlvmBlock {
            label: label.into(),
            instrs,
            terminator: LlvmTerminator::BrCond {
                cond: failed,
                then_bb: "panic".into(),
                else_bb: "result".into(),
            },
        },
        LlvmBlock {
            label: "panic".into(),
            instrs: Vec::new(),
            terminator: panic_flow::placeholder(&value.ty),
        },
        LlvmBlock {
            label: "result".into(),
            instrs: value.instrs,
            terminator: LlvmTerminator::Ret(Some(format!("{} {}", value.ty, value.operand))),
        },
    ]
}

/// Calls a closure with values that were already evaluated.
///
/// A boxed argument is unboxed here, and its owner stays with the caller.
pub(super) fn call(
    closure: &str,
    args: Vec<EmittedValue>,
    signature: &Signature,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let mut call_args = vec![(ssa.pointer_type(), closure.to_owned())];
    for (value, param) in args.into_iter().zip(&signature.params) {
        let value = param.unbox(value, ssa);
        instrs.extend(value.instrs);
        call_args.push((param.llvm.clone(), value.operand));
    }
    let callee = register_invoke(signature, ssa);
    let result = ssa.new_tmp("call");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: signature.result.llvm.clone(),
        callee,
        args: call_args,
    });
    emitted(signature.result.llvm.clone(), result)
}

fn emitted(ty: String, operand: String) -> EmittedValue {
    EmittedValue {
        ty,
        operand,
        instrs: Vec::new(),
    }
}
