use reml_frontend::canonical_profile::{CanonicalProfileAdapter, CanonicalProfileConsumer};
use reml_frontend::parser::ast::UseTree;
use reml_frontend::parser::path_syntax::{
    ModulePathAnchorSyntax, PathSyntaxNode, PathSyntaxProvenance,
};
use reml_frontend::parser::ParserDriver;

#[test]
fn compact_double_colon_root_retains_an_ast_and_reports_the_migration() {
    let result = ParserDriver::parse("use ::std.text as Text\nfn main() = 0");
    assert!(
        result.diagnostics.iter().any(|d| {
            d.code.as_deref() == Some("language.path.legacy_anchor")
                && d.message
                    .contains("`base`、`std`、`vendor`、`package`、`package(Alias)`")
                && d.fixits.is_empty()
        }),
        "compact `::` root must point to explicit origins: {:?}",
        result.diagnostics
    );
    assert!(
        result.value.is_some(),
        "compact `::` root must produce an AST"
    );
}

#[test]
fn double_colon_root_cannot_be_split_by_trivia() {
    for source in [
        "use : :std.text as Text\nfn main() = 0",
        "use :\n:std.text as Text\nfn main() = 0",
        "use :/* gap */:std.text as Text\nfn main() = 0",
    ] {
        let result = ParserDriver::parse(source);
        assert!(
            !result.diagnostics.is_empty(),
            "split `::` must be rejected by the grammar: {source:?}"
        );
    }
}

#[test]
fn canonical_module_anchors_parse_and_keep_distinct_domains() {
    let source = "use package.app.config\nuse std.net\nuse package(Left).api\nfn main() = 0";
    let result = ParserDriver::parse(source);
    assert!(
        result.diagnostics.is_empty(),
        "canonical anchors must parse: {:?}",
        result
            .diagnostics
            .iter()
            .map(|diagnostic| (&diagnostic.code, &diagnostic.message))
            .collect::<Vec<_>>()
    );

    let paths = result
        .path_syntax
        .iter()
        .filter_map(|node| match node {
            PathSyntaxNode::ModulePath(path) => Some(path),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(paths.len(), 3);
    assert_eq!(paths[0].anchor, ModulePathAnchorSyntax::Root);
    assert_eq!(paths[1].anchor, ModulePathAnchorSyntax::Builtin);
    assert!(matches!(
        &paths[2].anchor,
        ModulePathAnchorSyntax::Package { alias, .. } if alias == "Left"
    ));
    assert!(paths
        .iter()
        .all(|path| matches!(path.provenance, PathSyntaxProvenance::Canonical { .. })));
    assert_eq!(paths[0].separator_spans.len(), 2);
    assert_eq!(paths[1].separator_spans.len(), 1);
    assert_eq!(paths[2].separator_spans.len(), 1);
}

#[test]
fn every_library_layer_is_an_import_origin() {
    for layer in ["base", "std", "vendor"] {
        let source = format!("use {layer}.item as Item\nfn main() = 0");
        let result = ParserDriver::parse(&source);
        assert!(result.diagnostics.is_empty(), "{layer}: {result:?}");
        assert!(
            result.path_syntax.iter().any(|node| matches!(
                node,
                PathSyntaxNode::ModulePath(path) if path.anchor == ModulePathAnchorSyntax::Builtin
            )),
            "{layer}"
        );
    }
}

#[test]
fn module_declaration_path_is_canonical_without_a_lookup_anchor() {
    let result = ParserDriver::parse("module app.services.http\nfn main() = 0");
    let path = result
        .path_syntax
        .iter()
        .find_map(|node| match node {
            PathSyntaxNode::ModulePath(path) => Some(path),
            _ => None,
        })
        .expect("module declaration path");
    assert_eq!(path.anchor, ModulePathAnchorSyntax::Implicit);
    assert!(matches!(
        &path.provenance,
        PathSyntaxProvenance::Canonical { canonical_entry_id }
            if canonical_entry_id == "path.module.descend"
    ));
}

#[test]
fn named_modules_keep_segments_that_are_import_origins_elsewhere() {
    for path in ["root.app", "builtin.app", "std.app", "package.app"] {
        let source = format!("module {path}\nuse super.item as Helper\nfn main() = 0");
        let result = ParserDriver::parse(&source);
        assert!(
            result.diagnostics.is_empty(),
            "{path}: {:?}",
            result.diagnostics
        );
        assert_eq!(result.value.unwrap().header.unwrap().path.render(), path);
        let node = result
            .path_syntax
            .iter()
            .find_map(|node| match node {
                PathSyntaxNode::ModulePath(path) if path.anchor_span.is_none() => Some(path),
                _ => None,
            })
            .expect("module declaration in path index");
        assert_eq!(node.anchor, ModulePathAnchorSyntax::Implicit);
        assert_eq!(
            node.segments
                .iter()
                .map(|part| part.name.as_str())
                .collect::<Vec<_>>(),
            path.split('.').collect::<Vec<_>>()
        );
    }
}

#[test]
fn module_origin_diagnostics_distinguish_redundant_colons_from_import_origins() {
    let absolute = "module :: /* keep */ 日本.入口\nfn main() = 0";
    let result = ParserDriver::parse(absolute);
    let [diagnostic] = result.diagnostics.as_slice() else {
        panic!("unexpected diagnostics: {:?}", result.diagnostics);
    };
    assert_eq!(
        diagnostic.code.as_deref(),
        Some("language.path.legacy_module_anchor")
    );
    let [reml_frontend::diagnostic::DiagnosticFixIt::Replace { span, text }] =
        diagnostic.fixits.as_slice()
    else {
        panic!("expected a single deletion: {:?}", diagnostic.fixits);
    };
    assert_eq!(&absolute[span.start as usize..span.end as usize], "::");
    assert!(text.is_empty());
    let mut corrected = absolute.to_owned();
    corrected.replace_range(span.start as usize..span.end as usize, text);
    let corrected = ParserDriver::parse(&corrected);
    assert!(
        corrected.diagnostics.is_empty(),
        "{:?}",
        corrected.diagnostics
    );
    assert_eq!(
        corrected.value.unwrap().header.unwrap().path.render(),
        "日本.入口"
    );

    for path in ["self", "self.app", "super.super.app", "package(Left).app"] {
        let source = format!("module {path}\nfn main() = 0");
        let result = ParserDriver::parse(&source);
        assert!(
            result.diagnostics.iter().any(|diagnostic| {
                diagnostic.code.as_deref() == Some("language.path.module_import_anchor")
                    && diagnostic.fixits.is_empty()
            }),
            "{path}: {:?}",
            result.diagnostics
        );
    }
}

#[test]
fn path_roles_keep_separator_spans_and_profile_provenance() {
    let source = "use ::std.text\nfn value_member(value) = value.member\nfn static_item() = Type::item\nfn layout() = type(MemoryLayout<int>).size\nfn witness() = via(Show for int)::show\nfn legacy(value: <int as Show>::Output) = value";
    let result = ParserDriver::parse(source);
    assert_eq!(result.diagnostics.len(), 2, "{:?}", result.diagnostics);
    assert_eq!(
        result.diagnostics[0].code.as_deref(),
        Some("language.path.legacy_anchor")
    );
    assert!(result.value.is_some());

    let legacy_root = result
        .path_syntax
        .iter()
        .find_map(|node| match node {
            PathSyntaxNode::ModulePath(path)
                if matches!(path.provenance, PathSyntaxProvenance::Compatibility { .. }) =>
            {
                Some(path)
            }
            _ => None,
        })
        .expect("legacy root path");
    assert_eq!(
        &source[legacy_root.anchor_span.unwrap().start as usize
            ..legacy_root.anchor_span.unwrap().end as usize],
        "::"
    );

    let mut saw_value = false;
    let mut saw_static = false;
    let mut saw_type = false;
    let mut saw_witness = false;
    let mut saw_legacy_witness = false;
    for node in &result.path_syntax {
        let selection = match node {
            PathSyntaxNode::ValueMember(selection) => {
                saw_value = true;
                selection
            }
            PathSyntaxNode::StaticSelect(selection) => {
                saw_static = true;
                selection
            }
            PathSyntaxNode::TypeOwner(selection) => {
                saw_type = true;
                selection
            }
            PathSyntaxNode::WitnessOwner(selection) => {
                if matches!(
                    selection.provenance,
                    PathSyntaxProvenance::Compatibility { .. }
                ) {
                    saw_legacy_witness = true;
                } else {
                    saw_witness = true;
                }
                selection
            }
            PathSyntaxNode::ModulePath(_) | PathSyntaxNode::EffectOperation(_) => continue,
        };
        let separator =
            &source[selection.separator_span.start as usize..selection.separator_span.end as usize];
        assert!(matches!(separator, "." | "::"));
    }
    assert!(saw_value && saw_static && saw_type && saw_witness && saw_legacy_witness);
}

#[test]
fn canonical_path_ids_and_supported_migration_alias_ids_exist() {
    let source = "use root.app\nuse builtin.std\nuse package(Left).api\nuse ::legacy.path\nuse implicit.path\nfn value(x) = x.member\nfn static_item() = Type::item\nfn layout() = type(MemoryLayout<int>)::size\nfn witness() = via(Show for int)::show\nfn legacy(value: <int as Show>::Output) = value";
    let result = ParserDriver::parse(source);
    let profile = CanonicalProfileAdapter::for_consumer(CanonicalProfileConsumer::Parser);

    for node in &result.path_syntax {
        let provenance = match node {
            PathSyntaxNode::ModulePath(path) => &path.provenance,
            PathSyntaxNode::StaticSelect(selection)
            | PathSyntaxNode::ValueMember(selection)
            | PathSyntaxNode::TypeOwner(selection)
            | PathSyntaxNode::EffectOperation(selection)
            | PathSyntaxNode::WitnessOwner(selection) => &selection.provenance,
        };
        match provenance {
            PathSyntaxProvenance::Canonical { canonical_entry_id } => assert!(
                profile.canonical_entry(canonical_entry_id).is_some(),
                "missing canonical entry {canonical_entry_id}"
            ),
            PathSyntaxProvenance::Compatibility {
                compatibility_entry_id,
                canonical_entry_id,
            } => {
                assert_eq!(
                    profile
                        .compatibility_alias_by_id(compatibility_entry_id)
                        .is_some(),
                    matches!(
                        compatibility_entry_id.as_str(),
                        "compat.path.root-anchor"
                            | "compat.path.builtin-anchor"
                            | "compat.path.leading-colons"
                            | "compat.path.implicit-domain"
                            | "compat.path.selection-separator"
                            | "compat.path.generic-type-owner-separator"
                    )
                );
                if let Some(canonical_entry_id) = canonical_entry_id {
                    assert!(
                        profile.canonical_entry(canonical_entry_id).is_some(),
                        "missing canonical redirect {canonical_entry_id}"
                    );
                }
            }
        }
    }
}

#[test]
fn old_type_owner_separator_has_a_precise_fix_and_keeps_witness_and_effect_separators() {
    let source = concat!(
        "fn layout() = type(MemoryLayout<int>) /* keep */ ::size\n",
        "fn invoke() = via(Show for int)::show\n",
        "fn perform_op() = perform State::get()\n",
    );
    let parsed = ParserDriver::parse(source);
    assert_eq!(parsed.diagnostics.len(), 1, "{:?}", parsed.diagnostics);
    let diagnostic = &parsed.diagnostics[0];
    assert_eq!(
        diagnostic.code.as_deref(),
        Some("language.path.legacy_type_owner_separator")
    );
    let [reml_frontend::diagnostic::DiagnosticFixIt::Replace { span, text }] =
        diagnostic.fixits.as_slice()
    else {
        panic!("expected a single separator edit: {:?}", diagnostic.fixits);
    };
    assert_eq!(&source[span.start as usize..span.end as usize], "::");
    assert_eq!(text, ".");
    let mut canonical = source.to_owned();
    canonical.replace_range(span.start as usize..span.end as usize, text);
    let reparsed = ParserDriver::parse(&canonical);
    assert!(
        reparsed.diagnostics.is_empty(),
        "{:?}",
        reparsed.diagnostics
    );
    assert!(canonical.contains("/* keep */"));
}

#[test]
fn old_ordinary_separator_is_rejected_in_expressions_types_patterns_and_interpolations() {
    let source = concat!(
        "fn read(value: Example::Token) = Example /* keep */ :: Number(value)\n",
        "fn pick(value) = match value with | Example::Number(n) -> n | _ -> 0\n",
        "fn invoke() = via(Show for int)::show(1)\n",
        "fn perform_op() = perform Example.Counter::next(Option::Some(1))\n",
        "fn template() = \"{ Option::Some(1) }\"\n",
    );
    let parsed = ParserDriver::parse(source);
    let diagnostics: Vec<_> = parsed
        .diagnostics
        .iter()
        .filter(|diagnostic| {
            diagnostic.code.as_deref() == Some("language.path.legacy_selection_separator")
        })
        .collect();
    assert_eq!(diagnostics.len(), 5, "{:?}", parsed.diagnostics);
    assert!(diagnostics
        .iter()
        .all(|diagnostic| diagnostic.fixits.is_empty() && diagnostic.message.contains("`.`")));
    let count_at_separator = diagnostics
        .iter()
        .filter_map(|diagnostic| diagnostic.primary_span())
        .filter(|span| &source[span.start as usize..span.end as usize] == "::")
        .count();
    assert_eq!(count_at_separator, 4);
    let operation = parsed.path_syntax.iter().find_map(|node| match node {
        PathSyntaxNode::EffectOperation(selection) => Some(selection),
        _ => None,
    });
    let owner = operation.expect("effect operation syntax").owner_span;
    assert_eq!(
        &source[owner.start as usize..owner.end as usize],
        "Example.Counter"
    );
}

#[test]
fn implicit_imports_are_rejected_independently_of_associated_type_projections() {
    let source = "use legacy.path\nfn legacy(value: <int as Show>::Output) = value";
    let parsed = ParserDriver::parse(source);
    let profile = CanonicalProfileAdapter::for_consumer(CanonicalProfileConsumer::Parser);
    let compatibility_ids = parsed
        .path_syntax
        .iter()
        .map(|node| match node {
            PathSyntaxNode::ModulePath(path) => &path.provenance,
            PathSyntaxNode::StaticSelect(selection)
            | PathSyntaxNode::ValueMember(selection)
            | PathSyntaxNode::TypeOwner(selection)
            | PathSyntaxNode::EffectOperation(selection)
            | PathSyntaxNode::WitnessOwner(selection) => &selection.provenance,
        })
        .filter_map(|provenance| match provenance {
            PathSyntaxProvenance::Compatibility {
                compatibility_entry_id,
                ..
            } => Some(compatibility_entry_id),
            PathSyntaxProvenance::Canonical { .. } => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(compatibility_ids.len(), 2);
    assert!(profile
        .compatibility_alias_by_id(compatibility_ids[0])
        .is_some());
    assert!(profile
        .compatibility_alias_by_id(compatibility_ids[1])
        .is_none());
    let [diagnostic] = parsed.diagnostics.as_slice() else {
        panic!("unexpected diagnostics: {:?}", parsed.diagnostics);
    };
    assert_eq!(
        diagnostic.code.as_deref(),
        Some("language.path.explicit_origin_required")
    );
    assert!(diagnostic.fixits.is_empty());
}

#[test]
fn provider_surface_imports_require_an_explicit_origin() {
    let source = "use official.time as Time\npub use official.testing.{doctest}\nfn main() = 0";
    let result = ParserDriver::parse(source);
    assert_eq!(result.diagnostics.len(), 2, "{:?}", result.diagnostics);
    for (diagnostic, path) in result
        .diagnostics
        .iter()
        .zip(["official.time", "official.testing"])
    {
        assert_eq!(
            diagnostic.code.as_deref(),
            Some("language.path.explicit_origin_required")
        );
        assert!(diagnostic.message.contains("依存ロック"));
        let span = diagnostic.primary_span().expect("導入先の範囲");
        assert_eq!(&source[span.start as usize..span.end as usize], path);
        assert!(diagnostic.fixits.is_empty());
    }
    let result = ParserDriver::parse(
        "use package(Time).official.time as Time\npub use package(Testing).official.testing.{doctest}\nfn main() = 0",
    );
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
}

#[test]
fn legacy_item_import_reports_both_origin_and_separator() {
    let source = "use builtin.std.net::request as send\nfn main() = 0";
    let result = ParserDriver::parse(source);
    assert_eq!(result.diagnostics.len(), 2, "{:?}", result.diagnostics);
    assert_eq!(
        result.diagnostics[0].code.as_deref(),
        Some("language.path.legacy_anchor")
    );
    assert_eq!(
        result.diagnostics[1].code.as_deref(),
        Some("language.path.legacy_import_separator")
    );
    let module = result.value.expect("item import AST");
    let UseTree::Item { path, item, alias } = &module.uses[0].tree else {
        panic!("canonical item import must use UseTree::Item");
    };
    assert_eq!(path.render(), "::std.net");
    assert_eq!(item.name, "request");
    assert_eq!(
        alias.as_ref().map(|alias| alias.name.as_str()),
        Some("send")
    );
    assert_eq!(module.uses[0].render(), "use ::std.net::request as send");
    assert!(result
        .path_syntax
        .iter()
        .all(|node| !matches!(node, PathSyntaxNode::StaticSelect(_))));
}

#[test]
fn grouped_static_item_import_has_distinct_ast_provenance() {
    let source = "use builtin.std.net::{request, request as send}\nfn main() = 0";
    let result = ParserDriver::parse(source);
    assert_eq!(result.diagnostics.len(), 2, "{:?}", result.diagnostics);
    assert_eq!(
        result.diagnostics[1].code.as_deref(),
        Some("language.path.legacy_import_separator")
    );
    let module = result.value.expect("grouped static import AST");
    let UseTree::StaticItems { path, items } = &module.uses[0].tree else {
        panic!("`::{{...}}` must not reuse the module-entry brace node");
    };
    assert_eq!(path.render(), "::std.net");
    assert_eq!(items.len(), 2);
    assert_eq!(
        items[0].name.as_ref().map(|name| name.name.as_str()),
        Some("request")
    );
    assert_eq!(
        items[1].alias.as_ref().map(|alias| alias.name.as_str()),
        Some("send")
    );
    assert_eq!(
        module.uses[0].render(),
        "use ::std.net::{request, request as send}"
    );
}

#[test]
fn module_entry_brace_keeps_legacy_ast_provenance() {
    let result = ParserDriver::parse("use builtin.std.net.{request}\nfn main() = 0");
    assert_eq!(result.diagnostics.len(), 1, "{:?}", result.diagnostics);
    assert_eq!(
        result.diagnostics[0].code.as_deref(),
        Some("language.path.legacy_anchor")
    );
    let module = result.value.expect("module-entry brace AST");
    assert!(matches!(module.uses[0].tree, UseTree::Brace { .. }));
}

#[test]
fn chained_static_selection_is_rejected_with_stable_code() {
    for source in [
        "fn main() = owner::nested::item",
        "use builtin.std::nested::item\nfn main() = 0",
    ] {
        let result = ParserDriver::parse(source);
        assert!(result.diagnostics.iter().any(|diagnostic| {
            diagnostic.code.as_deref() == Some("language.path.static_chain_requires_owner")
        }));
    }

    let legacy_root_item = ParserDriver::parse("use ::std.net::request\nfn main() = 0");
    assert_eq!(
        legacy_root_item.diagnostics.len(),
        2,
        "{:?}",
        legacy_root_item.diagnostics
    );
    assert!(legacy_root_item.diagnostics.iter().all(|d| {
        d.code
            .as_deref()
            .is_some_and(|code| code.starts_with("language.path.legacy_"))
    }));
}

#[test]
fn import_migration_fixits_preserve_scope_and_trivia() {
    let source = "use root.日本 as Local\nuse builtin.std.text as Text\nuse root.std.local as Older\nuse builtin /* keep */ .std.net\nuse root as plain_root\nuse builtin as plain_builtin";
    let result = ParserDriver::parse(source);
    let diagnostics = result
        .diagnostics
        .iter()
        .filter(|d| d.code.as_deref() == Some("language.path.legacy_anchor"))
        .collect::<Vec<_>>();
    assert_eq!(diagnostics.len(), 4, "{:?}", result.diagnostics);
    assert_eq!(diagnostics[0].fixits.len(), 1);
    assert_eq!(diagnostics[1].fixits.len(), 1);
    assert!(diagnostics[2].fixits.is_empty());
    assert!(diagnostics[3].fixits.is_empty());
}

#[test]
fn separator_roles_do_not_depend_on_identifier_casing() {
    let source = "fn lower_owner() = lower::item\nfn upper_value() = Upper.member";
    let result = ParserDriver::parse(source);
    assert_eq!(result.diagnostics.len(), 1, "{:?}", result.diagnostics);

    let static_owner = result.path_syntax.iter().find_map(|node| match node {
        PathSyntaxNode::StaticSelect(selection) => Some(selection.owner_span),
        _ => None,
    });
    let value_owner = result.path_syntax.iter().find_map(|node| match node {
        PathSyntaxNode::ValueMember(selection) => Some(selection.owner_span),
        _ => None,
    });
    let static_owner = static_owner.expect("lowercase static owner");
    let value_owner = value_owner.expect("uppercase runtime value owner");
    assert_eq!(
        &source[static_owner.start as usize..static_owner.end as usize],
        "lower"
    );
    assert_eq!(
        &source[value_owner.start as usize..value_owner.end as usize],
        "Upper"
    );
}

#[test]
fn path_index_records_new_as_a_member_name() {
    let source = "fn legacy() = Factory::new()\nfn canonical() = Factory.new()";
    let result = ParserDriver::parse(source);
    assert_eq!(result.diagnostics.len(), 1, "{:?}", result.diagnostics);
    let selections = result.path_syntax.iter().filter_map(|node| match node {
        PathSyntaxNode::StaticSelect(selection) | PathSyntaxNode::ValueMember(selection) => {
            let span = selection.separator_span;
            Some((
                &source[span.start as usize..span.end as usize],
                selection.item.name.as_str(),
            ))
        }
        _ => None,
    });
    assert_eq!(
        selections.collect::<Vec<_>>(),
        [("::", "new"), (".", "new")]
    );
}

#[test]
fn path_index_ignores_literals_and_comments_and_keeps_unicode_byte_spans() {
    let source = "fn unicode(値) = 値.項目\nfn literal() = \"fake::path.member\"\n// ignored::comment.member";
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let selections = result
        .path_syntax
        .iter()
        .filter_map(|node| match node {
            PathSyntaxNode::ValueMember(selection) => Some(selection),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(selections.len(), 1);
    let selection = selections[0];
    assert_eq!(
        &source[selection.owner_span.start as usize..selection.owner_span.end as usize],
        "値"
    );
    assert_eq!(
        &source[selection.item.span.start as usize..selection.item.span.end as usize],
        "項目"
    );
}

#[test]
fn incomplete_static_selection_remains_a_parse_error() {
    let result = ParserDriver::parse("fn main() = owner::");
    assert!(!result.diagnostics.is_empty());
    assert!(result.value.is_none());
}
