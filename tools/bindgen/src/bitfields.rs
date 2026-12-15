//! Clang が確認したビットフィールドの C アクセサーを生成する。

use super::{clang::Bitfield, resolve_path, BindgenConfig, BindgenError, ManifestAggregate};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};

type Fields = BTreeMap<String, Vec<Bitfield>>;

pub(super) fn select(
    config: &BindgenConfig,
    directory: &Path,
    discovered: &Fields,
) -> Result<(Fields, Option<PathBuf>), BindgenError> {
    if config.bitfield_accessors.is_empty() {
        return Ok((Fields::new(), None));
    }
    let path = config
        .accessor_output
        .as_deref()
        .filter(|path| !path.trim().is_empty())
        .ok_or_else(|| {
            BindgenError::ConfigInvalid("bitfield_accessors には accessor_output が必要です".into())
        })?;
    let path = resolve_path(directory, path);
    if path == resolve_path(directory, &config.output)
        || path == resolve_path(directory, &config.manifest)
    {
        return Err(BindgenError::ConfigInvalid(
            "accessor_output は束縛やマニフェストと別のファイルを指定してください".into(),
        ));
    }
    let mut selected = Fields::new();
    for (tag, names) in &config.bitfield_accessors {
        let fields = names
            .iter()
            .map(|name| {
                discovered
                    .get(tag)
                    .and_then(|fields| fields.iter().find(|field| field.name == *name))
                    .filter(|field| (1..=64).contains(&field.width))
                    .cloned()
                    .ok_or_else(|| {
                        BindgenError::ConfigInvalid(format!(
                            "構造体 `{tag}` のビットフィールド `{name}` の幅と符号を確認できません"
                        ))
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;
        selected.insert(tag.clone(), fields);
    }
    Ok((selected, Some(path)))
}

pub(super) fn c_prelude(headers: &[PathBuf]) -> Result<String, BindgenError> {
    let mut source = String::from("#include <stdint.h>\n");
    for header in headers {
        let header = header
            .canonicalize()
            .map_err(|error| BindgenError::GenerateFailed(error.to_string()))?;
        let include = header
            .to_str()
            .filter(|path| !path.contains(['\r', '\n', '"', '\\']))
            .ok_or_else(|| {
                BindgenError::GenerateFailed(format!(
                    "C の include に使えないパスです: {}",
                    header.display()
                ))
            })?;
        writeln!(source, "#include \"{include}\"").expect("String への書き込み");
    }
    Ok(source)
}

pub(super) fn render(
    selected: &Fields,
    aggregates: &[ManifestAggregate],
    reml: &mut String,
    c: &mut String,
) -> Result<(), BindgenError> {
    reml.push_str("\nextern \"C\" {\n");
    for (tag, fields) in selected {
        let repr = format!("C/bitfield/{tag}");
        let opaque = aggregates
            .iter()
            .find(|aggregate| aggregate.repr == repr)
            .ok_or_else(|| {
                BindgenError::GenerateFailed(format!(
                    "ビットフィールドの構造体 `{tag}` が欠けています"
                ))
            })?;
        for field in fields {
            render_field(tag, &opaque.name, field, reml, c);
        }
    }
    reml.push_str("}\n");
    Ok(())
}

fn render_field(tag: &str, name: &str, field: &Bitfield, reml: &mut String, c: &mut String) {
    let field_name = &field.name;
    let getter = format!("reml_get_{tag}_{field_name}");
    let setter = format!("reml_set_{tag}_{field_name}");
    let (c_ty, reml_ty) = if field.signed {
        ("int64_t", "i64")
    } else {
        ("uint64_t", "u64")
    };
    let pointer = format!("std.interop.c.memory.ForeignPtr<{name}>");
    write!(reml, "  @ownership(parameter: \"record\", mode: \"borrowed\")\n  pub fn {getter}(record: {pointer}) -> {reml_ty};\n")
        .expect("String への書き込み");
    write!(reml, "  @ownership(parameter: \"record\", mode: \"borrowed\", mutability: \"mut\")\n  pub fn {setter}(record: {pointer}, value: {reml_ty}) -> bool;\n").expect("String への書き込み");
    writeln!(
        c,
        "\n{c_ty} {getter}(const struct {tag} *record) {{ return record->{field_name}; }}\n\
                _Bool {setter}(struct {tag} *record, {c_ty} value) {{"
    )
    .expect("String への書き込み");
    if field.width < 64 {
        if field.signed {
            let bound = 1_u64 << (field.width - 1);
            writeln!(
                c,
                "    if (value < -INT64_C({bound}) || value > INT64_C({})) {{ return 0; }}",
                bound - 1
            )
            .expect("String への書き込み");
        } else {
            writeln!(
                c,
                "    if (value > UINT64_C({})) {{ return 0; }}",
                (1_u64 << field.width) - 1
            )
            .expect("String への書き込み");
        }
    }
    writeln!(c, "    record->{field_name} = value;\n    return 1;\n}}")
        .expect("String への書き込み");
}
