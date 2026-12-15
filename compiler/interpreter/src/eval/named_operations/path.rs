//! Path と PathBuf の字句操作。

use super::super::*;
use super::ValueOperationContext;
use reml_runtime_core::path::{
    is_absolute_component, is_drive_prefix, is_separator, normalize, relative_path, root_length,
    validate_path_text, PathTextError,
};

fn path_text_error(text: &str, error: PathTextError) -> MirValue {
    let kind = match error {
        PathTextError::Empty => "Empty",
        PathTextError::NullByte => "NullByte",
        PathTextError::IncompleteUnc => "InvalidEncoding",
    };
    mir_path_error(text, kind, error.message())
}

pub(in crate::eval) fn call(
    context: &mut ValueOperationContext<'_>,
    name: &str,
    args: Vec<MirValue>,
) -> Result<MirValue, MirDiagnostic> {
    let mismatch = || {
        at_expr(
            context.function_name,
            context.expr,
            "execution.mir.type_contract_missing",
            format!("{name} argument mismatch"),
        )
    };
    let native = EffectiveStyle::native();
    let result = match (name, args.as_slice()) {
        ("std.path.NATIVE", []) => adt("PathStyle::Native", vec![]),
        ("std.path.POSIX", []) => adt("PathStyle::Posix", vec![]),
        ("std.path.WINDOWS", []) => adt("PathStyle::Windows", vec![]),
        ("std.path.from_string", [MirValue::String(text)]) => mir_path("@Path", text),
        ("std.path.parse" | "std.path.path", [MirValue::String(text)]) => {
            let kind = if name == "std.path.parse" {
                "@Path"
            } else {
                "@PathBuf"
            };
            parse(text, native, kind)
        }
        (
            "std.path.parse_with_style" | "std.path.path_with_style",
            [MirValue::String(text), style],
        ) => {
            let style = mir_decode_path_style(style).ok_or_else(mismatch)?;
            let kind = if name == "std.path.parse_with_style" {
                "@Path"
            } else {
                "@PathBuf"
            };
            parse(text, style, kind)
        }
        (
            "std.path.is_absolute_str" | "std.path.normalize_path_str",
            [MirValue::String(text), style],
        ) => {
            let style = mir_decode_path_style(style).ok_or_else(mismatch)?;
            if name == "std.path.is_absolute_str" {
                MirValue::Bool(is_absolute_component(text, style))
            } else {
                match normalize(text, style) {
                    Ok(normalized) => adt("Ok", vec![MirValue::String(normalized)]),
                    Err(error) => path_text_error(text, error),
                }
            }
        }
        ("std.path.relative_to", [base, target]) => {
            let parts = |value| mir_path_text(value, "@Path").zip(mir_path_style(value));
            let base = parts(base).ok_or_else(mismatch)?;
            let target = parts(target).ok_or_else(mismatch)?;
            match relative_path(base, target) {
                Ok(relative) => adt("Ok", vec![mir_path_with_style("@Path", &relative, base.1)]),
                Err((error, path)) => {
                    let (kind, _, message) = error.diagnostic();
                    mir_path_error(path, kind, message)
                }
            }
        }
        (
            "std.path.sandbox_path" | "std.path.resolve_under" | "std.path.resolve_under_lexically",
            [first, second],
        ) => {
            let relative_only = name != "std.path.sandbox_path";
            let (candidate, root, kind) = if relative_only {
                (second, first, "@Path")
            } else {
                (first, second, "@PathBuf")
            };
            let text_and_style =
                |value| Some((mir_path_text(value, kind)?, mir_path_style(value)?));
            mir_sandbox_path(
                text_and_style(candidate).ok_or_else(mismatch)?,
                text_and_style(root).ok_or_else(mismatch)?,
                relative_only,
            )
        }
        ("std.path.join", [base, MirValue::String(segment)]) => {
            let style = mir_path_style(base).ok_or_else(mismatch)?;
            let base = mir_path_text(base, "@PathBuf").ok_or_else(mismatch)?;
            join(base, segment, style)
        }
        (operation, [value]) => {
            let kind = if matches!(
                operation,
                "std.path.is_absolute" | "std.path.to_string" | "std.path.normalize_lexically"
            ) {
                "@Path"
            } else {
                "@PathBuf"
            };
            let style = mir_path_style(value).ok_or_else(mismatch)?;
            let text = mir_path_text(value, kind).ok_or_else(mismatch)?;
            match operation {
                "std.path.is_absolute" => MirValue::Bool(is_absolute_component(text, style)),
                "std.path.to_string" => MirValue::String(text.into()),
                "std.path.normalize_lexically" => match normalize(text, style) {
                    Ok(normalized) => {
                        adt("Ok", vec![mir_path_with_style(kind, &normalized, style)])
                    }
                    Err(error) => path_text_error(text, error),
                },
                "std.path.normalize" => {
                    let normalized = normalize(text, style).map_err(|error| {
                        at_expr(
                            context.function_name,
                            context.expr,
                            "execution.mir.type_contract_missing",
                            error.message(),
                        )
                    })?;
                    mir_path_with_style(kind, &normalized, style)
                }
                "std.path.components"
                | "std.path.parent"
                | "std.path.filename"
                | "std.path.extension" => path_buf_query(operation, text, style),
                _ => return Err(mismatch()),
            }
        }
        _ => return Err(mismatch()),
    };
    context.allocate(result)
}

fn parse(text: &str, style: EffectiveStyle, kind: &str) -> MirValue {
    match validate_path_text(text, style) {
        Ok(()) => adt("Ok", vec![mir_path_with_style(kind, text, style)]),
        Err(error) => path_text_error(text, error),
    }
}

fn join(base: &str, segment: &str, style: EffectiveStyle) -> MirValue {
    if segment.is_empty() {
        return mir_path_error(segment, "Empty", "join segment must not be empty");
    }
    if segment.contains('\0') {
        return mir_path_error(segment, "NullByte", "join segment contains NUL");
    }
    let drive = |text| style == EffectiveStyle::Windows && is_drive_prefix(text);
    if is_absolute_component(segment, style) || drive(segment) {
        return mir_path_error(segment, "InvalidEncoding", "join segment must be relative");
    }
    let mut joined = base.to_owned();
    if !(base.ends_with(|ch| is_separator(ch, style)) || base.len() == 2 && drive(base)) {
        joined.push(style.separator_char());
    }
    joined.push_str(segment);
    adt("Ok", vec![mir_path_with_style("@PathBuf", &joined, style)])
}

fn path_buf_query(operation: &str, text: &str, style: EffectiveStyle) -> MirValue {
    let separator = |ch| is_separator(ch, style);
    let root = root_length(text, style).expect("PathBuf has a validated root");
    let body = &text[root..];
    if operation == "std.path.components" {
        return MirValue::Array(
            (root > 0)
                .then_some(&text[..root])
                .into_iter()
                .chain(body.split(separator).filter(|part| !part.is_empty()))
                .map(|part| MirValue::String(part.into()))
                .collect(),
        );
    }
    let some = |value| adt("Some", vec![value]);
    let none = || adt("None", vec![]);
    if operation == "std.path.parent" {
        let body = body.trim_end_matches(separator);
        if body.is_empty() {
            return none();
        }
        let parent = body
            .rsplit_once(separator)
            .map_or("", |(parent, _)| parent.trim_end_matches(separator));
        let prefix = &text[..root + parent.len()];
        return if prefix.is_empty() {
            none()
        } else {
            some(mir_path_with_style("@PathBuf", prefix, style))
        };
    }
    let filename = body.rsplit(separator).next().unwrap_or_default();
    if filename.is_empty() {
        return none();
    }
    if operation == "std.path.filename" {
        return some(MirValue::String(filename.into()));
    }
    match filename.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() && !extension.is_empty() => {
            some(MirValue::String(extension.into()))
        }
        _ => none(),
    }
}
