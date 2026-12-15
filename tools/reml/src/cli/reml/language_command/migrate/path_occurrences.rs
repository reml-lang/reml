//! Reports compatibility provenance and source byte spans for paths.
use reml_syntax::parser::path_syntax::PathSyntaxNode;
use serde_json::Value;

pub(super) fn append(path_syntax: &[PathSyntaxNode], source: &str, occurrences: &mut Vec<Value>) {
    for node in path_syntax {
        use reml_syntax::parser::path_syntax::{PathSyntaxNode, PathSyntaxProvenance};
        let (provenance, span, role) = match node {
            PathSyntaxNode::ModulePath(path) => {
                (&path.provenance, path.compatibility_span(), "module_path")
            }
            PathSyntaxNode::StaticSelect(selection) => (
                &selection.provenance,
                selection.separator_span,
                "static_selection",
            ),
            PathSyntaxNode::ValueMember(selection) => {
                (&selection.provenance, selection.span, "value_member")
            }
            PathSyntaxNode::TypeOwner(selection) => (
                &selection.provenance,
                selection.separator_span,
                "type_owner",
            ),
            PathSyntaxNode::WitnessOwner(selection) => {
                (&selection.provenance, selection.span, "witness_owner")
            }
            PathSyntaxNode::EffectOperation(_) => continue,
        };
        let PathSyntaxProvenance::Compatibility {
            compatibility_entry_id,
            canonical_entry_id,
        } = provenance
        else {
            continue;
        };
        occurrences.push(serde_json::json!({
            "compatibilityEntryId": compatibility_entry_id,
            "canonicalEntryId": canonical_entry_id,
            "role": role,
            "spelling": source.get(span.start as usize..span.end as usize).unwrap_or_default(),
            "span": {"start": span.start, "end": span.end},
            "canonicalReplacement": null,
            "fixitSafe": false,
        }));
    }
}
