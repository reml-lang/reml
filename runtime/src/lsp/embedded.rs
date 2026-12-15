//! Routes LSP requests for embedded DSLs.
//!
//! Resolves the language server for a source range occupied by an embedded DSL.

use crate::parse::{InputPosition, Span};
use reml_contracts::embedding_map::{
    byte_to_utf16_position, ByteSpan, EmbeddingMapError, EmbeddingMapV1,
};
use std::fmt;

use super::LspServer;

/// LSP route for an embedded DSL.
///
/// Groups the DSL range and identifier with its language server.
///
/// # Examples
///
/// ```
/// use reml_runtime::lsp::{EmbeddedLspRoute, LspServer};
/// use reml_runtime::parse::{InputPosition, Span};
///
/// let start = InputPosition { byte: 0, line: 1, column: 1 };
/// let end = InputPosition { byte: 10, line: 1, column: 11 };
/// let span = Span::new(start, end);
/// let route = EmbeddedLspRoute {
///     span,
///     dsl_id: "sql".to_string(),
///     root_id: "sql".to_string(),
///     graph_path: vec!["sql".to_string()],
///     generation: 0,
///     segment_id: None,
///     host_bytes: None,
///     server: LspServer::new(),
/// };
/// let _ = route;
/// ```
#[derive(Debug, Clone)]
pub struct EmbeddedLspRoute {
    /// Span occupied by the DSL.
    pub span: Span,
    /// DSL identifier.
    pub dsl_id: String,
    /// Root DSL identifier.
    pub root_id: String,
    /// Path from the root DSL to this DSL.
    pub graph_path: Vec<String>,
    /// Parent document generation. Legacy routes use zero.
    pub generation: u64,
    /// Segment identity in the shared embedding map.
    pub segment_id: Option<String>,
    /// UTF-8 byte range in the host document.
    pub host_bytes: Option<ByteSpan>,
    /// Associated language server.
    pub server: LspServer,
}

/// Registry of embedded LSP routes.
///
/// Stores routes used to resolve a language server from a DSL source position.
///
/// # Examples
///
/// ```
/// use reml_runtime::lsp::{EmbeddedLspRegistry, LspServer};
/// use reml_runtime::parse::{InputPosition, Span};
///
/// let mut registry = EmbeddedLspRegistry::new();
/// let start = InputPosition { byte: 0, line: 1, column: 1 };
/// let end = InputPosition { byte: 10, line: 1, column: 11 };
/// let span = Span::new(start, end);
/// registry.register_route(span, "sql", LspServer::new());
/// ```
#[derive(Debug, Default, Clone)]
pub struct EmbeddedLspRegistry {
    /// Registered routes.
    routes: Vec<EmbeddedLspRoute>,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct EmbeddedLspRouteError {
    pub code: &'static str,
    pub message: String,
}

impl EmbeddedLspRouteError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for EmbeddedLspRouteError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for EmbeddedLspRouteError {}

impl From<EmbeddingMapError> for EmbeddedLspRouteError {
    fn from(error: EmbeddingMapError) -> Self {
        Self::new(error.code, error.message)
    }
}

impl EmbeddedLspRegistry {
    /// Creates an empty registry.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::lsp::EmbeddedLspRegistry;
    ///
    /// let registry = EmbeddedLspRegistry::new();
    /// let _ = registry;
    /// ```
    pub fn new() -> Self {
        Self { routes: Vec::new() }
    }

    /// Registers a route.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::lsp::{EmbeddedLspRegistry, LspServer};
    /// use reml_runtime::parse::{InputPosition, Span};
    ///
    /// let mut registry = EmbeddedLspRegistry::new();
    /// let start = InputPosition { byte: 0, line: 1, column: 1 };
    /// let end = InputPosition { byte: 10, line: 1, column: 11 };
    /// let span = Span::new(start, end);
    /// registry.register_route(span, "sql", LspServer::new());
    /// ```
    pub fn register_route(&mut self, span: Span, dsl_id: impl Into<String>, server: LspServer) {
        let dsl_id = dsl_id.into();
        self.routes.push(EmbeddedLspRoute {
            span,
            root_id: dsl_id.clone(),
            graph_path: vec![dsl_id.clone()],
            dsl_id,
            generation: 0,
            segment_id: None,
            host_bytes: None,
            server,
        });
    }

    /// Registers a route with embedding graph information.
    pub fn register_graph_route(
        &mut self,
        span: Span,
        dsl_id: impl Into<String>,
        root_id: impl Into<String>,
        graph_path: Vec<String>,
        server: LspServer,
    ) {
        self.routes.push(EmbeddedLspRoute {
            span,
            dsl_id: dsl_id.into(),
            root_id: root_id.into(),
            graph_path,
            generation: 0,
            segment_id: None,
            host_bytes: None,
            server,
        });
    }

    /// Registers an LSP route from a versioned shared map.
    pub fn register_embedding_map_route(
        &mut self,
        map: &EmbeddingMapV1,
        segment_id: &str,
        host_text: &str,
        server: LspServer,
    ) -> Result<(), EmbeddedLspRouteError> {
        map.validate(host_text)?;
        let segment = map
            .segments
            .iter()
            .find(|segment| segment.id == segment_id)
            .ok_or_else(|| {
                EmbeddedLspRouteError::new(
                    "embedding.map.segment_unresolved",
                    format!("unknown segment: {segment_id}"),
                )
            })?;
        let start = byte_to_input_position(host_text, segment.host.start)?;
        let end = byte_to_input_position(host_text, segment.host.end)?;
        let mut graph_path = Vec::new();
        let mut cursor = Some(segment);
        while let Some(current) = cursor {
            graph_path.push(current.dsl_id.clone());
            cursor = current.parent_id.as_ref().and_then(|parent| {
                map.segments
                    .iter()
                    .find(|candidate| candidate.id == *parent)
            });
        }
        graph_path.reverse();
        let root_id = graph_path
            .first()
            .cloned()
            .unwrap_or_else(|| segment.dsl_id.clone());
        self.routes.push(EmbeddedLspRoute {
            span: Span::new(start, end),
            dsl_id: segment.dsl_id.clone(),
            root_id,
            graph_path,
            generation: map.generation,
            segment_id: Some(segment.id.clone()),
            host_bytes: Some(segment.host),
            server,
        });
        Ok(())
    }

    /// Resolves the route for the position.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::lsp::{EmbeddedLspRegistry, LspServer};
    /// use reml_runtime::parse::{InputPosition, Span};
    ///
    /// let mut registry = EmbeddedLspRegistry::new();
    /// let start = InputPosition { byte: 0, line: 1, column: 1 };
    /// let end = InputPosition { byte: 10, line: 1, column: 11 };
    /// let span = Span::new(start, end);
    /// registry.register_route(span, "sql", LspServer::new());
    ///
    /// let position = InputPosition { byte: 5, line: 1, column: 6 };
    /// let route = registry.resolve_route(position);
    /// assert!(route.is_some());
    /// ```
    pub fn resolve_route(&self, position: InputPosition) -> Option<&EmbeddedLspRoute> {
        self.resolve_route_checked(position, None).ok()
    }

    /// Picks the deepest route and rejects generation mismatches or ambiguity.
    pub fn resolve_route_checked(
        &self,
        position: InputPosition,
        generation: Option<u64>,
    ) -> Result<&EmbeddedLspRoute, EmbeddedLspRouteError> {
        let containing = self
            .routes
            .iter()
            .filter(|route| {
                route
                    .host_bytes
                    .is_some_and(|span| span.start <= position.byte && position.byte < span.end)
                    || (route.host_bytes.is_none() && span_contains(&route.span, position))
            })
            .collect::<Vec<_>>();
        if containing.is_empty() {
            return Err(EmbeddedLspRouteError::new(
                "embedding.map.route_missing",
                "no embedded LSP route contains the position",
            ));
        }
        let current = match generation {
            Some(generation) => {
                let current = containing
                    .into_iter()
                    .filter(|route| route.generation == generation)
                    .collect::<Vec<_>>();
                if current.is_empty() {
                    return Err(EmbeddedLspRouteError::new(
                        "embedding.map.stale_generation",
                        format!("no route matches generation {generation}"),
                    ));
                }
                current
            }
            None => containing,
        };
        let depth = current
            .iter()
            .map(|route| route.graph_path.len())
            .max()
            .expect("non-empty embedded route candidates");
        let deepest = current
            .into_iter()
            .filter(|route| route.graph_path.len() == depth)
            .collect::<Vec<_>>();
        if deepest.len() != 1 {
            return Err(EmbeddedLspRouteError::new(
                "embedding.map.ambiguous",
                "multiple deepest embedded LSP routes contain the position",
            ));
        }
        Ok(deepest[0])
    }
}

fn byte_to_input_position(text: &str, byte: usize) -> Result<InputPosition, EmbeddedLspRouteError> {
    let position = byte_to_utf16_position(text, byte)?;
    Ok(InputPosition {
        byte,
        line: position.line as usize + 1,
        column: position.character as usize + 1,
    })
}

/// Checks whether the position is inside the span.
fn span_contains(span: &Span, position: InputPosition) -> bool {
    let start = span.start;
    let end = span.end;
    if position.line < start.line || position.line > end.line {
        return false;
    }
    if position.line == start.line && position.column < start.column {
        return false;
    }
    if position.line == end.line && position.column > end.column {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use reml_contracts::embedding_map::{
        EmbeddingSegmentV1, EmbeddingTransformSegmentV1, EMBEDDING_MAP_SCHEMA_VERSION,
    };

    fn map() -> EmbeddingMapV1 {
        EmbeddingMapV1 {
            schema_version: EMBEDDING_MAP_SCHEMA_VERSION.into(),
            document_uri: "file:///nested.md".into(),
            generation: 5,
            segments: vec![
                EmbeddingSegmentV1 {
                    id: "outer".into(),
                    dsl_id: "reml".into(),
                    parent_id: None,
                    depth: 0,
                    host: ByteSpan { start: 1, end: 9 },
                    local_length: 8,
                    transform: vec![EmbeddingTransformSegmentV1 {
                        host: ByteSpan { start: 1, end: 9 },
                        local: ByteSpan { start: 0, end: 8 },
                    }],
                },
                EmbeddingSegmentV1 {
                    id: "inner".into(),
                    dsl_id: "sql".into(),
                    parent_id: Some("outer".into()),
                    depth: 1,
                    host: ByteSpan { start: 3, end: 6 },
                    local_length: 3,
                    transform: vec![EmbeddingTransformSegmentV1 {
                        host: ByteSpan { start: 3, end: 6 },
                        local: ByteSpan { start: 0, end: 3 },
                    }],
                },
            ],
        }
    }

    #[test]
    fn shared_map_route_selects_deepest_nested_route_and_preserves_generation() {
        let text = "0123456789";
        let map = map();
        let mut registry = EmbeddedLspRegistry::new();
        registry
            .register_embedding_map_route(&map, "outer", text, LspServer::new())
            .unwrap();
        registry
            .register_embedding_map_route(&map, "inner", text, LspServer::new())
            .unwrap();
        let position = InputPosition {
            byte: 4,
            line: 1,
            column: 5,
        };
        let route = registry.resolve_route_checked(position, Some(5)).unwrap();
        assert_eq!(route.segment_id.as_deref(), Some("inner"));
        assert_eq!(route.graph_path, ["reml", "sql"]);
        assert_eq!(
            registry
                .resolve_route_checked(position, Some(4))
                .unwrap_err()
                .code,
            "embedding.map.stale_generation"
        );
    }

    #[test]
    fn shared_map_route_rejects_ambiguous_routes_at_the_same_depth() {
        let text = "0123456789";
        let mut map = map();
        let mut duplicate = map.segments[1].clone();
        duplicate.id = "inner-copy".into();
        map.segments.push(duplicate);
        let mut registry = EmbeddedLspRegistry::new();
        registry
            .register_embedding_map_route(&map, "inner", text, LspServer::new())
            .unwrap();
        registry
            .register_embedding_map_route(&map, "inner-copy", text, LspServer::new())
            .unwrap();
        assert_eq!(
            registry
                .resolve_route_checked(
                    InputPosition {
                        byte: 4,
                        line: 1,
                        column: 5,
                    },
                    Some(5),
                )
                .unwrap_err()
                .code,
            "embedding.map.ambiguous"
        );
    }
}
