//! Streaming parser runner and continuation state.
//!
//! `StreamingRunner` calls `ParserDriver`. When more input is needed, it returns
//! a [`StreamOutcome::Pending`] with a continuation and an input request.

use crate::parser::api::{ParseResult, RunConfig};
use crate::parser::ast::Module;
use crate::parser::{ParserDriver, ParserOptions};
use crate::streaming::{RuntimeBridgeSignal, StreamFlowMetrics, StreamFlowState, StreamMetrics};

/// Metadata for a streaming parse.
///
/// Combines parsing metrics, flow statistics, and the latest bridge signal.
///
/// # Examples
///
/// ```
/// # use reml_syntax::parser::{ParserOptions, RunConfig, StreamOutcome, StreamingRunner};
/// # use reml_syntax::streaming::{StreamFlowConfig, StreamFlowState};
/// let flow = StreamFlowState::new(StreamFlowConfig::default());
/// let runner = StreamingRunner::new(
///     "fn answer() = 42".to_string(),
///     ParserOptions::default(),
///     RunConfig::default(),
///     flow,
/// );
/// let outcome = runner.run_stream();
/// if let StreamOutcome::Completed { meta, .. } = outcome {
///     let _ = meta.metrics;
/// }
/// ```
///
/// # Notes
///
/// - The caller owns the returned metadata.
/// - `bridge_signal` is `None` when no signal has been received.
#[derive(Debug, Clone)]
pub struct StreamMeta {
    /// Metrics for the parse.
    pub metrics: StreamMetrics,
    /// Flow control metrics.
    pub flow: StreamFlowMetrics,
    /// The most recent bridge signal.
    pub bridge_signal: Option<RuntimeBridgeSignal>,
}

impl StreamMeta {
    /// Builds streaming metadata from the parse result and flow state.
    fn from_result(result: &ParseResult<Module>, flow: &StreamFlowState) -> Self {
        Self {
            metrics: result.stream_metrics,
            flow: flow.metrics(),
            bridge_signal: flow.latest_bridge_signal(),
        }
    }
}

/// Input requirements the runner returns when it is waiting to resume.
///
/// # Examples
///
/// ```
/// # use reml_syntax::parser::DemandHint;
/// let hint = DemandHint {
///     min_bytes: 1,
///     preferred_bytes: Some(4),
///     resume_hint: Some("more".to_string()),
///     reason: Some("stream.chunk".to_string()),
/// };
/// let _ = hint;
/// ```
///
/// # Notes
///
/// - `preferred_bytes` is set when the runner prefers at least `min_bytes`.
/// - `resume_hint` provides guidance to display when resuming.
#[derive(Debug, Clone)]
pub struct DemandHint {
    /// Minimum number of additional bytes required.
    pub min_bytes: usize,
    /// Preferred number of additional bytes.
    pub preferred_bytes: Option<usize>,
    /// An optional hint for resuming.
    pub resume_hint: Option<String>,
    /// Identifier for the reason to resume.
    pub reason: Option<String>,
}

/// State needed to resume a streaming parse.
///
/// Holds the input buffer and configuration for `StreamingRunner::resume`.
///
/// # Examples
///
/// ```
/// # use reml_syntax::parser::{Continuation, ParserOptions, RunConfig};
/// # use reml_syntax::streaming::{StreamFlowConfig, StreamFlowState};
/// let flow = StreamFlowState::new(StreamFlowConfig::default());
/// let continuation = Continuation {
///     buffer: "fn answer() = 42".to_string(),
///     parser_options: ParserOptions::default(),
///     run_config: RunConfig::default(),
///     stream_flow: flow,
///     cursor: 0,
///     chunk_size: 0,
/// };
/// let _ = continuation;
/// ```
///
/// # Notes
///
/// - `cursor` marks the position already parsed in the buffer.
/// - A `chunk_size` of zero parses the buffer in one pass.
#[derive(Debug, Clone)]
pub struct Continuation {
    /// The current input buffer.
    pub buffer: String,
    /// Parser options.
    pub parser_options: ParserOptions,
    /// Run configuration.
    pub run_config: RunConfig,
    /// Streaming flow state.
    pub stream_flow: StreamFlowState,
    /// The offset where the next parse starts.
    pub cursor: usize,
    /// Chunk size for streaming.
    pub chunk_size: usize,
}

/// The result of a streaming parse.
///
/// `Completed` indicates a finished parse and `Pending` requests more input.
///
/// # Examples
///
/// ```
/// # use reml_syntax::parser::{ParserOptions, RunConfig, StreamOutcome, StreamingRunner};
/// # use reml_syntax::streaming::{StreamFlowConfig, StreamFlowState};
/// let flow = StreamFlowState::new(StreamFlowConfig::default());
/// let runner = StreamingRunner::new(
///     "fn answer() = 42".to_string(),
///     ParserOptions::default(),
///     RunConfig::default(),
///     flow,
/// );
/// let outcome = runner.run_stream();
/// match outcome {
///     StreamOutcome::Completed { .. } => {}
///     StreamOutcome::Pending { .. } => {}
/// }
/// ```
///
/// # Notes
///
/// - `Pending` owns a `Continuation` that can be passed to `resume`.
#[derive(Debug)]
pub enum StreamOutcome {
    /// The parse has completed.
    Completed {
        /// The parse result.
        result: Box<ParseResult<Module>>,
        /// Metadata for the parse.
        meta: StreamMeta,
    },
    /// The parser needs more input.
    Pending {
        /// Continuation state for resuming.
        continuation: Box<Continuation>,
        /// The request for more input.
        demand: DemandHint,
        /// Metadata for the parse so far.
        meta: StreamMeta,
    },
}

/// Wraps `ParserDriver` to parse a stream of input.
///
/// Start with `run_stream` and supply further input through `resume`.
///
/// # Examples
///
/// ```
/// # use reml_syntax::parser::{ParserOptions, RunConfig, StreamOutcome, StreamingRunner};
/// # use reml_syntax::streaming::{StreamFlowConfig, StreamFlowState};
/// let flow = StreamFlowState::new(StreamFlowConfig::default());
/// let runner = StreamingRunner::new(
///     "fn answer() = 42".to_string(),
///     ParserOptions::default(),
///     RunConfig::default(),
///     flow,
/// );
/// let outcome = runner.run_stream();
/// if let StreamOutcome::Completed { .. } = outcome {
///     // Handle the completed parse.
/// }
/// ```
///
/// # Notes
///
/// - `StreamingRunner` owns its `Continuation`.
/// - `resume` appends the new input to the buffer and runs the parser again.
#[derive(Debug, Clone)]
pub struct StreamingRunner {
    /// State needed to continue the parse.
    continuation: Continuation,
}

impl StreamingRunner {
    /// Creates a new streaming parser runner.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::parser::{ParserOptions, RunConfig, StreamingRunner};
    /// # use reml_syntax::streaming::{StreamFlowConfig, StreamFlowState};
    /// let flow = StreamFlowState::new(StreamFlowConfig::default());
    /// let runner = StreamingRunner::new(
    ///     "fn answer() = 42".to_string(),
    ///     ParserOptions::default(),
    ///     RunConfig::default(),
    ///     flow,
    /// );
    /// let _ = runner;
    /// ```
    pub fn new(
        buffer: String,
        parser_options: ParserOptions,
        run_config: RunConfig,
        stream_flow: StreamFlowState,
    ) -> Self {
        Self {
            continuation: Continuation::new(buffer, parser_options, run_config, stream_flow),
        }
    }

    /// Restores a runner from an existing continuation.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::parser::{Continuation, ParserOptions, RunConfig, StreamingRunner};
    /// # use reml_syntax::streaming::{StreamFlowConfig, StreamFlowState};
    /// let flow = StreamFlowState::new(StreamFlowConfig::default());
    /// let continuation = Continuation {
    ///     buffer: "fn answer() = 42".to_string(),
    ///     parser_options: ParserOptions::default(),
    ///     run_config: RunConfig::default(),
    ///     stream_flow: flow,
    ///     cursor: 0,
    ///     chunk_size: 0,
    /// };
    /// let runner = StreamingRunner::from_continuation(continuation);
    /// let _ = runner;
    /// ```
    pub fn from_continuation(continuation: Continuation) -> Self {
        Self { continuation }
    }

    /// Runs the streaming parser on the current buffer.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::parser::{ParserOptions, RunConfig, StreamOutcome, StreamingRunner};
    /// # use reml_syntax::streaming::{StreamFlowConfig, StreamFlowState};
    /// let flow = StreamFlowState::new(StreamFlowConfig::default());
    /// let runner = StreamingRunner::new(
    ///     "fn answer() = 42".to_string(),
    ///     ParserOptions::default(),
    ///     RunConfig::default(),
    ///     flow,
    /// );
    /// let outcome = runner.run_stream();
    /// if let StreamOutcome::Completed { .. } = outcome {
    ///     // Handle the completed parse.
    /// }
    /// ```
    pub fn run_stream(self) -> StreamOutcome {
        run_stream_from_continuation(self.continuation)
    }

    /// Records a bridge signal in the streaming state.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::parser::{ParserOptions, RunConfig, StreamingRunner};
    /// # use reml_syntax::streaming::{
    /// #     RuntimeBridgeSignal, RuntimeBridgeSignalKind, StreamFlowConfig, StreamFlowState,
    /// # };
    /// let flow = StreamFlowState::new(StreamFlowConfig::default());
    /// let runner = StreamingRunner::new(
    ///     "fn answer() = 42".to_string(),
    ///     ParserOptions::default(),
    ///     RunConfig::default(),
    ///     flow,
    /// );
    /// let signal = RuntimeBridgeSignal {
    ///     kind: RuntimeBridgeSignalKind::Await,
    ///     parser_offset: None,
    ///     stream_sequence: None,
    ///     stage: None,
    ///     capability: None,
    ///     note: None,
    ///     stage_trace: Vec::new(),
    /// };
    /// runner.record_bridge_signal(signal);
    /// ```
    pub fn record_bridge_signal(&self, signal: RuntimeBridgeSignal) {
        self.continuation.stream_flow.record_bridge_signal(signal);
    }

    /// Appends input to the buffer and resumes parsing.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::parser::{ParserOptions, RunConfig, StreamOutcome, StreamingRunner};
    /// # use reml_syntax::streaming::{StreamFlowConfig, StreamFlowState};
    /// let flow = StreamFlowState::new(StreamFlowConfig::default());
    /// let runner = StreamingRunner::new(
    ///     "fn answer()".to_string(),
    ///     ParserOptions::default(),
    ///     RunConfig::default(),
    ///     flow,
    /// );
    /// let outcome = runner.resume(" = 42");
    /// if let StreamOutcome::Completed { .. } = outcome {
    ///     // Handle the completed parse.
    /// }
    /// ```
    pub fn resume(mut self, more: &str) -> StreamOutcome {
        self.continuation.buffer.push_str(more);
        run_stream_from_continuation(self.continuation)
    }
}

/// Runs the streaming parser from a continuation.
fn run_stream_from_continuation(continuation: Continuation) -> StreamOutcome {
    let mut continuation = continuation;
    let total_len = continuation.buffer.len();
    let chunk_size = continuation.chunk_size;
    let next_cursor = if chunk_size == 0 {
        total_len
    } else {
        (continuation.cursor + chunk_size).min(total_len)
    };

    let mut options = continuation.parser_options.clone();
    options.stream_flow = Some(continuation.stream_flow.clone());
    let result = ParserDriver::parse_with_options_and_run_config(
        &continuation.buffer,
        options,
        continuation.run_config.clone(),
    );
    let meta = StreamMeta::from_result(&result, &continuation.stream_flow);

    continuation.cursor = next_cursor;

    if chunk_size > 0 && continuation.cursor < total_len {
        let demand = DemandHint {
            min_bytes: chunk_size,
            preferred_bytes: Some(chunk_size),
            resume_hint: resume_hint_from_run_config(&continuation.run_config),
            reason: Some("stream.chunk".to_string()),
        };
        StreamOutcome::Pending {
            continuation: Box::new(continuation),
            demand,
            meta,
        }
    } else {
        StreamOutcome::Completed {
            result: Box::new(result),
            meta,
        }
    }
}

impl Continuation {
    /// Builds a continuation for the first parse.
    fn new(
        buffer: String,
        parser_options: ParserOptions,
        run_config: RunConfig,
        stream_flow: StreamFlowState,
    ) -> Self {
        let chunk_size = chunk_size_from_run_config(&run_config);
        Self {
            buffer,
            parser_options,
            run_config,
            stream_flow,
            cursor: 0,
            chunk_size,
        }
    }
}

/// Reads the chunk size from the run configuration.
fn chunk_size_from_run_config(run_config: &RunConfig) -> usize {
    run_config
        .extension("stream")
        .and_then(|value| value.get("chunk_size"))
        .and_then(|value| value.as_u64())
        .map(|value| value as usize)
        .unwrap_or_default()
}

/// Reads the resume hint from the run configuration.
fn resume_hint_from_run_config(run_config: &RunConfig) -> Option<String> {
    run_config
        .extension("stream")
        .and_then(|value| value.get("resume_hint"))
        .and_then(|value| value.as_str())
        .map(|hint| hint.to_string())
}
