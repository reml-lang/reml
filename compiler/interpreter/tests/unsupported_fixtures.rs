use reml_interpreter::ExecutableMirProgram;

#[test]
fn unsupported_wire_fixtures_are_fail_closed() {
    for (bytes, expected) in [
        (
            include_bytes!("examples/unsupported/dead_native.mir.json").as_slice(),
            "execution.mir.native_unsupported",
        ),
        (
            include_bytes!("examples/unsupported/extern.mir.json").as_slice(),
            "execution.mir.ffi_unsupported",
        ),
        (
            include_bytes!("examples/unsupported/pointer.mir.json").as_slice(),
            "execution.mir.pointer_unsupported",
        ),
        (
            include_bytes!("examples/unsupported/async.mir.json").as_slice(),
            "execution.mir.variant_unsupported",
        ),
    ] {
        assert_eq!(
            ExecutableMirProgram::load_json(bytes)
                .unwrap_err()
                .code
                .as_ref(),
            expected
        );
    }
}
