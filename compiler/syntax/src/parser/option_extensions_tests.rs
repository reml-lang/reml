use super::*;
use crate::parser::{
    canonical_syntax_profile_from_run_config, lex_identifier_locale_from_run_config,
    lex_identifier_profile_from_run_config, ParserOptions, RunConfig, SyntaxRecoveryMode,
};
use crate::streaming::{StreamFlowConfig, StreamFlowState, StreamingStateConfig};
macro_rules! options_snapshot {
    ($options:expr) => {{
        let options = &$options;
        serde_json::json!({
            "streaming": {
                "packrat_enabled": options.streaming.packrat_enabled,
                "trace_enabled": options.streaming.trace_enabled,
                "packrat_budget_bytes": options.streaming.packrat_budget_bytes,
                "trace_limit": options.streaming.trace_limit,
            },
            "merge_parse_expected": options.merge_parse_expected,
            "streaming_enabled": options.streaming_enabled,
            "stream_flow": options.stream_flow.as_ref().map(|flow| format!("{flow:?}")),
            "lex_identifier_profile": options.lex_identifier_profile.as_str(),
            "lex_identifier_locale": options.lex_identifier_locale.as_ref().map(LocaleId::canonical),
            "allow_top_level_expr": options.allow_top_level_expr,
            "canonical_syntax_profile_error": options.canonical_syntax_profile_error.as_deref(),
        })
    }};
}
mod original {
    use super::*;
    #[derive(Clone, Debug)]
    pub struct BeforeParserOptions {
        /// Internal streaming parser configuration.
        pub streaming: StreamingStateConfig,
        /// Whether to merge diagnostics about expected tokens.
        pub merge_parse_expected: bool,
        /// Whether to enable streaming.
        pub streaming_enabled: bool,
        /// Existing flow state to resume, if any.
        pub stream_flow: Option<StreamFlowState>,
        /// Identifier profile used during lexing.
        pub lex_identifier_profile: IdentifierProfile,
        /// Locale used during lexing.
        pub lex_identifier_locale: Option<LocaleId>,
        /// Whether to allow top-level expressions.
        pub allow_top_level_expr: bool,
        /// Unknown profile name supplied by RunConfig. The parser reports it and rejects the configuration.
        pub canonical_syntax_profile_error: Option<String>,
    }

    impl Default for BeforeParserOptions {
        fn default() -> Self {
            Self {
                streaming: StreamingStateConfig::default(),
                merge_parse_expected: true,
                streaming_enabled: false,
                stream_flow: None,
                lex_identifier_profile: IdentifierProfile::Unicode,
                lex_identifier_locale: None,
                allow_top_level_expr: false,
                canonical_syntax_profile_error: None,
            }
        }
    }

    impl BeforeParserOptions {
        /// Derives the legacy parser options from the run configuration.
        pub fn from_run_config(run_config: &RunConfig) -> Self {
            let canonical_syntax_profile_error =
                canonical_syntax_profile_from_run_config(run_config);
            Self {
                streaming: StreamingStateConfig {
                    packrat_enabled: run_config.packrat,
                    trace_enabled: run_config.trace,
                    ..StreamingStateConfig::default()
                },
                merge_parse_expected: run_config.merge_warnings,
                streaming_enabled: run_config.trace,
                stream_flow: None,
                lex_identifier_profile: lex_identifier_profile_from_run_config(run_config),
                lex_identifier_locale: lex_identifier_locale_from_run_config(run_config),
                allow_top_level_expr: run_config.allow_top_level_expr,
                canonical_syntax_profile_error,
            }
        }

        /// Sets the streaming flow state.
        pub fn with_stream_flow(mut self, flow: Option<StreamFlowState>) -> Self {
            self.stream_flow = flow;
            self
        }

        /// Sets whether streaming is enabled.
        pub fn with_streaming_enabled(mut self, enabled: bool) -> Self {
            self.streaming_enabled = enabled;
            self
        }

        /// Sets the identifier profile used during lexing.
        pub fn with_lex_identifier_profile(mut self, profile: IdentifierProfile) -> Self {
            self.lex_identifier_profile = profile;
            self
        }

        /// Sets the locale used during lexing.
        pub fn with_lex_identifier_locale(mut self, locale: Option<LocaleId>) -> Self {
            self.lex_identifier_locale = locale;
            self
        }
    }

    pub(super) fn canonical_syntax_profile_from_run_config(
        run_config: &RunConfig,
    ) -> Option<String> {
        let selected = run_config
            .extension("canonical_language")
            .and_then(|value| value.as_object())
            .and_then(|map| map.get("profile"))
            .and_then(|value| value.as_str());
        selected
            .filter(|value| *value != "default")
            .map(str::to_string)
    }

    /// Reads the identifier profile from the RunConfig lex extension.
    pub(super) fn lex_identifier_profile_from_run_config(
        run_config: &RunConfig,
    ) -> IdentifierProfile {
        run_config
            .extension("lex")
            .and_then(|value| value.as_object())
            .and_then(|map| map.get("identifier_profile"))
            .and_then(|value| value.as_str())
            .and_then(|text| text.parse::<IdentifierProfile>().ok())
            .unwrap_or_default()
    }

    /// Reads the locale from the RunConfig lex extension.
    pub(super) fn lex_identifier_locale_from_run_config(
        run_config: &RunConfig,
    ) -> Option<LocaleId> {
        run_config
            .extension("lex")
            .and_then(|value| value.as_object())
            .and_then(|map| map.get("identifier_locale"))
            .and_then(|value| value.as_str())
            .and_then(|text| LocaleId::parse(text).ok())
    }
}
#[test]
fn namespace_value_shapes_profile_locale_and_options_keep_all_fields_and_input() {
    use serde_json::json;
    let canonical = [
        json!(null),
        json!(false),
        json!("default"),
        json!({}),
        json!({"profile":null}),
        json!({"profile":0}),
        json!({"profile":"default"}),
        json!({"profile":""}),
        json!({"profile":"DEFAULT"}),
        json!({"profile":"未知🦀"}),
    ];
    let lexical = [
        json!(null),
        json!([]),
        json!("unicode"),
        json!({}),
        json!({"identifier_profile":false,"identifier_locale":0}),
        json!({"identifier_profile":"unicode","identifier_locale":"ja-jp"}),
        json!({"identifier_profile":"ASCII","identifier_locale":"  JA-jp "}),
        json!({"identifier_profile":"ascii-compat","identifier_locale":"tr-tr"}),
        json!({"identifier_profile":"ascii_compat","identifier_locale":"zh-Hant-TW"}),
        json!({"identifier_profile":"未知","identifier_locale":""}),
        json!({"identifier_profile":" unicode ","identifier_locale":"---"}),
    ];
    let default = ParserOptions::default();
    assert_eq!(
        options_snapshot!(default),
        options_snapshot!(original::BeforeParserOptions::default())
    );
    assert_eq!(default.syntax_recovery, SyntaxRecoveryMode::Collect);
    for mask in 0..16 {
        for canonical_value in &canonical {
            for lex_value in &lexical {
                let mut config = RunConfig {
                    packrat: mask & 1 != 0,
                    trace: mask & 2 != 0,
                    merge_warnings: mask & 4 != 0,
                    allow_top_level_expr: mask & 8 != 0,
                    ..RunConfig::default()
                };
                config
                    .extensions
                    .insert("canonical_language".to_string(), canonical_value.clone());
                config
                    .extensions
                    .insert("lex".to_string(), lex_value.clone());
                config.extensions.insert("unrelated".to_string(), json!({"profile":"無関係","identifier_profile":"ascii","identifier_locale":"en"}));
                let input = format!("{config:?}");
                assert_eq!(
                    canonical_syntax_profile_from_run_config(&config),
                    original::canonical_syntax_profile_from_run_config(&config)
                );
                assert_eq!(
                    lex_identifier_profile_from_run_config(&config),
                    original::lex_identifier_profile_from_run_config(&config)
                );
                assert_eq!(
                    lex_identifier_locale_from_run_config(&config),
                    original::lex_identifier_locale_from_run_config(&config)
                );
                let before = original::BeforeParserOptions::from_run_config(&config);
                let after = ParserOptions::from_run_config(&config);
                assert_eq!(options_snapshot!(before), options_snapshot!(after));
                assert_eq!(after.syntax_recovery, SyntaxRecoveryMode::Collect);
                // Run the public builders in sequence against the old owned type and verify they preserve the other fields.
                let flow = StreamFlowState::new(StreamFlowConfig {
                    enabled: true,
                    ..StreamFlowConfig::default()
                });
                let before = before
                    .with_stream_flow(Some(flow.clone()))
                    .with_streaming_enabled(true)
                    .with_lex_identifier_profile(IdentifierProfile::AsciiCompat)
                    .with_lex_identifier_locale(LocaleId::parse("JA-jp").ok());
                let after = after
                    .with_stream_flow(Some(flow))
                    .with_streaming_enabled(true)
                    .with_lex_identifier_profile(IdentifierProfile::AsciiCompat)
                    .with_lex_identifier_locale(LocaleId::parse("JA-jp").ok());
                assert_eq!(options_snapshot!(before), options_snapshot!(after));
                assert_eq!(
                    options_snapshot!(before
                        .with_stream_flow(None)
                        .with_streaming_enabled(false)
                        .with_lex_identifier_profile(IdentifierProfile::Unicode)
                        .with_lex_identifier_locale(None)),
                    options_snapshot!(after
                        .with_stream_flow(None)
                        .with_streaming_enabled(false)
                        .with_lex_identifier_profile(IdentifierProfile::Unicode)
                        .with_lex_identifier_locale(None))
                );
                assert_eq!(format!("{config:?}"), input);
            }
        }
    }
}
