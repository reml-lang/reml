//! Tests I/O output, rejected inputs, and boundaries.
use super::*;

#[test]
fn io_stream_rejects_arity_without_lowering_callback_or_resource() {
    for kind in [
        BuiltinCallKind::IoStreamFlush,
        BuiltinCallKind::IoStreamRead,
        BuiltinCallKind::IoStreamReadExact,
        BuiltinCallKind::IoStreamWrite,
        BuiltinCallKind::IoStreamWriteAll,
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "io_stream_rejection");
        assert!(emit_builtin_call_with_result(
            kind,
            &[usize::MAX; 4],
            &HashMap::new(),
            &mut ssa,
            None
        )
        .is_none());
        assert_eq!(ssa.counter, 0, "{kind:?}");
        assert!(ssa.module_decls.borrow().entries.is_empty());
        assert!(ssa.lowering_diagnostics.borrow().is_empty());
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
    }
}
