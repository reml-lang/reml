//! Lowers MIR value expressions. The parent entry point controls location markers and shared rejection rules.
pub(super) mod asm;
pub(super) mod binary;
pub(super) mod block;
pub(super) mod call;
pub(super) mod cast;
pub(super) mod closure;
pub(super) mod control;
pub(super) mod effect;
pub(super) mod field;
pub(super) mod format;
pub(super) mod function_address;
pub(super) mod identifier;
pub(super) mod literal;
pub(super) mod llvm_ir;
mod observe;
pub(super) mod preflight;
pub(super) mod projection;
pub(super) mod recovery;
