//! Contract for typed finite execution graphs.

use std::collections::{HashMap, HashSet, VecDeque};

use serde::{Deserialize, Serialize};

use reml_mir::MirSpan;

pub const EXECUTION_GRAPH_SCHEMA_VERSION: &str = "reml.execution-graph/1";
pub const MAX_EXECUTION_GRAPH_CHANNEL_CAPACITY: u32 = 65_535;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionGraph {
    pub schema_version: String,
    pub graph_id: String,
    /// Generation of handles issued by the builder. Handles from another generation or used after finish are rejected.
    pub generation: u64,
    pub input_type: String,
    pub output_type: String,
    pub input_port: String,
    pub output_port: String,
    pub nodes: Vec<ExecutionGraphNode>,
    pub ports: Vec<ExecutionGraphPort>,
    pub edges: Vec<ExecutionGraphEdge>,
    #[serde(default)]
    pub latent_effects: Vec<String>,
    #[serde(default)]
    pub required_capabilities: Vec<ExecutionGraphCapabilityRequirement>,
    pub capture: ExecutionGraphCapture,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionGraphNode {
    pub id: String,
    pub graph_id: String,
    pub generation: u64,
    pub callable_id: String,
    #[serde(default)]
    pub input_ports: Vec<String>,
    pub output_port: String,
    pub span: MirSpan,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionGraphPortDirection {
    Input,
    Output,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionGraphPort {
    pub id: String,
    pub graph_id: String,
    pub generation: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_id: Option<String>,
    pub direction: ExecutionGraphPortDirection,
    pub type_id: String,
    pub span: MirSpan,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionGraphEdgeKind {
    Data,
    Order,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionGraphEdge {
    pub source: String,
    pub target: String,
    pub kind: ExecutionGraphEdgeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capacity: Option<u32>,
    pub span: MirSpan,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionGraphCapabilityRequirement {
    pub id: String,
    pub minimum_stage: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionGraphCapture {
    Reusable,
    SingleUse,
    NonSerializable,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ExecutionGraphValidationError {
    pub code: &'static str,
    pub path: String,
    pub detail: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ValidatedExecutionGraph {
    graph: ExecutionGraph,
    topological_order: Vec<String>,
    index: ExecutionGraphIndex,
}

/// Index built once by the validator and reused by the executor to avoid linear scans.
#[derive(Clone, Debug, Eq, PartialEq)]
struct ExecutionGraphIndex {
    node_by_id: HashMap<String, usize>,
    port_by_id: HashMap<String, usize>,
    incoming_data_edge_by_port: HashMap<String, usize>,
    outgoing_data_edge_by_port: HashMap<String, usize>,
    successors_by_node: Vec<Vec<usize>>,
}

/// Node handle issued by the dynamic builder, bound to the graph identity and generation.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ExecutionGraphNodeHandle {
    pub graph_id: String,
    pub generation: u64,
    pub node_id: String,
}

/// Typed port handle issued by the dynamic builder.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ExecutionGraphPortHandle {
    pub graph_id: String,
    pub generation: u64,
    pub port_id: String,
    pub direction: ExecutionGraphPortDirection,
    pub type_id: String,
}

/// Shared implementation of `PlanBuilder<I>`. Each update consumes the builder, and only finish returns a validated graph.
#[derive(Clone, Debug)]
pub struct ExecutionGraphBuilder {
    graph: ExecutionGraph,
    next_node: u64,
}

impl ExecutionGraphBuilder {
    pub fn create(
        graph_id: impl Into<String>,
        input_type: impl Into<String>,
        generation: u64,
        span: MirSpan,
    ) -> (Self, ExecutionGraphPortHandle) {
        let graph_id = graph_id.into();
        let input_type = input_type.into();
        let input_port = format!("{graph_id}:input");
        let handle = ExecutionGraphPortHandle {
            graph_id: graph_id.clone(),
            generation,
            port_id: input_port.clone(),
            direction: ExecutionGraphPortDirection::Output,
            type_id: input_type.clone(),
        };
        (
            Self {
                graph: ExecutionGraph {
                    schema_version: EXECUTION_GRAPH_SCHEMA_VERSION.into(),
                    graph_id: graph_id.clone(),
                    generation,
                    input_type: input_type.clone(),
                    output_type: input_type.clone(),
                    input_port: input_port.clone(),
                    output_port: input_port.clone(),
                    nodes: Vec::new(),
                    ports: vec![ExecutionGraphPort {
                        id: input_port,
                        graph_id,
                        generation,
                        node_id: None,
                        direction: ExecutionGraphPortDirection::Output,
                        type_id: input_type,
                        span,
                    }],
                    edges: Vec::new(),
                    latent_effects: Vec::new(),
                    required_capabilities: Vec::new(),
                    capture: ExecutionGraphCapture::Reusable,
                },
                next_node: 0,
            },
            handle,
        )
    }

    pub fn add_source(
        mut self,
        callable_id: impl Into<String>,
        output_type: impl Into<String>,
        span: MirSpan,
    ) -> (Self, ExecutionGraphNodeHandle, ExecutionGraphPortHandle) {
        let (node, _, output) = self.add_node(callable_id, None, output_type, span);
        (self, node, output)
    }

    pub fn add_step(
        mut self,
        callable_id: impl Into<String>,
        input_type: impl Into<String>,
        output_type: impl Into<String>,
        span: MirSpan,
    ) -> (
        Self,
        ExecutionGraphNodeHandle,
        ExecutionGraphPortHandle,
        ExecutionGraphPortHandle,
    ) {
        let (node, input, output) =
            self.add_node(callable_id, Some(input_type.into()), output_type, span);
        (
            self,
            node,
            input.expect("add_step always creates an input port"),
            output,
        )
    }

    pub fn connect(
        mut self,
        source: &ExecutionGraphPortHandle,
        target: &ExecutionGraphPortHandle,
        capacity: u32,
        span: MirSpan,
    ) -> Result<Self, Vec<ExecutionGraphValidationError>> {
        let mut errors = Vec::new();
        self.validate_port_handle(source, ExecutionGraphPortDirection::Output, &mut errors);
        self.validate_port_handle(target, ExecutionGraphPortDirection::Input, &mut errors);
        if source.type_id != target.type_id {
            errors.push(ExecutionGraphValidationError::new(
                "plan.port.type_mismatch",
                "connect",
                format!("{} != {}", source.type_id, target.type_id),
            ));
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        self.graph.edges.push(ExecutionGraphEdge {
            source: source.port_id.clone(),
            target: target.port_id.clone(),
            kind: ExecutionGraphEdgeKind::Data,
            capacity: Some(capacity),
            span,
        });
        Ok(self)
    }

    pub fn order_before(
        mut self,
        before: &ExecutionGraphNodeHandle,
        after: &ExecutionGraphNodeHandle,
        span: MirSpan,
    ) -> Result<Self, Vec<ExecutionGraphValidationError>> {
        let mut errors = Vec::new();
        self.validate_node_handle(before, &mut errors);
        self.validate_node_handle(after, &mut errors);
        if !errors.is_empty() {
            return Err(errors);
        }
        self.graph.edges.push(ExecutionGraphEdge {
            source: before.node_id.clone(),
            target: after.node_id.clone(),
            kind: ExecutionGraphEdgeKind::Order,
            capacity: None,
            span,
        });
        Ok(self)
    }

    pub fn set_contract(
        mut self,
        latent_effects: Vec<String>,
        required_capabilities: Vec<ExecutionGraphCapabilityRequirement>,
        capture: ExecutionGraphCapture,
    ) -> Self {
        self.graph.latent_effects = latent_effects;
        self.graph.required_capabilities = required_capabilities;
        self.graph.capture = capture;
        self
    }

    pub fn finish(
        mut self,
        output: &ExecutionGraphPortHandle,
    ) -> Result<ValidatedExecutionGraph, Vec<ExecutionGraphValidationError>> {
        let mut errors = Vec::new();
        self.validate_port_handle(output, ExecutionGraphPortDirection::Output, &mut errors);
        if !errors.is_empty() {
            return Err(errors);
        }
        self.graph.output_port = output.port_id.clone();
        self.graph.output_type = output.type_id.clone();
        validate_execution_graph(self.graph)
    }

    fn add_node(
        &mut self,
        callable_id: impl Into<String>,
        input_type: Option<String>,
        output_type: impl Into<String>,
        span: MirSpan,
    ) -> (
        ExecutionGraphNodeHandle,
        Option<ExecutionGraphPortHandle>,
        ExecutionGraphPortHandle,
    ) {
        let ordinal = self.next_node;
        self.next_node += 1;
        let node_id = format!("{}:node:{ordinal}", self.graph.graph_id);
        let input = input_type.map(|type_id| ExecutionGraphPortHandle {
            graph_id: self.graph.graph_id.clone(),
            generation: self.graph.generation,
            port_id: format!("{node_id}:in"),
            direction: ExecutionGraphPortDirection::Input,
            type_id,
        });
        let output = ExecutionGraphPortHandle {
            graph_id: self.graph.graph_id.clone(),
            generation: self.graph.generation,
            port_id: format!("{node_id}:out"),
            direction: ExecutionGraphPortDirection::Output,
            type_id: output_type.into(),
        };
        if let Some(input) = &input {
            self.graph.ports.push(ExecutionGraphPort {
                id: input.port_id.clone(),
                graph_id: input.graph_id.clone(),
                generation: input.generation,
                node_id: Some(node_id.clone()),
                direction: input.direction,
                type_id: input.type_id.clone(),
                span,
            });
        }
        self.graph.ports.push(ExecutionGraphPort {
            id: output.port_id.clone(),
            graph_id: output.graph_id.clone(),
            generation: output.generation,
            node_id: Some(node_id.clone()),
            direction: output.direction,
            type_id: output.type_id.clone(),
            span,
        });
        self.graph.nodes.push(ExecutionGraphNode {
            id: node_id.clone(),
            graph_id: self.graph.graph_id.clone(),
            generation: self.graph.generation,
            callable_id: callable_id.into(),
            input_ports: input.iter().map(|handle| handle.port_id.clone()).collect(),
            output_port: output.port_id.clone(),
            span,
        });
        (
            ExecutionGraphNodeHandle {
                graph_id: self.graph.graph_id.clone(),
                generation: self.graph.generation,
                node_id,
            },
            input,
            output,
        )
    }

    fn validate_port_handle(
        &self,
        handle: &ExecutionGraphPortHandle,
        direction: ExecutionGraphPortDirection,
        errors: &mut Vec<ExecutionGraphValidationError>,
    ) {
        if handle.graph_id != self.graph.graph_id {
            errors.push(ExecutionGraphValidationError::new(
                "plan.handle.foreign_graph",
                "handle.graph_id",
                &handle.port_id,
            ));
        } else if handle.generation != self.graph.generation {
            errors.push(ExecutionGraphValidationError::new(
                "plan.handle.stale",
                "handle.generation",
                &handle.port_id,
            ));
        } else if handle.direction != direction {
            errors.push(ExecutionGraphValidationError::new(
                "plan.port.direction",
                "handle.direction",
                &handle.port_id,
            ));
        } else if !self
            .graph
            .ports
            .iter()
            .any(|port| port.id == handle.port_id && port.type_id == handle.type_id)
        {
            errors.push(ExecutionGraphValidationError::new(
                "plan.port.unknown",
                "handle.port_id",
                &handle.port_id,
            ));
        }
    }

    fn validate_node_handle(
        &self,
        handle: &ExecutionGraphNodeHandle,
        errors: &mut Vec<ExecutionGraphValidationError>,
    ) {
        if handle.graph_id != self.graph.graph_id {
            errors.push(ExecutionGraphValidationError::new(
                "plan.handle.foreign_graph",
                "handle.graph_id",
                &handle.node_id,
            ));
        } else if handle.generation != self.graph.generation {
            errors.push(ExecutionGraphValidationError::new(
                "plan.handle.stale",
                "handle.generation",
                &handle.node_id,
            ));
        } else if !self
            .graph
            .nodes
            .iter()
            .any(|node| node.id == handle.node_id)
        {
            errors.push(ExecutionGraphValidationError::new(
                "plan.node.unknown",
                "handle.node_id",
                &handle.node_id,
            ));
        }
    }
}

impl ValidatedExecutionGraph {
    /// Extracts the owned graph from a validated value.
    pub fn into_inner(self) -> ExecutionGraph {
        self.graph
    }

    pub fn graph(&self) -> &ExecutionGraph {
        &self.graph
    }

    pub fn topological_order(&self) -> &[String] {
        &self.topological_order
    }

    pub fn node(&self, id: &str) -> Option<&ExecutionGraphNode> {
        self.index
            .node_by_id
            .get(id)
            .and_then(|index| self.graph.nodes.get(*index))
    }

    pub fn port(&self, id: &str) -> Option<&ExecutionGraphPort> {
        self.index
            .port_by_id
            .get(id)
            .and_then(|index| self.graph.ports.get(*index))
    }

    pub fn incoming_data_edge(&self, port_id: &str) -> Option<&ExecutionGraphEdge> {
        self.index
            .incoming_data_edge_by_port
            .get(port_id)
            .and_then(|index| self.graph.edges.get(*index))
    }

    pub fn outgoing_data_edge(&self, port_id: &str) -> Option<&ExecutionGraphEdge> {
        self.index
            .outgoing_data_edge_by_port
            .get(port_id)
            .and_then(|index| self.graph.edges.get(*index))
    }

    pub fn successors(&self, node_id: &str) -> Option<impl Iterator<Item = &ExecutionGraphNode>> {
        let index = *self.index.node_by_id.get(node_id)?;
        Some(
            self.index.successors_by_node[index]
                .iter()
                .filter_map(|index| self.graph.nodes.get(*index)),
        )
    }
}

impl ExecutionGraphValidationError {
    fn new(code: &'static str, path: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            code,
            path: path.into(),
            detail: detail.into(),
        }
    }
}

pub fn validate_execution_graph(
    graph: ExecutionGraph,
) -> Result<ValidatedExecutionGraph, Vec<ExecutionGraphValidationError>> {
    let mut errors = Vec::new();
    if graph.schema_version != EXECUTION_GRAPH_SCHEMA_VERSION {
        errors.push(ExecutionGraphValidationError::new(
            "plan.schema.unsupported",
            "$.schema_version",
            &graph.schema_version,
        ));
    }
    if graph.graph_id.trim().is_empty() {
        errors.push(ExecutionGraphValidationError::new(
            "plan.graph.identity_missing",
            "$.graph_id",
            "graph identity is empty",
        ));
    }

    let mut nodes = HashMap::new();
    for (index, node) in graph.nodes.iter().enumerate() {
        if node.graph_id != graph.graph_id {
            errors.push(ExecutionGraphValidationError::new(
                "plan.handle.foreign_graph",
                format!("$.nodes[{index}].graph_id"),
                &node.id,
            ));
        }
        if node.generation != graph.generation {
            errors.push(ExecutionGraphValidationError::new(
                "plan.handle.stale",
                format!("$.nodes[{index}].generation"),
                &node.id,
            ));
        }
        if nodes.insert(node.id.as_str(), index).is_some() {
            errors.push(ExecutionGraphValidationError::new(
                "plan.node.duplicate",
                format!("$.nodes[{index}].id"),
                &node.id,
            ));
        }
    }

    let mut ports = HashMap::new();
    for (index, port) in graph.ports.iter().enumerate() {
        if port.graph_id != graph.graph_id {
            errors.push(ExecutionGraphValidationError::new(
                "plan.handle.foreign_graph",
                format!("$.ports[{index}].graph_id"),
                &port.id,
            ));
        }
        if port.generation != graph.generation {
            errors.push(ExecutionGraphValidationError::new(
                "plan.handle.stale",
                format!("$.ports[{index}].generation"),
                &port.id,
            ));
        }
        if port.type_id.trim().is_empty() {
            errors.push(ExecutionGraphValidationError::new(
                "plan.port.type_missing",
                format!("$.ports[{index}].type_id"),
                &port.id,
            ));
        }
        if port
            .node_id
            .as_deref()
            .is_some_and(|node| !nodes.contains_key(node))
        {
            errors.push(ExecutionGraphValidationError::new(
                "plan.node.unknown",
                format!("$.ports[{index}].node_id"),
                &port.id,
            ));
        }
        if ports.insert(port.id.as_str(), index).is_some() {
            errors.push(ExecutionGraphValidationError::new(
                "plan.port.duplicate",
                format!("$.ports[{index}].id"),
                &port.id,
            ));
        }
    }

    validate_public_ports(&graph, &ports, &mut errors);
    let mut adjacency = vec![Vec::new(); graph.nodes.len()];
    let mut adjacency_dedup = HashSet::new();
    let mut indegree = vec![0usize; graph.nodes.len()];
    let mut connected_inputs = HashSet::new();
    let mut connected_outputs = HashSet::new();
    let mut incoming_data_edge_by_port = HashMap::new();

    for (index, edge) in graph.edges.iter().enumerate() {
        let path = format!("$.edges[{index}]");
        let endpoints = match edge.kind {
            ExecutionGraphEdgeKind::Data => validate_data_edge(
                edge,
                &path,
                index,
                &graph,
                &nodes,
                &ports,
                &mut connected_inputs,
                &mut connected_outputs,
                &mut incoming_data_edge_by_port,
                &mut errors,
            ),
            ExecutionGraphEdgeKind::Order => {
                if edge.capacity.is_some() {
                    errors.push(ExecutionGraphValidationError::new(
                        "plan.capacity.order_edge",
                        format!("{path}.capacity"),
                        "order edge cannot have capacity",
                    ));
                }
                if let (Some(source), Some(target)) = (
                    nodes.get(edge.source.as_str()).copied(),
                    nodes.get(edge.target.as_str()).copied(),
                ) {
                    Some((source, target))
                } else {
                    errors.push(ExecutionGraphValidationError::new(
                        "plan.node.unknown",
                        path,
                        "order edge endpoint is unknown",
                    ));
                    None
                }
            }
        };
        if let Some((source, target)) = endpoints {
            if source == target {
                errors.push(ExecutionGraphValidationError::new(
                    "plan.graph.cycle",
                    format!("$.edges[{index}]"),
                    "self edge",
                ));
            } else if adjacency_dedup.insert((source, target)) {
                adjacency[source].push(target);
                indegree[target] += 1;
            }
        }
    }

    for node in graph.nodes.iter() {
        for input in &node.input_ports {
            if !connected_inputs.contains(input.as_str()) {
                errors.push(ExecutionGraphValidationError::new(
                    "plan.graph.unconnected_input",
                    format!("$.nodes[{}].input_ports", node.id),
                    input,
                ));
            }
        }
    }

    let order = topological_order(&adjacency, &mut indegree);
    if order.len() != nodes.len() {
        errors.push(ExecutionGraphValidationError::new(
            "plan.graph.cycle",
            "$.edges",
            "data/order edge union contains a cycle",
        ));
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let topological_order = order
        .into_iter()
        .map(|index| graph.nodes[index].id.clone())
        .collect();
    let successors_by_node = adjacency;
    let node_by_id = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(index, node)| (node.id.clone(), index))
        .collect();
    let port_by_id = graph
        .ports
        .iter()
        .enumerate()
        .map(|(index, port)| (port.id.clone(), index))
        .collect();
    let outgoing_data_edge_by_port = graph
        .edges
        .iter()
        .enumerate()
        .filter(|(_, edge)| edge.kind == ExecutionGraphEdgeKind::Data)
        .map(|(index, edge)| (edge.source.clone(), index))
        .collect();
    Ok(ValidatedExecutionGraph {
        graph,
        topological_order,
        index: ExecutionGraphIndex {
            node_by_id,
            port_by_id,
            incoming_data_edge_by_port,
            outgoing_data_edge_by_port,
            successors_by_node,
        },
    })
}

fn validate_public_ports(
    graph: &ExecutionGraph,
    ports: &HashMap<&str, usize>,
    errors: &mut Vec<ExecutionGraphValidationError>,
) {
    for (id, ty, path) in [
        (&graph.input_port, &graph.input_type, "$.input_port"),
        (&graph.output_port, &graph.output_type, "$.output_port"),
    ] {
        match ports
            .get(id.as_str())
            .and_then(|index| graph.ports.get(*index))
        {
            Some(port)
                if port.direction == ExecutionGraphPortDirection::Output && &port.type_id == ty => {
            }
            Some(_) => errors.push(ExecutionGraphValidationError::new(
                "plan.port.type_mismatch",
                path,
                id,
            )),
            None => errors.push(ExecutionGraphValidationError::new(
                "plan.port.unknown",
                path,
                id,
            )),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn validate_data_edge<'a>(
    edge: &'a ExecutionGraphEdge,
    path: &str,
    edge_index: usize,
    graph: &'a ExecutionGraph,
    nodes: &HashMap<&'a str, usize>,
    ports: &HashMap<&'a str, usize>,
    connected_inputs: &mut HashSet<&'a str>,
    connected_outputs: &mut HashSet<&'a str>,
    incoming_data_edge_by_port: &mut HashMap<String, usize>,
    errors: &mut Vec<ExecutionGraphValidationError>,
) -> Option<(usize, usize)> {
    let Some(source) = ports
        .get(edge.source.as_str())
        .and_then(|index| graph.ports.get(*index))
    else {
        errors.push(ExecutionGraphValidationError::new(
            "plan.port.unknown",
            format!("{path}.source"),
            &edge.source,
        ));
        return None;
    };
    let Some(target) = ports
        .get(edge.target.as_str())
        .and_then(|index| graph.ports.get(*index))
    else {
        errors.push(ExecutionGraphValidationError::new(
            "plan.port.unknown",
            format!("{path}.target"),
            &edge.target,
        ));
        return None;
    };
    if source.direction != ExecutionGraphPortDirection::Output
        || target.direction != ExecutionGraphPortDirection::Input
    {
        errors.push(ExecutionGraphValidationError::new(
            "plan.port.direction",
            path,
            "data edge must connect output to input",
        ));
    }
    if source.type_id != target.type_id {
        errors.push(ExecutionGraphValidationError::new(
            "plan.port.type_mismatch",
            path,
            format!("{} != {}", source.type_id, target.type_id),
        ));
    }
    let capacity = edge.capacity.unwrap_or(0);
    if !(1..=MAX_EXECUTION_GRAPH_CHANNEL_CAPACITY).contains(&capacity) {
        errors.push(ExecutionGraphValidationError::new(
            "plan.capacity.invalid",
            format!("{path}.capacity"),
            capacity.to_string(),
        ));
    }
    if !connected_inputs.insert(target.id.as_str()) {
        errors.push(ExecutionGraphValidationError::new(
            "plan.topology.unsupported_fan_in",
            path,
            &target.id,
        ));
    }
    incoming_data_edge_by_port.insert(target.id.clone(), edge_index);
    if !connected_outputs.insert(source.id.as_str()) {
        errors.push(ExecutionGraphValidationError::new(
            "plan.topology.unsupported_fan_out",
            path,
            &source.id,
        ));
    }
    match (source.node_id.as_deref(), target.node_id.as_deref()) {
        (Some(source), Some(target)) => Some((
            *nodes.get(source).expect("validated source node"),
            *nodes.get(target).expect("validated target node"),
        )),
        _ => None,
    }
}

fn topological_order(adjacency: &[Vec<usize>], indegree: &mut [usize]) -> Vec<usize> {
    let mut queue = indegree
        .iter()
        .enumerate()
        .filter_map(|(index, degree)| (*degree == 0).then_some(index))
        .collect::<VecDeque<_>>();
    let mut order = Vec::with_capacity(indegree.len());
    while let Some(node) = queue.pop_front() {
        order.push(node);
        for target in &adjacency[node] {
            let degree = indegree.get_mut(*target).expect("known target");
            *degree -= 1;
            if *degree == 0 {
                queue.push_back(*target);
            }
        }
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn port(
        id: &str,
        node: Option<&str>,
        direction: ExecutionGraphPortDirection,
    ) -> ExecutionGraphPort {
        ExecutionGraphPort {
            id: id.into(),
            graph_id: "g".into(),
            generation: 1,
            node_id: node.map(str::to_string),
            direction,
            type_id: "Int".into(),
            span: MirSpan::default(),
        }
    }

    fn graph() -> ExecutionGraph {
        ExecutionGraph {
            schema_version: EXECUTION_GRAPH_SCHEMA_VERSION.into(),
            graph_id: "g".into(),
            generation: 1,
            input_type: "Int".into(),
            output_type: "Int".into(),
            input_port: "external".into(),
            output_port: "b.out".into(),
            nodes: vec![
                ExecutionGraphNode {
                    id: "a".into(),
                    graph_id: "g".into(),
                    generation: 1,
                    callable_id: "a".into(),
                    input_ports: vec!["a.in".into()],
                    output_port: "a.out".into(),
                    span: MirSpan::default(),
                },
                ExecutionGraphNode {
                    id: "b".into(),
                    graph_id: "g".into(),
                    generation: 1,
                    callable_id: "b".into(),
                    input_ports: vec!["b.in".into()],
                    output_port: "b.out".into(),
                    span: MirSpan::default(),
                },
            ],
            ports: vec![
                port("external", None, ExecutionGraphPortDirection::Output),
                port("a.in", Some("a"), ExecutionGraphPortDirection::Input),
                port("a.out", Some("a"), ExecutionGraphPortDirection::Output),
                port("b.in", Some("b"), ExecutionGraphPortDirection::Input),
                port("b.out", Some("b"), ExecutionGraphPortDirection::Output),
            ],
            edges: vec![
                ExecutionGraphEdge {
                    source: "external".into(),
                    target: "a.in".into(),
                    kind: ExecutionGraphEdgeKind::Data,
                    capacity: Some(1),
                    span: MirSpan::default(),
                },
                ExecutionGraphEdge {
                    source: "a.out".into(),
                    target: "b.in".into(),
                    kind: ExecutionGraphEdgeKind::Data,
                    capacity: Some(1),
                    span: MirSpan::default(),
                },
            ],
            latent_effects: vec![],
            required_capabilities: vec![],
            capture: ExecutionGraphCapture::Reusable,
        }
    }

    #[test]
    fn validates_typed_data_graph() {
        let validated = validate_execution_graph(graph()).expect("valid graph");
        assert_eq!(validated.topological_order(), ["a", "b"]);
    }

    #[test]
    fn rejects_capacity_and_mixed_cycle() {
        let mut graph = graph();
        graph.edges[0].capacity = Some(0);
        graph.edges.push(ExecutionGraphEdge {
            source: "b".into(),
            target: "a".into(),
            kind: ExecutionGraphEdgeKind::Order,
            capacity: None,
            span: MirSpan::default(),
        });
        let codes = validate_execution_graph(graph)
            .unwrap_err()
            .into_iter()
            .map(|error| error.code)
            .collect::<BTreeSet<_>>();
        assert!(codes.contains("plan.capacity.invalid"));
        assert!(codes.contains("plan.graph.cycle"));
    }

    #[test]
    fn rejects_foreign_graph_handle() {
        let mut graph = graph();
        graph.ports[1].graph_id = "other".into();
        let errors = validate_execution_graph(graph).unwrap_err();
        assert!(errors
            .iter()
            .any(|error| error.code == "plan.handle.foreign_graph"));
    }

    #[test]
    fn dynamic_builder_finishes_only_through_shared_validator() {
        let span = MirSpan::default();
        let (builder, _) = ExecutionGraphBuilder::create("dynamic", "Unit", 7, span);
        let (builder, _, source_output) = builder.add_source("source", "Int", span);
        let (builder, _, step_input, step_output) = builder.add_step("step", "Int", "Int", span);
        let builder = builder
            .connect(&source_output, &step_input, 1, span)
            .expect("same graph typed connection");
        let validated = builder
            .finish(&step_output)
            .expect("validated dynamic graph");
        assert_eq!(validated.topological_order().len(), 2);
        assert_eq!(validated.graph().generation, 7);
    }

    #[test]
    fn dynamic_builder_rejects_foreign_and_stale_handles_before_finish() {
        let span = MirSpan::default();
        let (left, _) = ExecutionGraphBuilder::create("left", "Unit", 1, span);
        let (_left, _, left_output) = left.add_source("source", "Int", span);
        let (right, _) = ExecutionGraphBuilder::create("right", "Unit", 2, span);
        let (right, _, right_input, _) = right.add_step("step", "Int", "Int", span);
        let foreign = right
            .connect(&left_output, &right_input, 1, span)
            .expect_err("foreign graph handle must fail");
        assert!(foreign
            .iter()
            .any(|error| error.code == "plan.handle.foreign_graph"));

        let (builder, _) = ExecutionGraphBuilder::create("stale", "Unit", 3, span);
        let (builder, _, output) = builder.add_source("source", "Int", span);
        let mut stale = output.clone();
        stale.generation = 2;
        let errors = builder.finish(&stale).expect_err("stale output must fail");
        assert!(errors.iter().any(|error| error.code == "plan.handle.stale"));
    }
}
