//! Tests CLI results, rejection behavior, and ownership.
use super::*;

pub(super) fn std_system_flags_bridge_supports_compiled_parse_flags_smoke() {
    let builder = unsafe { Flags_u002Ebuilder() };
    let builder = unsafe {
        CliBuilder_u002Eflag(
            builder,
            crate::parse::ffi::reml_string_t {
                data: "verbose".as_ptr(),
                length: "verbose".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "verbose log".as_ptr(),
                length: "verbose log".len() as i64,
            },
        )
    };
    let builder = unsafe {
        CliBuilder_u002Earg(
            builder,
            crate::parse::ffi::reml_string_t {
                data: "input".as_ptr(),
                length: "input".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "input file".as_ptr(),
                length: "input file".len() as i64,
            },
        )
    };
    let spec = unsafe { CliBuilder_u002Ebuild(builder) };
    assert!(
        !spec.is_null(),
        "builder/build should produce a cli spec handle"
    );

    let parsed =
        unsafe { Flags_u002Eparse(spec, build_string_array(&["--verbose", "input.reml"])) };
    let values = decode_ok_payload(parsed);
    assert!(
        unsafe {
            Flags_u002Eget_flag(
                values,
                crate::parse::ffi::reml_string_t {
                    data: "verbose".as_ptr(),
                    length: "verbose".len() as i64,
                },
            )
        },
        "get_flag should observe the parsed verbose flag"
    );

    let input = unsafe {
        Flags_u002Eget_arg(
            values,
            crate::parse::ffi::reml_string_t {
                data: "input".as_ptr(),
                length: "input".len() as i64,
            },
        )
    };
    assert!(!input.is_null(), "get_arg should produce Some(path)");
    let input = unsafe { super::super::config_string_from_value(input) }
        .expect("option payload should decode")
        .expect("input payload should be present");
    assert_eq!(input, "input.reml");
}

pub(super) fn std_system_flags_bridge_supports_compiled_command_smoke() {
    let child = unsafe { Flags_u002Ebuilder() };
    let child = unsafe {
        CliBuilder_u002Earg(
            child,
            crate::parse::ffi::reml_string_t {
                data: "input".as_ptr(),
                length: "input".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "input file".as_ptr(),
                length: "input file".len() as i64,
            },
        )
    };
    let child = unsafe {
        CliBuilder_u002Earg(
            child,
            crate::parse::ffi::reml_string_t {
                data: "output".as_ptr(),
                length: "output".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "output file".as_ptr(),
                length: "output file".len() as i64,
            },
        )
    };
    let child = unsafe { CliBuilder_u002Ebuild(child) };

    let root = unsafe { Flags_u002Ebuilder() };
    let root = unsafe {
        CliBuilder_u002Ecommand(
            root,
            crate::parse::ffi::reml_string_t {
                data: "format".as_ptr(),
                length: "format".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "format input".as_ptr(),
                length: "format input".len() as i64,
            },
            child,
        )
    };
    let root = unsafe { CliBuilder_u002Ebuild(root) };

    let parsed = unsafe {
        Flags_u002Eparse(
            root,
            build_string_array(&["format", "sample.reml", "out.reml"]),
        )
    };
    let values = decode_ok_payload(parsed);
    let input = unsafe {
        Flags_u002Eget_arg(
            values,
            crate::parse::ffi::reml_string_t {
                data: "input".as_ptr(),
                length: "input".len() as i64,
            },
        )
    };
    let output = unsafe {
        Flags_u002Eget_arg(
            values,
            crate::parse::ffi::reml_string_t {
                data: "output".as_ptr(),
                length: "output".len() as i64,
            },
        )
    };
    let input = unsafe { super::super::config_string_from_value(input) }
        .expect("input option payload should decode")
        .expect("input should be present");
    let output = unsafe { super::super::config_string_from_value(output) }
        .expect("output option payload should decode")
        .expect("output should be present");
    assert_eq!(input, "sample.reml");
    assert_eq!(output, "out.reml");
}

pub(super) fn std_system_flags_bridge_supports_compiled_validate_smoke() {
    let parse = unsafe { Flags_u002Ebuilder() };
    let parse = unsafe {
        CliBuilder_u002Earg(
            parse,
            crate::parse::ffi::reml_string_t {
                data: "input".as_ptr(),
                length: "input".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "input file".as_ptr(),
                length: "input file".len() as i64,
            },
        )
    };
    let parse = unsafe { CliBuilder_u002Ebuild(parse) };

    let validate = unsafe { Flags_u002Ebuilder() };
    let validate = unsafe {
        CliBuilder_u002Eflag(
            validate,
            crate::parse::ffi::reml_string_t {
                data: "strict".as_ptr(),
                length: "strict".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "strict mode".as_ptr(),
                length: "strict mode".len() as i64,
            },
        )
    };
    let validate = unsafe {
        CliBuilder_u002Earg(
            validate,
            crate::parse::ffi::reml_string_t {
                data: "input".as_ptr(),
                length: "input".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "input file".as_ptr(),
                length: "input file".len() as i64,
            },
        )
    };
    let validate = unsafe { CliBuilder_u002Ebuild(validate) };

    let format = unsafe { Flags_u002Ebuilder() };
    let format = unsafe {
        CliBuilder_u002Earg(
            format,
            crate::parse::ffi::reml_string_t {
                data: "input".as_ptr(),
                length: "input".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "input file".as_ptr(),
                length: "input file".len() as i64,
            },
        )
    };
    let format = unsafe {
        CliBuilder_u002Earg(
            format,
            crate::parse::ffi::reml_string_t {
                data: "output".as_ptr(),
                length: "output".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "output file".as_ptr(),
                length: "output file".len() as i64,
            },
        )
    };
    let format = unsafe { CliBuilder_u002Ebuild(format) };

    let root = unsafe { Flags_u002Ebuilder() };
    let root = unsafe {
        CliBuilder_u002Ecommand(
            root,
            crate::parse::ffi::reml_string_t {
                data: "parse".as_ptr(),
                length: "parse".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "parse input".as_ptr(),
                length: "parse input".len() as i64,
            },
            parse,
        )
    };
    let root = unsafe {
        CliBuilder_u002Ecommand(
            root,
            crate::parse::ffi::reml_string_t {
                data: "validate".as_ptr(),
                length: "validate".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "validate input".as_ptr(),
                length: "validate input".len() as i64,
            },
            validate,
        )
    };
    let root = unsafe {
        CliBuilder_u002Ecommand(
            root,
            crate::parse::ffi::reml_string_t {
                data: "format".as_ptr(),
                length: "format".len() as i64,
            },
            crate::parse::ffi::reml_string_t {
                data: "format input".as_ptr(),
                length: "format input".len() as i64,
            },
            format,
        )
    };
    let root = unsafe { CliBuilder_u002Ebuild(root) };

    let parsed = unsafe {
        Flags_u002Eparse(
            root,
            build_string_array(&["validate", "--strict", "sample.reml"]),
        )
    };
    let values = decode_ok_payload(parsed);
    assert!(
        unsafe {
            Flags_u002Eget_flag(
                values,
                crate::parse::ffi::reml_string_t {
                    data: "strict".as_ptr(),
                    length: "strict".len() as i64,
                },
            )
        },
        "strict flag should survive command subtree parse"
    );
    let input = unsafe {
        Flags_u002Eget_arg(
            values,
            crate::parse::ffi::reml_string_t {
                data: "input".as_ptr(),
                length: "input".len() as i64,
            },
        )
    };
    let input = unsafe { super::super::config_string_from_value(input) }
        .expect("input option payload should decode")
        .expect("input should be present");
    assert_eq!(input, "sample.reml");
}
