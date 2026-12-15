use std::collections::BTreeMap;

use super::{ParserId, Span};

/// Kind of parser metadata.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParserMetaKind {
    /// Parser defined with `rule`.
    Rule,
    /// Parser defined with `keyword`.
    Keyword,
    /// Parser defined with `symbol`.
    Symbol,
    /// Parser defined with `token`.
    Token,
}

/// Metadata about a parser.
///
/// Register and look up metadata through [`ParseMetaRegistry`] for diagnostics and observation.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::{ParseMetaRegistry, ParserMetaKind, ParserId};
///
/// let mut registry = ParseMetaRegistry::default();
/// let id = ParserId::fresh();
/// registry.register(id, ParserMetaKind::Rule, "expr", None);
/// let meta = registry.get(id).expect("meta");
/// assert_eq!(meta.name, "expr");
/// ```
#[derive(Clone, Debug)]
pub struct ParserMeta {
    /// Parser identifier.
    pub id: ParserId,
    /// Metadata kind.
    pub kind: ParserMetaKind,
    /// Parser name.
    pub name: String,
    /// Additional documentation text.
    pub doc: Option<String>,
    /// IDs of dependent child parsers.
    pub children: Vec<ParserId>,
    /// Token kind name, when applicable.
    pub token_kind: Option<String>,
}

/// Information about an observed token.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::{InputPosition, ObservedToken, Span};
///
/// let start = InputPosition {
///     byte: 0,
///     line: 1,
///     column: 1,
/// };
/// let end = InputPosition {
///     byte: 4,
///     line: 1,
///     column: 5,
/// };
/// let span = Span::new(start, end);
/// let token = ObservedToken {
///     kind: "Keyword".to_string(),
///     span,
/// };
/// assert_eq!(token.span.end.byte, 4);
/// ```
#[derive(Clone, Debug)]
pub struct ObservedToken {
    /// Token kind name.
    pub kind: String,
    /// Span of the token.
    pub span: Span,
}

/// Registry of parser metadata.
///
/// Registry of metadata recorded at parser definition time, with lookup APIs.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::{ParseMetaRegistry, ParserMetaKind, ParserId};
///
/// let mut registry = ParseMetaRegistry::default();
/// let id = ParserId::fresh();
/// registry.register(id, ParserMetaKind::Rule, "expr", None);
/// assert!(registry.get(id).is_some());
/// ```
#[derive(Clone, Debug, Default)]
pub struct ParseMetaRegistry {
    /// Parser IDs mapped to metadata.
    entries: BTreeMap<ParserId, ParserMeta>,
}

impl ParseMetaRegistry {
    /// Registers parser metadata.
    ///
    /// For an existing registration, updates the token kind only if it is unset.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::parse::{ParseMetaRegistry, ParserMetaKind, ParserId};
    ///
    /// let mut registry = ParseMetaRegistry::default();
    /// let id = ParserId::fresh();
    /// registry.register(id, ParserMetaKind::Rule, "expr", None);
    /// ```
    pub fn register(
        &mut self,
        id: ParserId,
        kind: ParserMetaKind,
        name: impl Into<String>,
        token_kind: Option<String>,
    ) {
        let name = name.into();
        let token_kind_value = token_kind.clone();
        let entry = self.entries.entry(id).or_insert_with(|| ParserMeta {
            id,
            kind,
            name,
            doc: None,
            children: Vec::new(),
            token_kind: token_kind_value,
        });
        if entry.token_kind.is_none() {
            entry.token_kind = token_kind;
        }
    }

    /// Updates the documentation text.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::parse::{ParseMetaRegistry, ParserMetaKind, ParserId};
    ///
    /// let mut registry = ParseMetaRegistry::default();
    /// let id = ParserId::fresh();
    /// registry.register(id, ParserMetaKind::Rule, "expr", None);
    /// registry.update_doc(id, "Expression rule".to_string());
    /// assert_eq!(registry.get(id).and_then(|meta| meta.doc.as_deref()), Some("Expression rule"));
    /// ```
    pub fn update_doc(&mut self, id: ParserId, doc: String) {
        if let Some(entry) = self.entries.get_mut(&id) {
            entry.doc = Some(doc);
        }
    }

    /// Adds a child parser.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::parse::{ParseMetaRegistry, ParserMetaKind, ParserId};
    ///
    /// let mut registry = ParseMetaRegistry::default();
    /// let parent = ParserId::fresh();
    /// let child = ParserId::fresh();
    /// registry.register(parent, ParserMetaKind::Rule, "expr", None);
    /// registry.register(child, ParserMetaKind::Rule, "term", None);
    /// registry.add_child(parent, child);
    /// assert!(registry
    ///     .get(parent)
    ///     .expect("meta")
    ///     .children
    ///     .contains(&child));
    /// ```
    pub fn add_child(&mut self, parent: ParserId, child: ParserId) {
        if let Some(entry) = self.entries.get_mut(&parent) {
            if !entry.children.contains(&child) {
                entry.children.push(child);
            }
        }
    }

    /// Looks up metadata for the given parser ID.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::parse::{ParseMetaRegistry, ParserMetaKind, ParserId};
    ///
    /// let mut registry = ParseMetaRegistry::default();
    /// let id = ParserId::fresh();
    /// registry.register(id, ParserMetaKind::Rule, "expr", None);
    /// let meta = registry.get(id).expect("meta");
    /// assert_eq!(meta.id, id);
    /// ```
    pub fn get(&self, id: ParserId) -> Option<&ParserMeta> {
        self.entries.get(&id)
    }

    /// Iterates over all metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::parse::{ParseMetaRegistry, ParserMetaKind, ParserId};
    ///
    /// let mut registry = ParseMetaRegistry::default();
    /// registry.register(ParserId::fresh(), ParserMetaKind::Rule, "expr", None);
    /// registry.register(ParserId::fresh(), ParserMetaKind::Rule, "term", None);
    /// assert_eq!(registry.values().count(), 2);
    /// ```
    ///
    /// # Notes
    ///
    /// - The iterator borrows `self`.
    /// - Iteration follows ascending `ParserId` order.
    pub fn values(&self) -> impl Iterator<Item = &ParserMeta> {
        self.entries.values()
    }
}

/// Normalizes documentation text.
///
/// Removes trailing whitespace from lines and normalizes line endings to `\n`.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::normalize_doc;
///
/// let raw = "line1  \nline2\t";
/// assert_eq!(normalize_doc(raw), "line1\nline2");
/// ```
pub fn normalize_doc(text: &str) -> String {
    text.lines()
        .map(|line| line.trim_end())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_stable_in_parser_id_order() {
        let mut registry = ParseMetaRegistry::default();
        registry.register(ParserId::from_raw(20), ParserMetaKind::Rule, "later", None);
        registry.register(
            ParserId::from_raw(10),
            ParserMetaKind::Rule,
            "earlier",
            None,
        );

        let ids = registry
            .values()
            .map(|meta| meta.id.as_u32())
            .collect::<Vec<_>>();
        assert_eq!(ids, vec![10, 20]);
    }
}
