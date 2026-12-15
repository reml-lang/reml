//! Prepares flow settings, `RunConfig`, and options, then runs the streaming or regular parser.
use super::run_settings::RunSettings;
use super::runconfig_metadata::merge_stream_extension;
use super::stream_settings::StreamSettings;
use reml_frontend::{
    parser::{ast::Module, ParseResult, ParserOptions, RunConfig},
    streaming::{StreamFlowState, StreamingStateConfig},
};
pub(super) struct ParserSession {
    pub(super) stream_flow_state: StreamFlowState,
    pub(super) run_config: RunConfig,
    pub(super) parser_options: ParserOptions,
}
impl ParserSession {
    pub(super) fn prepare(settings: &RunSettings, stream: &StreamSettings) -> Self {
        let stream_flow_state = StreamFlowState::new(stream.to_flow_config(settings.packrat));
        let mut run_config = settings.to_run_config();
        let packrat_enabled = run_config.packrat;
        run_config = run_config.with_extension("stream", |existing| {
            merge_stream_extension(existing, stream, packrat_enabled)
        });
        let parser_options =
            build_parser_options(settings, stream, &run_config, &stream_flow_state);
        Self {
            stream_flow_state,
            run_config,
            parser_options,
        }
    }
}

fn build_parser_options(
    settings: &RunSettings,
    stream: &StreamSettings,
    run_config: &RunConfig,
    stream_flow_state: &StreamFlowState,
) -> ParserOptions {
    let mut parser_options = ParserOptions::from_run_config(run_config);
    parser_options.streaming = streaming_state_config(settings, stream);
    parser_options.streaming_enabled = stream.enabled || run_config.trace;
    parser_options.stream_flow = Some(stream_flow_state.clone());
    parser_options
}

fn streaming_state_config(settings: &RunSettings, stream: &StreamSettings) -> StreamingStateConfig {
    StreamingStateConfig {
        packrat_enabled: settings.packrat,
        trace_enabled: stream.enabled || settings.trace,
        ..StreamingStateConfig::default()
    }
}
pub(super) fn parse_source(
    source: &str,
    streaming_enabled: bool,
    parser_options: &ParserOptions,
    run_config: &RunConfig,
    stream_flow_state: &StreamFlowState,
) -> ParseResult<Module> {
    reml_frontend::analysis::analyze_with_options(
        source,
        parser_options.clone(),
        run_config.clone(),
        streaming_enabled.then(|| stream_flow_state.clone()),
    )
}
