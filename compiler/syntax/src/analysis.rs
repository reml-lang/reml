//! CLI、LSP、整形で共有する入力単位の解析。入出力や表示方法をここに持ち込まない。
use crate::{
    parser::{
        ast::Module, ParseResult, ParserDriver, ParserOptions, RunConfig, StreamOutcome,
        StreamingRunner,
    },
    streaming::StreamFlowState,
};

/// 対話時と整形時は既定の構文設定を使う。
pub fn analyze_source(source: &str) -> ParseResult<Module> {
    let config = RunConfig::default();
    let options = ParserOptions::from_run_config(&config);
    analyze_with_options(source, options, config, None)
}

/// 通常の構文解析と、全入力を受け取るまで継続するストリーミング解析を扱う。
/// CLI で指定した実行設定とフロー状態をそのまま引き継ぐ。
pub fn analyze_with_options(
    source: &str,
    options: ParserOptions,
    config: RunConfig,
    stream: Option<StreamFlowState>,
) -> ParseResult<Module> {
    let Some(flow) = stream else {
        return ParserDriver::parse_with_options_and_run_config(source, options, config);
    };
    let mut runner = StreamingRunner::new(source.to_owned(), options, config, flow);
    loop {
        match runner.run_stream() {
            StreamOutcome::Completed { result, .. } => return *result,
            StreamOutcome::Pending { continuation, .. } => {
                runner = StreamingRunner::from_continuation(*continuation);
            }
        }
    }
}
