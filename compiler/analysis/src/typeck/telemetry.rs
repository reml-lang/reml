//! Telemetry types for type inference and constraint solving.
//!
//! Packages type-checking results for external analysis and visualization.

use crate::diagnostic::formatter;
use crate::effects::diagnostics::CapabilityMismatch;
use crate::span::Span;
use serde::Serialize;
use std::collections::HashMap;

use super::constraint::Constraint;
use super::driver::{
    TypecheckReport, TypecheckViolation, TypecheckViolationKind, TypedFunctionSummary,
};
use super::types::Type;

/// Schema version of the telemetry output.
const TELEMETRY_SCHEMA_VERSION: &str = "3.0.0-alpha";

/// Telemetry for visualizing the constraints and diagnostics produced by the type checker.
///
/// # Notes
///
/// - Stores the value returned by `formatter::current_timestamp` verbatim.
#[derive(Debug, Clone, Serialize)]
pub struct TraitResolutionTelemetry {
    /// The telemetry schema version.
    pub schema_version: &'static str,
    /// When the telemetry was generated, as a string.
    pub generated_at: String,
    /// An excerpt from the input source.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
    /// Typed function summaries.
    pub functions: Vec<TypedFunctionSummary>,
    /// Type-checking metrics.
    pub metrics: super::metrics::TypecheckMetrics,
    /// Summary of the constraint graph.
    pub graph: ConstraintGraphSummary,
    /// Trait resolution records.
    pub resolutions: Vec<TraitResolutionRecord>,
}

impl TraitResolutionTelemetry {
    /// Builds telemetry from a type inference report.
    ///
    /// # Examples
    ///
    /// TODO: Add a usage example in an integration test, where the large `TypecheckReport` fixture can be built.
    pub fn from_report(
        report: &TypecheckReport,
        input: Option<&str>,
        export_dot: Option<String>,
    ) -> Self {
        let generated_at = formatter::current_timestamp();
        let graph = ConstraintGraphSummary::from_constraints(&report.constraints, export_dot);
        let resolutions =
            TraitResolutionRecord::from_violations(&report.violations, graph.export_dot.clone());
        Self {
            schema_version: TELEMETRY_SCHEMA_VERSION,
            generated_at,
            input: input.map(|value| value.to_string()),
            functions: report.functions.clone(),
            metrics: report.metrics.clone(),
            graph,
            resolutions,
        }
    }
}

/// Summary of the constraint graph.
///
/// Collects the graph's type constraint nodes and edges.
#[derive(Debug, Clone, Serialize, Default)]
pub struct ConstraintGraphSummary {
    /// The nodes.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<ConstraintGraphNode>,
    /// The edges.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<ConstraintGraphEdge>,
    /// Path to the DOT output.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub export_dot: Option<String>,
    /// Number of nodes.
    pub node_count: usize,
    /// Number of edges.
    pub edge_count: usize,
}

impl ConstraintGraphSummary {
    /// Builds the graph summary from the constraints.
    fn from_constraints(constraints: &[Constraint], export_dot: Option<String>) -> Self {
        let mut builder = ConstraintGraphBuilder::default();
        for constraint in constraints {
            builder.register(constraint);
        }
        Self {
            node_count: builder.nodes.len(),
            edge_count: builder.edges.len(),
            nodes: builder.nodes,
            edges: builder.edges,
            export_dot,
        }
    }
}

/// A node in the constraint graph.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::telemetry::{ConstraintGraphNode, ConstraintGraphNodeKind};
///
/// let node = ConstraintGraphNode {
///     id: 0,
///     label: "Int".to_string(),
///     kind: ConstraintGraphNodeKind::Type,
/// };
/// assert_eq!(node.id, 0);
/// ```
#[derive(Debug, Clone, Serialize)]
pub struct ConstraintGraphNode {
    /// The node ID.
    pub id: usize,
    /// The display label.
    pub label: String,
    /// The node kind.
    pub kind: ConstraintGraphNodeKind,
}

/// Kind of constraint graph node.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConstraintGraphNodeKind {
    /// A type node.
    Type,
    /// A capability node.
    Capability,
    /// An implementation node.
    Implementation,
}

/// An edge in the constraint graph.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::telemetry::{ConstraintGraphEdge, ConstraintGraphEdgeKind};
///
/// let edge = ConstraintGraphEdge {
///     from: 0,
///     to: 1,
///     kind: ConstraintGraphEdgeKind::Equal,
/// };
/// assert_eq!(edge.kind, ConstraintGraphEdgeKind::Equal);
/// ```
#[derive(Debug, Clone, Serialize)]
pub struct ConstraintGraphEdge {
    /// The source node ID.
    pub from: usize,
    /// The destination node ID.
    pub to: usize,
    /// The edge kind.
    pub kind: ConstraintGraphEdgeKind,
}

/// Kind of constraint graph edge.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConstraintGraphEdgeKind {
    /// An equality relation between types.
    Equal,
    /// A requirement for a capability.
    Capability,
    /// A requirement for an implementation.
    Implementation,
}

#[derive(Default)]
/// Internal builder for turning constraints into graph nodes and edges.
struct ConstraintGraphBuilder {
    nodes: Vec<ConstraintGraphNode>,
    edges: Vec<ConstraintGraphEdge>,
    index: HashMap<String, usize>,
}

impl ConstraintGraphBuilder {
    /// Adds nodes and edges for a constraint.
    fn register(&mut self, constraint: &Constraint) {
        match constraint {
            Constraint::Equal { left, right } => {
                let left_id = self.ensure_type_node(left);
                let right_id = self.ensure_type_node(right);
                if left_id != right_id {
                    self.edges.push(ConstraintGraphEdge {
                        from: left_id,
                        to: right_id,
                        kind: ConstraintGraphEdgeKind::Equal,
                    });
                }
            }
            Constraint::HasCapability { ty, capability, .. } => {
                let ty_id = self.ensure_type_node(ty);
                let cap_id = self.ensure_node(
                    format!("cap:{capability}"),
                    format!("cap:{capability}"),
                    ConstraintGraphNodeKind::Capability,
                );
                self.edges.push(ConstraintGraphEdge {
                    from: ty_id,
                    to: cap_id,
                    kind: ConstraintGraphEdgeKind::Capability,
                });
            }
            Constraint::ImplBound { ty, implementation } => {
                let ty_id = self.ensure_type_node(ty);
                let impl_id = self.ensure_node(
                    format!("impl:{implementation}"),
                    format!("impl:{implementation}"),
                    ConstraintGraphNodeKind::Implementation,
                );
                self.edges.push(ConstraintGraphEdge {
                    from: ty_id,
                    to: impl_id,
                    kind: ConstraintGraphEdgeKind::Implementation,
                });
            }
        }
    }

    /// Ensures there is a node for the type label and returns its ID.
    fn ensure_type_node(&mut self, ty: &Type) -> usize {
        self.ensure_node(
            format!("type:{}", ty.label()),
            ty.label(),
            ConstraintGraphNodeKind::Type,
        )
    }

    /// Ensures there is a node for the unique key.
    fn ensure_node(&mut self, key: String, label: String, kind: ConstraintGraphNodeKind) -> usize {
        if let Some(id) = self.index.get(&key) {
            return *id;
        }
        let id = self.nodes.len();
        self.nodes.push(ConstraintGraphNode { id, label, kind });
        self.index.insert(key, id);
        id
    }
}

/// A trait resolution record.
///
/// # Notes
///
/// - `graph` stores references for visualization.
#[derive(Debug, Clone, Serialize)]
pub struct TraitResolutionRecord {
    /// The trait name.
    pub trait_name: String,
    /// The type arguments as strings.
    pub type_args: Vec<String>,
    /// The display text for the constraint.
    pub constraint: String,
    /// The resolution status.
    pub resolution_state: ResolutionState,
    /// The selected dictionary.
    pub dictionary: ResolutionDictionary,
    /// The candidate dictionaries.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<ResolutionDictionary>,
    /// The pending items.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pending: Vec<String>,
    /// The generalized type variables.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub generalized_typevars: Vec<String>,
    /// The span at the occurrence.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub span: Option<SpanTelemetry>,
    /// References to the graph output.
    pub graph: GraphPointer,
}

impl TraitResolutionRecord {
    /// Builds resolution records from a list of violations.
    fn from_violations(violations: &[TypecheckViolation], export_dot: Option<String>) -> Vec<Self> {
        violations
            .iter()
            .filter_map(|violation| Self::from_violation(violation, export_dot.clone()))
            .collect()
    }

    /// Builds a resolution record from one violation.
    fn from_violation(violation: &TypecheckViolation, export_dot: Option<String>) -> Option<Self> {
        match violation.kind {
            TypecheckViolationKind::StageMismatch => {
                Self::from_stage_mismatch(violation, export_dot)
            }
            TypecheckViolationKind::IteratorStageMismatch => {
                Self::from_iterator_mismatch(violation, export_dot)
            }
            _ => None,
        }
    }

    /// Builds a record for a stage mismatch.
    fn from_stage_mismatch(
        violation: &TypecheckViolation,
        export_dot: Option<String>,
    ) -> Option<Self> {
        let mismatch = violation.capability_mismatch.as_ref()?;
        let trait_name = violation
            .capability
            .clone()
            .unwrap_or_else(|| mismatch.capability().to_string());
        let constraint = format!(
            "{}<expected={}, actual={}>",
            trait_name,
            mismatch.required_label(),
            mismatch.actual_label()
        );
        let dictionary = ResolutionDictionary::for_capability(mismatch);
        Some(Self {
            trait_name,
            type_args: vec![],
            constraint,
            resolution_state: ResolutionState::StageMismatch,
            dictionary,
            candidates: Vec::new(),
            pending: Vec::new(),
            generalized_typevars: Vec::new(),
            span: violation.span.map(SpanTelemetry::from),
            graph: GraphPointer {
                export_dot: export_dot.clone(),
            },
        })
    }

    /// Builds a record for an iterator stage mismatch.
    fn from_iterator_mismatch(
        violation: &TypecheckViolation,
        export_dot: Option<String>,
    ) -> Option<Self> {
        let snapshot = violation.iterator_stage.as_ref()?;
        let trait_name = format!("iterator::{}", snapshot.kind);
        let constraint = format!(
            "{}<source={}, required={}, actual={}>",
            trait_name,
            snapshot.source,
            snapshot.required.label(),
            snapshot.actual.label()
        );
        Some(Self {
            trait_name,
            type_args: vec![snapshot.source.clone()],
            constraint,
            resolution_state: ResolutionState::StageMismatch,
            dictionary: ResolutionDictionary::iterator(snapshot),
            candidates: Vec::new(),
            pending: Vec::new(),
            generalized_typevars: Vec::new(),
            span: violation.span.map(SpanTelemetry::from),
            graph: GraphPointer {
                export_dot: export_dot.clone(),
            },
        })
    }
}

/// References to graph output.
///
/// Stores references for external visualization, such as the DOT output path.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::telemetry::GraphPointer;
///
/// let pointer = GraphPointer { export_dot: Some("graph.dot".to_string()) };
/// assert!(pointer.export_dot.is_some());
/// ```
#[derive(Debug, Clone, Serialize)]
pub struct GraphPointer {
    /// Path to the DOT output.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub export_dot: Option<String>,
}

/// Status of trait resolution.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ResolutionState {
    /// Resolution succeeded.
    Resolved,
    /// The stage does not match.
    StageMismatch,
    /// The obligation could not be resolved.
    Unresolved,
    /// There are multiple candidates.
    Ambiguous,
    /// A type variable remains unresolved.
    UnresolvedTypevar,
    /// A cycle was detected.
    Cyclic,
    /// Resolution is pending.
    Pending,
}

impl Default for ResolutionState {
    /// Returns `Pending` as the initial status.
    fn default() -> Self {
        ResolutionState::Pending
    }
}

/// Details of a resolved dictionary.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::telemetry::ResolutionDictionary;
///
/// let dictionary = ResolutionDictionary {
///     kind: "none".to_string(),
///     identifier: None,
///     trait_name: None,
///     type_args: Vec::new(),
///     repr: None,
///     parameter_index: None,
/// };
/// assert_eq!(dictionary.kind, "none");
/// ```
#[derive(Debug, Clone, Serialize)]
pub struct ResolutionDictionary {
    /// The dictionary kind.
    pub kind: String,
    /// The identifier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identifier: Option<String>,
    /// The trait name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trait_name: Option<String>,
    /// The type arguments as strings.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub type_args: Vec<String>,
    /// Additional display text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repr: Option<String>,
    /// The relevant type argument position.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parameter_index: Option<usize>,
}

impl ResolutionDictionary {
    #[allow(dead_code)]
    /// Returns an empty dictionary resolution.
    fn none() -> Self {
        Self {
            kind: "none".to_string(),
            identifier: None,
            trait_name: None,
            type_args: Vec::new(),
            repr: None,
            parameter_index: None,
        }
    }

    /// Builds dictionary information from a capability mismatch.
    fn for_capability(mismatch: &CapabilityMismatch) -> Self {
        Self {
            kind: "capability".to_string(),
            identifier: Some(mismatch.capability().to_string()),
            trait_name: Some(mismatch.capability().to_string()),
            type_args: Vec::new(),
            repr: Some(format!(
                "required={}, actual={}",
                mismatch.required_label(),
                mismatch.actual_label()
            )),
            parameter_index: None,
        }
    }

    /// Builds dictionary information from an iterator stage violation.
    fn iterator(snapshot: &super::driver::IteratorStageViolationInfo) -> Self {
        Self {
            kind: "iterator".to_string(),
            identifier: snapshot.capability.clone().map(|value| value.to_string()),
            trait_name: Some(snapshot.kind.to_string()),
            type_args: vec![snapshot.source.clone()],
            repr: Some(format!(
                "required={}, actual={}",
                snapshot.required.label(),
                snapshot.actual.label()
            )),
            parameter_index: None,
        }
    }
}

/// A span represented for telemetry.
///
/// # Examples
///
/// ```
/// use reml_frontend::Span;
/// use reml_frontend::typeck::telemetry::SpanTelemetry;
///
/// let span = Span { start: 1, end: 3 };
/// let telemetry = SpanTelemetry::from(span);
/// assert_eq!(telemetry.end, 3);
/// ```
#[derive(Debug, Clone, Serialize)]
pub struct SpanTelemetry {
    /// The start position.
    pub start: u32,
    /// The end position.
    pub end: u32,
}

impl From<Span> for SpanTelemetry {
    /// Converts a `Span` to its telemetry representation.
    fn from(span: Span) -> Self {
        Self {
            start: span.start,
            end: span.end,
        }
    }
}
