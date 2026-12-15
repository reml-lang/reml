//! Wire ABI contract shared by providers and consumers of typed execution graphs.
//!
//! Current writers and readers handle only `reml.execution-graph-abi/1`.

use serde::{Deserialize, Serialize};

use crate::execution_graph::{
    validate_execution_graph, ExecutionGraph, ExecutionGraphValidationError,
    EXECUTION_GRAPH_SCHEMA_VERSION,
};

pub const EXECUTION_GRAPH_ABI_SCHEMA_VERSION: &str = "reml.execution-graph-abi/1";

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ExecutionGraphAbiEnvelope {
    pub schema_version: String,
    pub graph: ExecutionGraph,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExecutionGraphAbiError {
    pub code: &'static str,
    pub detail: String,
}

impl ExecutionGraphAbiError {
    fn new(code: &'static str, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
        }
    }
}

/// Builds the sole current envelope that a provider may emit.
pub fn write_execution_graph_abi(
    graph: ExecutionGraph,
) -> Result<ExecutionGraphAbiEnvelope, Vec<ExecutionGraphValidationError>> {
    let graph = validate_execution_graph(graph)?.into_inner();
    Ok(ExecutionGraphAbiEnvelope {
        schema_version: EXECUTION_GRAPH_ABI_SCHEMA_VERSION.to_string(),
        graph,
    })
}

/// Strictly validates both the current ABI and graph schema on the consumer side.
pub fn read_execution_graph_abi(
    input: &str,
) -> Result<ExecutionGraphAbiEnvelope, ExecutionGraphAbiError> {
    let envelope = serde_json::from_str::<ExecutionGraphAbiEnvelope>(input).map_err(|error| {
        ExecutionGraphAbiError::new("execution.graph.abi.decode_failed", error.to_string())
    })?;
    if envelope.schema_version != EXECUTION_GRAPH_ABI_SCHEMA_VERSION {
        return Err(ExecutionGraphAbiError::new(
            "execution.graph.abi.version_unsupported",
            envelope.schema_version,
        ));
    }
    if envelope.graph.schema_version != EXECUTION_GRAPH_SCHEMA_VERSION {
        return Err(ExecutionGraphAbiError::new(
            "execution.graph.schema_version_unsupported",
            envelope.graph.schema_version,
        ));
    }
    validate_execution_graph(envelope.graph.clone()).map_err(|errors| {
        ExecutionGraphAbiError::new(
            "execution.graph.abi.graph_invalid",
            errors
                .into_iter()
                .map(|error| format!("{}:{}", error.code, error.path))
                .collect::<Vec<_>>()
                .join(","),
        )
    })?;
    Ok(envelope)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution_graph::ExecutionGraphBuilder;
    use reml_mir::MirSpan;

    fn graph() -> ExecutionGraph {
        let span = MirSpan { start: 0, end: 1 };
        let (builder, input) = ExecutionGraphBuilder::create("abi", "Int", 1, span);
        builder.finish(&input).expect("valid graph").into_inner()
    }

    #[test]
    fn provider_consumer_share_exact_version() {
        let envelope = write_execution_graph_abi(graph()).expect("writer");
        let json = serde_json::to_string(&envelope).expect("json");
        assert_eq!(read_execution_graph_abi(&json).expect("reader"), envelope);
    }

    #[test]
    fn unknown_or_modified_version_never_falls_back() {
        let mut envelope = write_execution_graph_abi(graph()).expect("writer");
        envelope.schema_version = "reml.execution-graph-abi/2".into();
        let error = read_execution_graph_abi(&serde_json::to_string(&envelope).unwrap())
            .expect_err("unknown version");
        assert_eq!(error.code, "execution.graph.abi.version_unsupported");
    }
}
