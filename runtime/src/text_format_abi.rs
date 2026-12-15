//! Internal ABI implementation for format segment parsing, type-specific rendering, and output construction.
use crate::{
    reml_boxed_int_is_unsigned, reml_get_type_tag, reml_unbox_bool, reml_unbox_char, reml_unbox_float,
    reml_unbox_i64, reml_unbox_string, runtime_string_from_abi, runtime_string_to_abi, REML_TAG_BOOL,
    REML_TAG_CHAR, REML_TAG_FLOAT, REML_TAG_INT, REML_TAG_STRING,
};
use std::{
    ffi::c_void,
    fmt::{Binary, Display, LowerHex, Octal, UpperHex},
};

#[derive(Clone, Debug)]
enum RuntimeFormatSegment {
    Text(String),
    Placeholder { spec: Option<String> },
}

fn runtime_format_error() -> crate::parse::ffi::reml_string_t {
    unsafe { runtime_string_to_abi("[format error]") }
}

fn runtime_parse_format_segments(template: &str) -> Option<Vec<RuntimeFormatSegment>> {
    let mut chars = template.chars().peekable();
    let mut text = String::new();
    let mut segments = Vec::new();
    while let Some(ch) = chars.next() {
        match ch {
            '{' => {
                if matches!(chars.peek(), Some('{')) {
                    chars.next();
                    text.push('{');
                    continue;
                }
                if !text.is_empty() {
                    segments.push(RuntimeFormatSegment::Text(std::mem::take(&mut text)));
                }
                let (inner, closed) = read_placeholder_body(&mut chars);
                if !closed {
                    return None;
                }
                let spec = parse_placeholder_spec(&inner)?;
                segments.push(RuntimeFormatSegment::Placeholder { spec });
            }
            '}' => {
                if matches!(chars.peek(), Some('}')) {
                    chars.next();
                    text.push('}');
                } else {
                    return None;
                }
            }
            _ => text.push(ch),
        }
    }
    if !text.is_empty() {
        segments.push(RuntimeFormatSegment::Text(text));
    }
    Some(segments)
}

// Return the scan result and preserve the caller's ownership of inner until the branch exits.
fn read_placeholder_body(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> (String, bool) {
    let mut inner = String::new();
    let mut closed = false;
    for next in chars.by_ref() {
        if next == '}' {
            closed = true;
            break;
        }
        inner.push(next);
    }
    (inner, closed)
}

fn parse_placeholder_spec(inner: &str) -> Option<Option<String>> {
    if inner.is_empty() {
        Some(None)
    } else {
        let spec = inner.strip_prefix(':')?;
        if spec.is_empty() {
            return None;
        }
        Some(Some(spec.to_string()))
    }
}

fn runtime_apply_alignment(mut rendered: String, spec: &str) -> Option<String> {
    let mut chars = spec.chars();
    let align = chars.next()?;
    let width: usize = chars.as_str().parse().ok()?;
    let current = rendered.chars().count();
    if current >= width {
        return Some(rendered);
    }
    let pad = width - current;
    match align {
        '<' => rendered.push_str(&" ".repeat(pad)),
        '>' => rendered = format!("{}{}", " ".repeat(pad), rendered),
        '^' => {
            let left = pad / 2;
            let right = pad - left;
            rendered = format!("{}{}{}", " ".repeat(left), rendered, " ".repeat(right));
        }
        _ => return None,
    }
    Some(rendered)
}

unsafe fn runtime_render_format_value(value: *mut c_void, spec: Option<&str>) -> Option<String> {
    let rendered = match unsafe { reml_get_type_tag(value) } {
        REML_TAG_STRING => {
            let text = unsafe { runtime_string_from_abi(reml_unbox_string(value)) };
            match spec {
                Some(spec) if spec.starts_with(['<', '>', '^']) => {
                    runtime_apply_alignment(text, spec)?
                }
                _ => text,
            }
        }
        REML_TAG_INT if unsafe { reml_boxed_int_is_unsigned(value) } => {
            render_format_int(unsafe { reml_unbox_i64(value) } as u64, spec)?
        }
        REML_TAG_INT => render_format_int(unsafe { reml_unbox_i64(value) }, spec)?,

        REML_TAG_FLOAT => render_format_float(unsafe { reml_unbox_float(value) }, spec)?,

        REML_TAG_BOOL => render_format_bool(unsafe { reml_unbox_bool(value) }, spec)?,

        REML_TAG_CHAR => {
            render_format_char(char::from_u32(unsafe { reml_unbox_char(value) })?, spec)?
        }

        _ => return None,
    };
    Some(rendered)
}

fn render_format_int(
    value: impl Display + LowerHex + UpperHex + Binary + Octal,
    spec: Option<&str>,
) -> Option<String> {
    Some(match spec {
        None | Some("?") => value.to_string(),
        Some(spec) if spec.starts_with('<') || spec.starts_with('>') || spec.starts_with('^') => {
            runtime_apply_alignment(value.to_string(), spec)?
        }
        Some(spec) => reml_text_core::integer_format::IntegerFormat::parse(spec)?.render(value),
    })
}

fn render_format_float(value: f64, spec: Option<&str>) -> Option<String> {
    Some(match spec {
        None | Some("?") => value.to_string(),
        Some(spec) if spec.starts_with('.') => {
            let precision: usize = spec[1..].parse().ok()?;
            format!("{value:.precision$}")
        }
        Some(spec) if spec.starts_with('<') || spec.starts_with('>') || spec.starts_with('^') => {
            runtime_apply_alignment(value.to_string(), spec)?
        }
        _ => return None,
    })
}

fn render_format_bool(value: bool, spec: Option<&str>) -> Option<String> {
    Some(match spec {
        None | Some("?") => value.to_string(),
        Some(spec) if spec.starts_with('<') || spec.starts_with('>') || spec.starts_with('^') => {
            runtime_apply_alignment(value.to_string(), spec)?
        }
        _ => return None,
    })
}

fn render_format_char(value: char, spec: Option<&str>) -> Option<String> {
    Some(match spec {
        None | Some("?") => value.to_string(),
        Some(spec) if spec.starts_with('<') || spec.starts_with('>') || spec.starts_with('^') => {
            runtime_apply_alignment(value.to_string(), spec)?
        }
        _ => return None,
    })
}

#[export_name = "reml_std_text_format"]
pub extern "C" fn reml_runtime_std_text_format(
    template: crate::parse::ffi::reml_string_t,
    argc: i64,
    argv: *mut *mut c_void,
) -> crate::parse::ffi::reml_string_t {
    let template = unsafe { runtime_string_from_abi(template) };
    let Some(segments) = runtime_parse_format_segments(&template) else {
        return runtime_format_error();
    };
    let argc = argc.max(0) as usize;
    let args = if argc == 0 || argv.is_null() {
        &[][..]
    } else {
        unsafe { std::slice::from_raw_parts(argv, argc) }
    };
    let expected = segments
        .iter()
        .filter(|segment| matches!(segment, RuntimeFormatSegment::Placeholder { .. }))
        .count();
    if expected != args.len() {
        return runtime_format_error();
    }
    let mut builder = crate::text::TextBuilder::new();
    let Some(()) = build_formatted_text(&mut builder, &segments, args) else {
        return runtime_format_error();
    };
    match builder.finish() {
        Ok(rendered) => unsafe { runtime_string_to_abi(rendered.as_str()) },
        Err(_) => runtime_format_error(),
    }
}

// Arity was checked at the entry point. Borrow native inputs and keep rendered alive until the append completes.
fn build_formatted_text(
    builder: &mut crate::text::TextBuilder,
    segments: &[RuntimeFormatSegment],
    args: &[*mut c_void],
) -> Option<()> {
    let mut arg_index = 0usize;
    for segment in segments {
        match segment {
            RuntimeFormatSegment::Text(text) => {
                builder.push_str(&crate::text::Str::from(text.as_str()));
            }
            RuntimeFormatSegment::Placeholder { spec } => {
                let rendered =
                    unsafe { runtime_render_format_value(args[arg_index], spec.as_deref()) }?;
                builder.push_str(&crate::text::Str::from(rendered.as_str()));
                arg_index += 1;
            }
        }
    }
    Some(())
}

#[cfg(test)]
mod format_boundary_tests {
    use super::*;
    use crate::{
        dec_ref, reml_box_bool, reml_box_char, reml_box_float, reml_box_i64, runtime_box_string,
        runtime_release_string_abi,
    };

    fn format(template: &str, args: &mut [*mut c_void], argc: i64, null_argv: bool) -> String {
        let input = unsafe { runtime_string_to_abi(template) };
        let output = reml_runtime_std_text_format(
            input,
            argc,
            if null_argv {
                std::ptr::null_mut()
            } else {
                args.as_mut_ptr()
            },
        );
        assert_eq!(unsafe { runtime_string_from_abi(input) }, template);
        let rendered = unsafe { runtime_string_from_abi(output) };
        unsafe {
            runtime_release_string_abi(output);
            runtime_release_string_abi(input);
        }
        rendered
    }

    #[test]
    fn malformed_template_and_arity_precede_native_argument_access() {
        let mut invalid = [std::ptr::null_mut()];
        for template in ["{", "}", "{name}", "{:}", "{:x"] {
            assert_eq!(format(template, &mut invalid, 1, false), "[format error]");
        }
        assert_eq!(format("{} {}", &mut invalid, 1, false), "[format error]");
        assert_eq!(format("{{}}", &mut [], -1, false), "{}");
        assert_eq!(format("plain", &mut [], 1, true), "plain");
        assert_eq!(format("{}", &mut [], 1, true), "[format error]");
    }

    #[test]
    fn native_type_specs_and_borrowed_inputs_remain_compatible() {
        let string = unsafe { runtime_box_string("文字") };
        let integer = unsafe { reml_box_i64(15) };
        let float = unsafe { reml_box_float(1.25) };
        let boolean = unsafe { reml_box_bool(1) };
        let character = unsafe { reml_box_char('界' as u32) };
        let mut args = [
            string, integer, integer, integer, integer, integer, float, boolean, character,
        ];
        assert_eq!(
            format(
                "{:unknown}|{:x}|{:X}|{:b}|{:o}|{:04}|{:.1}|{:>6}|{:^4}",
                &mut args,
                9,
                false
            ),
            "文字|f|F|1111|17|0015|1.2|  true| 界  "
        );
        assert_eq!(
            unsafe { runtime_render_format_value(string, Some("unknown")) },
            Some("文字".to_owned())
        );
        let mut strings = [string; 3];
        assert_eq!(
            format("{:<5}|{:>5}|{:^5}", &mut strings, 3, false),
            "文字   |   文字| 文字  "
        );
        assert_eq!(
            unsafe { runtime_render_format_value(integer, Some("unknown")) },
            None
        );
        assert_eq!(
            unsafe { runtime_render_format_value(float, Some(".bad")) },
            None
        );
        assert_eq!(
            unsafe { runtime_render_format_value(boolean, Some("x")) },
            None
        );
        assert_eq!(
            unsafe { runtime_render_format_value(character, Some("<3")) },
            Some("界  ".to_owned())
        );
        for value in [string, integer, float, boolean, character] {
            unsafe {
                dec_ref(value);
            }
        }
    }

    #[test]
    fn alignment_counts_scalars_and_preserves_early_width_return() {
        assert_eq!(
            runtime_apply_alignment("界".to_owned(), ">3"),
            Some("  界".to_owned())
        );
        assert_eq!(
            runtime_apply_alignment("abcd".to_owned(), "!2"),
            Some("abcd".to_owned())
        );
        assert_eq!(runtime_apply_alignment("a".to_owned(), "!2"), None);
        assert_eq!(runtime_apply_alignment("a".to_owned(), "<bad"), None);
    }
}
