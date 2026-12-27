//! Names shared by trait dispatch lowering and the step that links dictionaries.
//!
//! A generic function knows only the implementations visible to its own module. The two forms here
//! let a caller supply others: a dispatch template in the callee, and a placeholder dictionary value
//! in the caller. The publisher of linked MIR replaces both.

const TEMPLATE_PREFIX: &str = "__reml_dispatch";
pub(crate) const PLACEHOLDER: &str = "__reml_dictionary";

/// Callee that stands for a dictionary built from the dictionaries its caller received.
///
/// The first argument is a placeholder whose witness has holes. The others fill those holes.
pub const COMPOSITION: &str = "__reml_dictionary_compose";

/// Marks a nested witness that the numbered argument of a composition supplies.
pub const HOLE: &str = "__reml_dictionary_hole";

/// Marks a nested witness whose tag was fixed when the implementation was compiled.
pub const KNOWN_TAG: &str = "__reml_dictionary_tag";

/// The trait method that a template arm stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DispatchTemplate {
    /// Defining package, module path, and declaration name.
    pub identity: [String; 3],
    pub method: String,
    /// Whether the arm computes an operator, whose operands and result all have concrete types.
    pub operator: bool,
}

impl DispatchTemplate {
    pub(crate) fn symbol(&self) -> String {
        let fields = serde_json::json!([self.identity, self.method, self.operator]);
        format!("{TEMPLATE_PREFIX}{fields}")
    }

    pub fn parse(symbol: &str) -> Option<Self> {
        let (identity, method, operator) =
            serde_json::from_str(symbol.strip_prefix(TEMPLATE_PREFIX)?).ok()?;
        Some(Self {
            identity,
            method,
            operator,
        })
    }

    /// Replaces the package name used while checking with the published package identity.
    pub(crate) fn publish(symbol: &str, package: &str) -> Option<String> {
        let mut template = Self::parse(symbol)?;
        if !matches!(template.identity[0].as_str(), "<current>" | "workspace") {
            return None;
        }
        template.identity[0] = package.to_owned();
        Some(template.symbol())
    }
}

/// Returns the dictionary reference carried by a placeholder expression of serialized MIR.
pub fn placeholder_reference(expression: &serde_json::Value) -> Option<u64> {
    let kind = &expression["kind"];
    (kind["kind"] == "literal" && kind["value"]["raw"] == PLACEHOLDER)
        .then(|| expression["dict_ref_ids"][0].as_u64())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_symbols_round_trip_and_publish_only_local_packages() {
        let template = DispatchTemplate {
            identity: ["<current>".into(), "a.b".into(), "Named".into()],
            method: "name".into(),
            operator: false,
        };
        assert_eq!(DispatchTemplate::parse(&template.symbol()), Some(template.clone()));
        let published = DispatchTemplate::publish(&template.symbol(), "p@1.0.0").unwrap();
        assert_eq!(DispatchTemplate::parse(&published).unwrap().identity[0], "p@1.0.0");
        assert_eq!(DispatchTemplate::publish(&published, "q@1.0.0"), None);
        assert_eq!(DispatchTemplate::parse("impl__Named__name"), None);
    }
}
