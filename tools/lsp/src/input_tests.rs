use reml_syntax::analysis::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{ParserOptions, RunConfig};
    use reml_syntax::streaming::{StreamFlowState, StreamFlowConfig};
    use crate::session::OpenDocument;

    #[test]
    fn batch_stream_and_open_document_keep_the_same_syntax() {
        let source = "fn answer() = 42\n";
        let batch = analyze_source(source);
        assert!(batch.value.is_some());
        assert!(batch.diagnostics.is_empty());

        let config = RunConfig::default();
        let flow = StreamFlowState::new(StreamFlowConfig {
            enabled: true,
            ..StreamFlowConfig::default()
        });
        let mut options = ParserOptions::from_run_config(&config);
        options.stream_flow = Some(flow.clone());
        options.streaming_enabled = true;
        let stream = analyze_with_options(source, options, config, Some(flow));
        let document = OpenDocument {
            uri: "file:///sample.reml".into(),
            language_id: Some("reml".into()),
            version: 1,
            text: source.into(),
            last_saved_version: None,
            syntax_limits: Default::default(),
        };
        for result in [document.parse(), stream] {
            assert!(result.diagnostics.is_empty());
            assert_eq!(format!("{:?}", result.value), format!("{:?}", batch.value));
        }
    }
}
