use reml_frontend::{
    attribute_registry::{lookup_attribute, AttributeTarget, ATTRIBUTE_SPECS},
    diagnostic::FrontendDiagnostic,
    parser::ParserDriver,
};
use std::{collections::HashSet, fs, path::Path};

fn has_code(source: &str, expected: &str) -> bool {
    ParserDriver::parse(source)
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code.as_deref() == Some(expected))
}

fn diagnostic_for_reason(source: &str, expected_reason: &str) -> FrontendDiagnostic {
    ParserDriver::parse(source)
        .diagnostics
        .into_iter()
        .find(|diagnostic| {
            diagnostic
                .extensions
                .get("attribute")
                .and_then(|attribute| attribute.get("reason"))
                .and_then(serde_json::Value::as_str)
                == Some(expected_reason)
        })
        .unwrap_or_else(|| panic!("missing attribute reason `{expected_reason}`"))
}

#[test]
fn attribute_groups_keep_item_order_and_individual_spans() {
    let source = "@pure @ [inline(\"always\"), no_panic,] @[must_use]\nfn value() = 1";
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let module = result.value.unwrap();
    let attrs = &module.functions[0].attrs;
    assert_eq!(
        attrs
            .iter()
            .map(|a| &source[a.span.start as usize..a.span.end as usize])
            .collect::<Vec<_>>(),
        ["@pure", "inline(\"always\")", "no_panic", "must_use"]
    );
    for source in [
        "@[\n tag(\"unit\", \"fast\"),\n timeout(\"2s\"),\n serial(reason: \"時計, ]\"),\n]\ntest adds_values \"合計\" { expect 1 + 1 == 2 }",
        "extern \"C\" { @[callconv(\"c\"), link_name(\"puts\")] fn puts(x: int) -> int; }",
        "fn value() = @[cfg(not(feature: \"off\"))] { 1 }",
        "fn main() -> int = match [20, 22] with | [pure, inline] as pair -> pure + inline | _ -> 0",
    ] {
        let result = ParserDriver::parse(source);
        assert!(result.diagnostics.is_empty(), "{source}: {:?}", result.diagnostics);
    }
}

#[test]
fn group_diagnostics_point_to_the_item_and_preserve_the_first_occurrence() {
    let source = "@pure @[inline, pure] @[pure]\nfn value() = 1";
    let result = ParserDriver::parse(source);
    let duplicates = result
        .diagnostics
        .iter()
        .filter(|d| d.code.as_deref() == Some("language.attribute.duplicate"))
        .collect::<Vec<_>>();
    assert_eq!(duplicates.len(), 2);
    for (d, start) in duplicates.iter().zip([16, 24]) {
        assert_eq!(
            d.primary_span(),
            Some(reml_frontend::Span::new(start, start + 4))
        );
        assert_eq!(d.notes[0].span, Some(reml_frontend::Span::new(0, 5)));
    }
    let result = ParserDriver::parse("@[pure, inlne]\nfn value() = 1");
    let d = &result.diagnostics[0];
    assert_eq!(d.code.as_deref(), Some("language.attribute.unknown"));
    assert_eq!(d.primary_span(), Some(reml_frontend::Span::new(8, 13)));
    assert!(d.notes[0].message.contains("inline") && !d.notes[0].message.contains('@'));
    for (prefix, code) in [
        (
            "@[inline, inline(\"never\")]",
            "language.attribute.duplicate",
        ),
        (
            "@[pure, link_name(\"x\")]",
            "language.attribute.invalid_target",
        ),
        (
            "@[pure(\"x\"), inline]",
            "language.attribute.invalid_arguments",
        ),
        (
            "@[cfg(feature: \"off\"), puer]",
            "language.attribute.unknown",
        ),
    ] {
        assert!(
            has_code(&format!("{prefix}\nfn value() = 1"), code),
            "{prefix}"
        );
    }
    assert!(has_code(
        "@[tag(\"unit\", \"fast\"), tag(\"unit\")]\ntest name \"例\" { expect true }",
        "language.attribute.duplicate"
    ));
}

#[test]
fn malformed_groups_are_not_silently_discarded() {
    for prefix in [
        "@[]",
        "@[,]",
        "@[pure inline]",
        "@[pure\ninline]",
        "@[pure,, inline]",
        "@[pure, @inline]",
        "@[pure, @[inline]]",
        "@[[pure]]",
        "@[pure, inline",
        "#[pure, inline]",
    ] {
        let result = ParserDriver::parse(&format!("{prefix}\npub fn value() = 1"));
        assert!(!result.diagnostics.is_empty(), "{prefix}");
        if prefix.starts_with('@') {
            let diagnostic = &result.diagnostics[0];
            assert!(
                diagnostic.message.contains("属性"),
                "{prefix}: {}",
                diagnostic.message
            );
            if !prefix.ends_with(']') {
                assert_eq!(diagnostic.extensions["syntax_insertion"]["text"], "]");
                assert_eq!(result.value.unwrap().functions[0].name.name, "value");
            }
        }
    }
}

#[test]
fn unknown_attribute_is_rejected_with_suggestion() {
    let result = ParserDriver::parse("@must_ues\nfn value() = 1");
    let diagnostic = result
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code.as_deref() == Some("language.attribute.unknown"))
        .expect("unknown attribute diagnostic");
    assert!(
        diagnostic
            .notes
            .iter()
            .any(|note| note.message.contains("@must_use")),
        "typo suggestion should name @must_use: {:?}",
        diagnostic.notes
    );
}

#[test]
fn invalid_target_arguments_and_duplicates_are_rejected() {
    assert!(has_code(
        "@link_name(\"value\")\nfn value() = 1",
        "language.attribute.invalid_target"
    ));
    assert!(has_code(
        "@pure(\"unexpected\")\nfn value() = 1",
        "language.attribute.invalid_arguments"
    ));
    assert!(has_code(
        "@pure\n@pure\nfn value() = 1",
        "language.attribute.duplicate"
    ));
}

#[test]
fn canonical_names_are_registered_and_retired_aliases_are_rejected() {
    for source in [
        "extern \"C\" { @link_name(\"puts\") fn puts(x: int) -> int; }",
        "extern \"C\" { @callconv(\"c\") @link_name(\"puts\") fn puts(x: int) -> int; }",
    ] {
        let result = ParserDriver::parse(source);
        assert!(
            result.diagnostics.iter().all(|diagnostic| !diagnostic
                .code
                .as_deref()
                .is_some_and(|code| { code.starts_with("language.attribute") })),
            "registered attribute should pass registry validation: {:?}",
            result.diagnostics
        );
    }
    for source in [
        "extern \"C\" { @ffi_link_name(\"puts\") fn puts(x: int) -> int; }",
        "extern \"C\" { @calling_convention(\"c\") @link_name(\"puts\") fn puts(x: int) -> int; }",
    ] {
        assert!(has_code(source, "language.attribute.unknown"));
    }
}

#[test]
fn known_attribute_unknown_fields_are_fail_closed() {
    for source in [
        "@dsl_export(unknown_contract: \"silently ignored\")\npub fn export_dsl() = 1",
        "@requires_capability(id: \"net.connect\", stage: \"stable\", unknown_contract: \"ignored\")\nfn privileged() = 1",
    ] {
        let diagnostic = diagnostic_for_reason(source, "unknown_argument");
        assert_eq!(
            diagnostic.code.as_deref(),
            Some("language.attribute.invalid_arguments")
        );
        assert!(diagnostic
            .codes
            .iter()
            .any(|code| code == "language.attribute.argument.unknown"));
    }
}

#[test]
fn field_types_alias_conflicts_and_required_fields_are_checked() {
    let type_mismatch = diagnostic_for_reason(
        "@dsl_export(name: 42)\npub fn export_dsl() = 1",
        "argument_type_mismatch",
    );
    assert_eq!(type_mismatch.extensions["attribute"]["field"], "name");

    let retired_alias = diagnostic_for_reason(
        "@dsl_export(requires_capabilities: [\"fs\"], capabilities: [\"audit\"])\npub fn export_dsl() = 1",
        "unknown_argument",
    );
    assert_eq!(
        retired_alias.extensions["attribute"]["field"],
        "capabilities"
    );

    let missing = diagnostic_for_reason(
        "@requires_capability\nfn privileged() = 1",
        "missing_argument",
    );
    assert_eq!(missing.extensions["attribute"]["field"], "id");

    let invalid_identity = diagnostic_for_reason(
        "@requires_capability(id: \"Net.Connect\", stage: \"stable\")\nfn privileged() = 1",
        "argument_type_mismatch",
    );
    assert_eq!(invalid_identity.extensions["attribute"]["field"], "id");
}

#[test]
fn handles_requires_qualified_effect_names() {
    let diagnostic = diagnostic_for_reason(
        "@handles(\"Console\")\nfn handled() = 1",
        "argument_type_mismatch",
    );
    assert_eq!(
        diagnostic.extensions["attribute"]["expected"],
        "qualified_name"
    );

    let valid = ParserDriver::parse("@handles(Console)\nfn handled() = 1");
    assert!(valid.diagnostics.iter().all(|diagnostic| {
        diagnostic.code.as_deref() != Some("language.attribute.invalid_arguments")
    }));
}

#[test]
fn dsl_export_nested_stage_bounds_are_structurally_checked() {
    for source in [
        "@dsl_export(stage_bounds: { unknown: Stage.Beta })\npub fn export_dsl() = 1",
        "@dsl_export(stage_bounds: { minimum: 42 })\npub fn export_dsl() = 1",
    ] {
        let diagnostic = diagnostic_for_reason(source, "argument_type_mismatch");
        assert_eq!(diagnostic.extensions["attribute"]["field"], "stage_bounds");
    }
}

#[test]
fn rust_style_attributes_and_unknown_calling_conventions_are_rejected() {
    let rust_style = ParserDriver::parse("#[pure]\nfn value() = 1");
    assert!(
        !rust_style.diagnostics.is_empty(),
        "Rust風属性をReml属性として受理してはならない"
    );

    let invalid_callconv = diagnostic_for_reason(
        "extern \"C\" { @callconv(\"stdcall\") fn f(x: int) -> int; }",
        "argument_type_mismatch",
    );
    assert_eq!(
        invalid_callconv.extensions["attribute"]["expected"],
        "string_enum(c|system|aapcs64|win64)"
    );
}

#[test]
fn ownership_v1_is_structural_and_legacy_shape_is_rejected() {
    let valid = ParserDriver::parse(
        r#"extern "C" {
          @ownership(parameter: "value", mode: "borrowed", lifetime: "call")
          @ownership(result: true, mode: "owned", allocator: "lib", destructor: "lib_free")
          fn transform(value: Ptr<int>) -> Ptr<int>;
        }"#,
    );
    assert!(
        valid
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code.as_deref()
                != Some("language.attribute.invalid_arguments")),
        "diagnostics={:?}",
        valid.diagnostics
    );

    for source in [
        r#"extern "C" { @ownership("borrowed") fn f(value: Ptr<int>) -> int; }"#,
        r#"extern "C" { @ownership(parameter: "value", result: true, mode: "borrowed") fn f(value: Ptr<int>) -> Ptr<int>; }"#,
        r#"extern "C" { @ownership(result: true, mode: "owned") fn f() -> Ptr<int>; }"#,
        r#"extern "C" { @ownership(parameter: "missing", mode: "borrowed") fn f(value: Ptr<int>) -> int; }"#,
        r#"extern "C" { @ownership(parameter: "value", mode: "borrowed") fn f(value: int) -> int; }"#,
    ] {
        assert!(
            has_code(source, "language.attribute.invalid_arguments"),
            "invalid ownership contract passed: {source}"
        );
    }
}

#[test]
fn normative_catalog_covers_every_registry_entry() {
    assert_eq!(
        ATTRIBUTE_SPECS.len(),
        29,
        "公開カタログには29属性を掲載する"
    );
    let unique = ATTRIBUTE_SPECS
        .iter()
        .map(|spec| spec.name)
        .collect::<HashSet<_>>();
    assert_eq!(unique.len(), ATTRIBUTE_SPECS.len());
    assert!(ATTRIBUTE_SPECS
        .iter()
        .all(|spec| !spec.owner.is_empty() && !spec.carrier.is_empty()));

    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/compile-time/attributes.md");
    let catalog = fs::read_to_string(path).expect("normative attribute catalog");
    for spec in ATTRIBUTE_SPECS {
        let row_prefix = format!("| `{}`", spec.name);
        assert!(
            catalog.lines().any(|line| line.starts_with(&row_prefix)),
            "catalog row missing for @{}",
            spec.name
        );
    }
}

#[test]
fn registered_targets_do_not_overclaim_unconsumed_trait_items() {
    for name in [
        "intrinsic",
        "unstable",
        "no_panic",
        "no_alloc",
        "async_free",
        "no_blocking",
        "no_timer",
        "inline",
    ] {
        assert!(!lookup_attribute(name)
            .expect("registered attribute")
            .targets
            .contains(&AttributeTarget::TraitItem));
    }
    assert_eq!(
        lookup_attribute("must_await").expect("must_await").targets,
        &[AttributeTarget::Function]
    );
}

#[test]
fn link_requires_one_kind_and_a_safe_name() {
    let source = |attribute: &str| {
        format!("{attribute}\nextern \"C\" {{ fn labs(value: i64) -> i64; }}")
    };
    for valid in [
        "@link(framework: \"Foundation\")\n@link(library: \"objc\")",
        "@[link(library: \"stdc++\"), link(library: \"pcre2-8\")]",
    ] {
        let result = ParserDriver::parse(&source(valid));
        assert!(result.diagnostics.is_empty(), "{valid}: {:?}", result.diagnostics);
    }
    for (attribute, reason, highlighted) in [
        ("@link()", "link_kind_required", "@link()"),
        (
            "@link(framework: \"A\", library: \"b\")",
            "link_kind_required",
            "@link(framework: \"A\", library: \"b\")",
        ),
        ("@link(\"z\")", "named_argument_required", "\"z\""),
        ("@link(library: \"-lz\")", "invalid_link_name", "\"-lz\""),
        ("@link(library: \"a b\")", "invalid_link_name", "\"a b\""),
        ("@link(framework: \"a,b\")", "invalid_link_name", "\"a,b\""),
    ] {
        let source = source(attribute);
        let diagnostic = diagnostic_for_reason(&source, reason);
        assert_eq!(
            diagnostic.code.as_deref(),
            Some("language.attribute.invalid_arguments")
        );
        let span = diagnostic.primary_span().expect("位置");
        assert_eq!(
            &source[span.start as usize..span.end as usize],
            highlighted,
            "{attribute}"
        );
    }
    assert!(has_code(
        "extern \"C\" { @link(library: \"z\") fn labs(value: i64) -> i64; }",
        "language.attribute.invalid_target"
    ));
}
