//! Parser driver for the Rust frontend.

use crate::parser::parse_error::Simple;
use chumsky::prelude::*;
use chumsky::recursive::Recursive;
use chumsky::stream::Stream;
use chumsky::Parser as ChumskyParser;
use reml_contracts::trait_environment::TypeSyntaxVersion;
use reml_text_core::{locale::LocaleId, UnicodeError};
use serde::Serialize;
use smol_str::SmolStr;
use std::ops::Range;

/// Defines the public parser API and result types.
pub mod api;
/// Reads the references in `asm` templates.
pub mod asm_template;
/// Defines the abstract syntax tree.
pub mod ast;
/// Tracks reader-only compatibility syntax and emits profile-specific diagnostics.
pub mod compatibility_syntax;
/// Provides an AST adapter for the Project Index.
pub mod index_adapter;
pub mod path_syntax;
/// Defines the supporting types for streaming parses.
pub mod streaming_runner;

mod active_pattern_declarations;
mod parse_error;
mod attribute_arguments;
mod bounded_syntax;
use attribute_arguments::{
    named_attribute_argument, string_literal_value, validate_attribute_arguments,
    AttributeArgumentIssue,
};
mod attribute_diagnostics;
use attribute_diagnostics::collect_attribute_diagnostics;
mod attribute_grammar;
mod binding_declarations;
mod declaration_generics;
mod declaration_leaves;
mod declaration_parameters;
mod declaration_signatures;
mod delimiter_recovery;
mod effect_operations;
use effect_operations::collect_effect_operation_diagnostics;
mod effect_handlers;
use effect_handlers::collect_effect_handler_diagnostics;
mod effect_declarations;
mod expr_asm;
mod expr_assignment;
mod expr_blocks;
mod expr_cast;
mod expr_collections;
mod expr_effect_blocks;
mod expr_handlers;
mod expr_if;
mod expr_jumps;
mod expr_lambdas;
mod expr_llvm_ir;
mod expr_loops;
mod let_else;
mod expr_match;
mod expr_owners;
mod expr_perform;
mod expr_postfix;
mod expr_precedence;
mod expr_primitives;
mod expr_test_parser;
mod expr_unary;
mod extern_declarations;
mod extern_ownership;
use extern_ownership::validate_extern_ownership_subjects;
mod final_diagnostics;
mod function_bodies;
mod function_declarations;
mod identifiers;
mod impl_declarations;
mod prop_declarations;
mod initial_diagnostics;
mod interpolation_normalize;
use interpolation_normalize::{
    build_string_interpolation_diagnostic, normalize_string_interpolations,
};
mod interpolation_scanner;
mod interpolation_spans;
pub use expr_collections::generated_list_from;
pub use interpolation_spans::rewrite_patterns;
use binding_declarations::{build_let_decl_parser, build_var_decl_parser};
#[cfg(test)]
use interpolation_scanner::scan_interpolation_segments;
mod module_blocks;
mod module_expressions;
mod module_items;
use module_items::ModuleItem;
mod module_paths;
mod name_paths;
mod nested_match;
use nested_match::normalize_nested_match_arms;
mod nominal_declarations;
use name_paths::{merge_dotted_ident, merge_qualified_ident};
mod ownership_constraints;
use ownership_constraints::ownership_argument_issues;
mod pattern_grammar;
mod pattern_literals;
mod expr_concurrency;
use expr_concurrency::{collect_spawn_scope_diagnostics, ConcurrencySyntax};
mod rec_lambdas;
use rec_lambdas::collect_rec_lambda_diagnostics;
mod recover_control;
mod registered_attributes;
use registered_attributes::validate_registered_attributes;
mod cfg_diagnostics;
mod stream_records;
use stream_records::{record_streaming_error, record_streaming_success};
mod option_extensions;
mod prefix;
mod trace_walk;
use trace_walk::append_module_trace_events;
mod stream_observation;
use prefix::parse_top_level_prefix;
mod token_diagnostics;
use token_diagnostics::{
    detect_chained_static_selection_diagnostics, detect_handle_missing_with_tokens,
    detect_invalid_char_literal_diagnostics, detect_invalid_string_unicode_escapes,
    detect_invalid_test_scope_diagnostics, detect_quotes_in_interpolation,
    detect_reserved_identifier_diagnostics, detect_unsupported_test_generics_diagnostics,
};
mod expected_tokens;
use expected_tokens::{
    expression_expected_tokens, is_expression_recover_context, token_kind_expectations,
};
mod expected_diagnostics;
use expected_diagnostics::{build_diagnostic_from_error, build_parse_error, format_simple_error};
mod result_adapter;
use result_adapter::{build_parser_reply, parse_result_from_module};
mod module_policy;
mod scalar_literals;
mod statements;
mod test_declarations;
use module_policy::{collect_top_level_expr_diagnostics, collect_use_diagnostics};
mod use_conflicts;
use use_conflicts::collect_use_conflict_diagnostics;
pub(crate) use use_conflicts::declaration_binding_names;
mod syntax_recovery;
mod trace_events;
use statements::build_stmt_parser;
pub use syntax_recovery::{SyntaxRecoveryLimits, SyntaxRecoveryMode};
mod token_driver;
mod trait_declarations;
use token_driver::{input_token_pairs, map_parse_errors, module_trace_events, normalize_module};
mod type_declarations;
mod type_grammar;
mod value_declarations;
use scalar_literals::{parse_integer_literal, parse_string_literal_value};

pub use self::api::{
    LeftRecursionMode, ParseError, ParseResult, ParseResultInput, ParseResultWithRest, Parser,
    Reply, RunConfig, State,
};
pub use self::compatibility_syntax::CompatibilitySyntaxOccurrence;
pub use self::streaming_runner::{
    Continuation, DemandHint, StreamMeta, StreamOutcome, StreamingRunner,
};

/// Diagnostic code for an unknown token.
const CODE_UNKNOWN_TOKEN: &str = "parser.lexer.unknown_token";
/// Diagnostic code for a missing token.
const CODE_MISSING_TOKEN: &str = "parser.syntax.missing_token";
/// Diagnostic code for unexpected syntax.
const CODE_UNEXPECTED_STRUCTURE: &str = "parser.syntax.unexpected_structure";
/// Diagnostic code for an inconsistent internal state.
const CODE_INTERNAL_STATE: &str = "parser.internal.state";
/// Diagnostic code for expected tokens.
const CODE_EXPECTED_TOKENS: &str = "parser.syntax.expected_tokens";
/// Diagnostic code for misuse of a reserved word.
const CODE_RESERVED_KEYWORD: &str = "parser.ident.reserved_keyword";
/// Diagnostic code for an invalid escape in a character literal.
const CODE_CHAR_ESCAPE_INVALID: &str = "parser.literal.char_escape_invalid";

use crate::canonical_profile::{CanonicalProfileAdapter, CanonicalProfileConsumer};
use crate::diagnostic::{recover::ExpectedTokensSummary, FrontendDiagnostic};
use crate::lexer::{
    lex_source_until_error, lex_source_with_options, IdentifierProfile, LexOutput, LexerOptions,
};
use crate::span::Span;
use crate::streaming::{
    PackratCacheEntry, PackratSnapshot, PackratStats, StreamFlowState, StreamMetrics,
    StreamingState, StreamingStateConfig, TraceFrame,
};
use crate::token::{Token, TokenKind};
use crate::unicode::UnicodeDetail;
use ast::{
    ActivePatternDecl, AsmExpr, AsmOperand, AsmOperandMode, AsmRegister, AsmTemplate, Attribute,
    Decl, DeclKind, EffectAnnotation, EffectDecl, EnumDecl, EnumVariant, Expr, ExprKind,
    ExternItem, FixityKind, Function, FunctionSignature, HandleExpr, HandlerDecl, HandlerEntry,
    Ident, ImplDecl, ImplItem, IntBase, Literal, LiteralKind, LlvmIrExpr, MatchArm, Module,
    ModuleBody, ModuleDecl, ModuleHeader, ModulePath, OperationDecl, Param, Pattern, PatternKind,
    PatternRecordField, QualifiedName, RecordField, RelativeHead, SlicePatternItem, Stmt, StmtKind,
    StringKind, StructDecl, TestDecl, TraitDecl, TraitItem, TraitRef, TypeAnnot, TypeArrayLength,
    TypeDecl, TypeDeclBody, TypeDeclVariant, TypeDeclVariantPayload, TypeKind, TypeLiteral,
    TypeRecordField, TypeTupleElement, TypeUnionVariant, UnaryOp, UseDecl, VariantPayload,
    Visibility, WherePredicate,
};

/// The versioned canonical profile used by the parser.
pub fn canonical_profile() -> CanonicalProfileAdapter {
    CanonicalProfileAdapter::for_consumer(CanonicalProfileConsumer::Parser)
}

/// A compact representation of a parse result.
///
/// Holds the tokens, diagnostics, AST, and streaming statistics.
///
/// # Examples
///
/// ```
/// # use reml_syntax::parser::{ParserDriver, ParserOptions};
/// let source = "fn answer() = 42";
/// let (parsed, _legacy) = ParserDriver::parse_with_options(source, ParserOptions::default());
/// assert!(!parsed.tokens.is_empty());
/// ```
#[derive(Debug, Default)]
pub struct ParsedModule {
    /// Tokens produced by the lexer.
    pub tokens: Vec<Token>,
    pub(crate) interpolation_tokens: Vec<Token>,
    /// Diagnostics collected during parsing.
    pub diagnostics: Vec<FrontendDiagnostic>,
    /// Whether the parser recovered from an error.
    pub recovered: bool,
    /// The AST produced by a successful parse.
    pub ast: Option<Module>,
    /// Packrat cache statistics.
    pub packrat_stats: PackratStats,
    /// Snapshot of the packrat cache.
    pub packrat_snapshot: PackratSnapshot,
    /// Metrics for the streaming parse.
    pub stream_metrics: StreamMetrics,
    /// Span trace.
    pub span_trace: Vec<TraceFrame>,
    /// Contents of the packrat cache.
    pub packrat_cache: Option<Vec<PackratCacheEntry>>,
    /// Streaming flow state.
    pub stream_flow_state: Option<StreamFlowState>,
    /// Trace events collected during parsing.
    pub trace_events: Vec<ParserTraceEvent>,
    /// PMW-1 syntax index that preserves paths and member separators losslessly.
    pub path_syntax: Vec<path_syntax::PathSyntaxNode>,
    /// Syntax index that connects reader-only compatibility spellings outside paths to the shared registry.
    pub compatibility_syntax: Vec<CompatibilitySyntaxOccurrence>,
}

impl<T> ParseResult<T> {
    /// 文字列補間の内側にあり、通常のトークン列には含まれない参照候補。
    pub fn interpolation_tokens(&self) -> &[Token] {
        &self.interpolation_tokens
    }
}

impl ParsedModule {
    /// Renders the AST as a string.
    pub fn ast_render(&self) -> Option<String> {
        self.ast.as_ref().map(Module::render)
    }
}

/// A trace event recorded during parsing.
#[derive(Debug, Clone, Serialize)]
pub struct ParserTraceEvent {
    /// Event identifier.
    pub trace_id: SmolStr,
    /// Event kind.
    #[serde(rename = "event_kind")]
    pub kind: ParserTraceEventKind,
    /// Source span of the event.
    pub span: Span,
    /// An optional label.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// Compatibility trait that exposes a cut API for Chumsky parsers.
trait CutParserExt<O>: chumsky::Parser<TokenKind, O, Error = Simple<TokenKind>> + Sized {
    /// Provides cut as a no-op for API compatibility.
    fn cut(self) -> Self {
        self
    }
}

impl<O, P> CutParserExt<O> for P where
    P: chumsky::Parser<TokenKind, O, Error = Simple<TokenKind>> + Sized
{
}

/// Kind of parser trace event.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ParserTraceEventKind {
    /// Accepted a module header.
    ModuleHeaderAccepted,
    /// Accepted a `use` declaration.
    UseDeclAccepted,
    /// Started tracing an expression.
    ExprEnter,
    /// Finished tracing an expression.
    ExprLeave,
    /// Entered an effect block.
    EffectEnter,
    /// Exited an effect block.
    EffectExit,
    /// Accepted a handler.
    HandlerAccepted,
    /// Resumed an operation.
    OperationResume,
}

/// Options that control parser behavior.
///
/// # Examples
///
/// ```
/// # use reml_syntax::parser::ParserOptions;
/// let options = ParserOptions::default();
/// let _ = options;
/// ```
#[derive(Clone, Debug)]
pub struct ParserOptions {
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
    /// Remlソースの構文エラーで解析を継続するか。
    pub syntax_recovery: SyntaxRecoveryMode,
    /// 診断の保持数と構文回復の実行回数の上限。
    pub syntax_limits: SyntaxRecoveryLimits,
    /// Unknown profile name supplied by RunConfig. The parser reports it and rejects the configuration.
    pub canonical_syntax_profile_error: Option<String>,
}

impl Default for ParserOptions {
    fn default() -> Self {
        Self {
            streaming: StreamingStateConfig::default(),
            merge_parse_expected: true,
            streaming_enabled: false,
            stream_flow: None,
            lex_identifier_profile: IdentifierProfile::Unicode,
            lex_identifier_locale: None,
            allow_top_level_expr: false,
            syntax_recovery: SyntaxRecoveryMode::default(),
            syntax_limits: SyntaxRecoveryLimits::default(),
            canonical_syntax_profile_error: None,
        }
    }
}

impl ParserOptions {
    /// Derives parser options from the run configuration.
    pub fn from_run_config(run_config: &RunConfig) -> Self {
        let canonical_syntax_profile_error = canonical_syntax_profile_from_run_config(run_config);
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
            syntax_recovery: SyntaxRecoveryMode::from_run_config(run_config),
            syntax_limits: SyntaxRecoveryLimits::from_run_config(run_config),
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

fn canonical_syntax_profile_from_run_config(run_config: &RunConfig) -> Option<String> {
    option_extensions::canonical_syntax_profile(run_config.extension("canonical_language"))
}

/// Reads the identifier profile from the RunConfig lex extension.
fn lex_identifier_profile_from_run_config(run_config: &RunConfig) -> IdentifierProfile {
    option_extensions::identifier_profile(run_config.extension("lex"))
}

/// Reads the locale from the RunConfig lex extension.
fn lex_identifier_locale_from_run_config(run_config: &RunConfig) -> Option<LocaleId> {
    option_extensions::identifier_locale(run_config.extension("lex"))
}

/// Drives parsing for the Rust frontend.
///
/// # Examples
///
/// ```
/// # use reml_syntax::parser::ParserDriver;
/// let source = "fn answer() = 42";
/// let result = ParserDriver::parse(source);
/// assert!(result.value.is_some());
/// ```
pub struct ParserDriver;

impl ParserDriver {
    /// Parses the source using the default configuration.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::parser::ParserDriver;
    /// let source = "fn answer() = 42";
    /// let result = ParserDriver::parse(source);
    /// assert!(result.value.is_some());
    /// ```
    pub fn parse(source: &str) -> ParseResult<Module> {
        let run_config = RunConfig::default();
        let options = ParserOptions::from_run_config(&run_config);
        Self::parse_with_options_and_run_config(source, options, run_config)
    }

    /// Parses the source with the given streaming configuration.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::parser::ParserDriver;
    /// let source = "fn answer() = 42";
    /// let parsed = ParserDriver::parse_with_config(source, Default::default());
    /// assert!(parsed.ast.is_some());
    /// ```
    pub fn parse_with_config(source: &str, config: StreamingStateConfig) -> ParsedModule {
        let options = ParserOptions {
            streaming: config,
            merge_parse_expected: true,
            streaming_enabled: false,
            ..ParserOptions::default()
        };
        let (parsed, _) = Self::parse_with_options(source, options);
        parsed
    }

    /// Parses the source with the given options and run configuration.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::parser::{ParserDriver, ParserOptions, RunConfig};
    /// let source = "fn answer() = 42";
    /// let run_config = RunConfig::default();
    /// let options = ParserOptions::from_run_config(&run_config);
    /// let result = ParserDriver::parse_with_options_and_run_config(source, options, run_config);
    /// assert!(result.value.is_some());
    /// ```
    pub fn parse_with_options_and_run_config(
        source: &str,
        options: ParserOptions,
        run_config: RunConfig,
    ) -> ParseResult<Module> {
        Self::parse_configured(source, options, run_config, TypeSyntaxVersion::Grouped)
    }

    /// 配布成果物の宣言は、保存時の型文法で読み取る。
    pub fn parse_with_type_syntax(
        source: &str,
        type_syntax: TypeSyntaxVersion,
    ) -> ParseResult<Module> {
        let run_config = RunConfig::default();
        let options = ParserOptions::from_run_config(&run_config);
        Self::parse_configured(source, options, run_config, type_syntax)
    }

    fn parse_configured(
        source: &str,
        options: ParserOptions,
        run_config: RunConfig,
        type_syntax: TypeSyntaxVersion,
    ) -> ParseResult<Module> {
        let syntax_recovery = options.syntax_recovery;
        let syntax_limits = options.syntax_limits;
        let (parsed, legacy_error) =
            Self::parse_with_type_syntax_options(source, options, type_syntax);
        let _reply = build_parser_reply(source, &parsed, legacy_error.as_ref());
        parse_result_from_module(
            parsed,
            run_config,
            legacy_error,
            syntax_recovery,
            syntax_limits,
        )
    }

    /// Parses the source with the given options and returns the module and any legacy error.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::parser::{ParserDriver, ParserOptions};
    /// let source = "fn answer() = 42";
    /// let (parsed, _legacy) = ParserDriver::parse_with_options(source, ParserOptions::default());
    /// assert!(parsed.ast.is_some());
    /// ```
    pub fn parse_with_options(
        source: &str,
        options: ParserOptions,
    ) -> (ParsedModule, Option<ParseError>) {
        Self::parse_with_type_syntax_options(source, options, TypeSyntaxVersion::Grouped)
    }

    fn parse_with_type_syntax_options(
        source: &str,
        options: ParserOptions,
        type_syntax: TypeSyntaxVersion,
    ) -> (ParsedModule, Option<ParseError>) {
        let fail_fast = options.syntax_recovery == SyntaxRecoveryMode::FailFast;
        let lexer_options = LexerOptions {
            identifier_profile: options.lex_identifier_profile,
            identifier_locale: options.lex_identifier_locale.clone(),
        };
        let LexOutput {
            tokens,
            errors,
            warnings,
        } = if fail_fast {
            lex_source_until_error(source, lexer_options)
        } else {
            lex_source_with_options(source, lexer_options)
        };
        let path_syntax = path_syntax::index_path_syntax(&tokens, source);
        let streaming_state = StreamingState::new(options.streaming.clone());
        let stream_flow_state = options.stream_flow.clone();
        let streaming_enabled = options.streaming_enabled
            || stream_flow_state
                .as_ref()
                .map(|state| state.enabled())
                .unwrap_or(false);

        let mut diagnostics = initial_diagnostics::initialize(
            options.merge_parse_expected,
            options.canonical_syntax_profile_error.as_deref(),
            errors,
            warnings,
            &tokens,
        );
        let mut interpolation_tokens = Vec::new();
        let ParsedTokens {
            mut ast,
            parse_errors,
            mut legacy_error,
            trace_events,
            parser_diagnostics,
            recovered,
        } = parse_tokens(
            &tokens,
            source,
            &streaming_state,
            &mut interpolation_tokens,
            &options,
            diagnostics.as_slice(),
            type_syntax,
        );
        let parse_errors_empty = parse_errors.is_empty();
        let mut streaming_recover =
            StreamingRecoverController::new(streaming_enabled && !fail_fast);
        streaming_recover.record_checkpoint(
            parse_errors,
            stream_flow_state.as_ref(),
            &mut diagnostics,
        );

        let (packrat_cache, span_trace, stream_metrics, packrat_snapshot) =
            stream_observation::capture(&streaming_state);
        let recovered =
            recovered || streaming_recover.recovered() || (ast.is_some() && !parse_errors_empty);

        let mut final_diagnostics =
            final_diagnostics::FinalDiagnostics::new(diagnostics, parser_diagnostics);
        let compatibility_syntax = final_diagnostics.append_compatibility(
            &tokens,
            source,
            ast.as_ref(),
            &path_syntax,
            parse_errors_empty,
        );
        final_diagnostics.append_span_trace(&span_trace);
        final_diagnostics.append_module_diagnostics(ast.as_ref(), options.allow_top_level_expr);
        let mut diagnostics = final_diagnostics.into_vec();
        if fail_fast && syntax_recovery::retain_first_error(&mut diagnostics) {
            ast = None;
            legacy_error = legacy_error.filter(|error| {
                diagnostics.iter().any(|diagnostic| {
                    diagnostic.severity_or_default() == crate::diagnostic::DiagnosticSeverity::Error
                        && diagnostic.primary_span() == Some(error.at)
                })
            });
        }
        if options.syntax_limits.finish_diagnostics(&mut diagnostics) {
            ast = None;
        }

        (
            ParsedModule {
                tokens,
                interpolation_tokens,
                diagnostics,
                recovered,
                ast,
                packrat_stats: stream_metrics.packrat,
                packrat_snapshot,
                stream_metrics,
                span_trace,
                packrat_cache,
                stream_flow_state,
                trace_events,
                path_syntax,
                compatibility_syntax,
            },
            legacy_error,
        )
    }
}

/// Formatted details of a Chumsky error.
#[derive(Clone)]
struct FormattedSimpleError {
    message: String,
    summary: ExpectedTokensSummary,
    inserted_delimiter: Option<&'static str>,
}

struct ParsedTokens {
    ast: Option<Module>,
    parse_errors: Vec<(Option<Span>, FormattedSimpleError)>,
    legacy_error: Option<ParseError>,
    trace_events: Vec<ParserTraceEvent>,
    parser_diagnostics: Vec<FrontendDiagnostic>,
    recovered: bool,
}

/// Parses the tokens and produces the AST and diagnostics.
fn parse_tokens(
    tokens: &[Token],
    source: &str,
    streaming_state: &StreamingState,
    interpolation_tokens: &mut Vec<Token>,
    options: &ParserOptions,
    diagnostics: &[FrontendDiagnostic],
    type_syntax: TypeSyntaxVersion,
) -> ParsedTokens {
    let prefix = parse_top_level_prefix(tokens);
    let mut token_pairs = input_token_pairs(tokens, prefix.consumed, source);
    let end = source.len();
    let statement_line_starts = token_driver::statement_line_starts(tokens, source);
    let concurrency_syntax =
        ConcurrencySyntax::classify(&mut token_pairs, source, &statement_line_starts);
    let assignment_prefixes =
        expr_assignment::assignment_prefixes(&token_pairs, &statement_line_starts);
    let arrow_lambda_starts = expr_lambdas::arrow_lambda_starts(&token_pairs);
    let bounded = options.syntax_recovery == SyntaxRecoveryMode::Collect
        && options.syntax_limits.is_configured();
    let syntax_recovery = if bounded {
        SyntaxRecoveryMode::FailFast
    } else {
        options.syntax_recovery
    };
    let parser = module_parser(
        source,
        streaming_state,
        &statement_line_starts,
        &assignment_prefixes,
        &arrow_lambda_starts,
        &concurrency_syntax,
        syntax_recovery,
        type_syntax,
    );
    let bounded_syntax::GrammarResult {
        mut ast,
        errors,
        cutoff,
        recovered,
    } = if bounded {
        bounded_syntax::parse(
            parser,
            token_pairs,
            tokens,
            diagnostics,
            options.syntax_limits,
            end,
        )
    } else {
        let (ast, errors) =
            parser.parse_recovery(Stream::from_iter(end..end, token_pairs.into_iter()));
        bounded_syntax::GrammarResult {
            ast,
            errors,
            cutoff: None,
            recovered: false,
        }
    };
    let (mapped_errors, legacy_error) = map_parse_errors(errors, streaming_state, tokens);
    if let Some(module) = ast.as_mut() {
        module.inserted_delimiters = mapped_errors
            .iter()
            .filter_map(|(span, error)| {
                Some(ast::InsertedDelimiter {
                    span: (*span)?,
                    text: error.inserted_delimiter?,
                })
            })
            .collect();
    }
    let mut parser_diagnostics = normalize_module(
        &mut ast,
        &prefix.header,
        &prefix.uses,
        source,
        tokens,
        interpolation_tokens,
        syntax_recovery,
    );
    parser_diagnostics.extend(concurrency_syntax.retired_diagnostics());
    parser_diagnostics.extend(cutoff.map(syntax_recovery::SyntaxCutoff::diagnostic));
    let trace_events = module_trace_events(prefix.events, ast.as_ref());
    ParsedTokens {
        ast,
        parse_errors: mapped_errors,
        legacy_error,
        trace_events,
        parser_diagnostics,
        recovered,
    }
}

#[derive(Clone)]
enum InterpolationSegmentDraft {
    Text(String),
    Expr { source: String, offset: usize },
}

/// Converts a Chumsky range to a source span.
fn convert_range(range: Range<usize>) -> Span {
    Span::new(range.start as u32, range.end as u32)
}

/// Converts a Unicode error to the common parse error format.
///
/// # Examples
///
/// ```
/// # use reml_syntax::parser::unicode_error_to_parse_error;
/// # use reml_text_core::UnicodeError;
/// # use reml_syntax::span::Span;
/// let error = UnicodeError::invalid_utf8(1);
/// let parse_error = unicode_error_to_parse_error(Span::new(0, 1), &error, "lex");
/// assert!(!parse_error.context.is_empty());
/// ```
pub fn unicode_error_to_parse_error(
    span: Span,
    unicode_error: &UnicodeError,
    phase: &str,
) -> ParseError {
    let mut error = ParseError::new(span, Vec::new());
    error.notes.push(unicode_error.message().to_string());
    error
        .context
        .push(format!("unicode.{:?}", unicode_error.kind()).to_lowercase());
    error.unicode = Some(UnicodeDetail::from_error(unicode_error).with_phase(phase.to_string()));
    error
}

/// Builds the parser for an entire module.
fn module_parser<'src>(
    source: &'src str,
    streaming_state: &StreamingState,
    statement_line_starts: &'src [usize],
    assignment_prefixes: &'src [usize],
    arrow_lambda_starts: &'src [usize],
    concurrency_syntax: &'src ConcurrencySyntax,
    syntax_recovery: SyntaxRecoveryMode,
    type_syntax: TypeSyntaxVersion,
) -> impl chumsky::Parser<TokenKind, Module, Error = Simple<TokenKind>> + Clone + 'src {
    let streaming_state_success = streaming_state.clone();

    let ident = identifiers::build_ident(source);

    let lower_ident = identifiers::build_lower_ident(source);

    let upper_ident = identifiers::build_upper_ident(source);

    let context_keyword = |keyword: &'static str, token: TokenKind| {
        identifiers::build_context_keyword(lower_ident, keyword, token)
    };
    let operation_keyword = context_keyword("operation", TokenKind::KeywordOperation);
    let pattern_keyword = context_keyword("pattern", TokenKind::KeywordPattern);

    let int_literal = scalar_literals::build_int_literal(source);

    let dot = token_driver::name_dot(source, statement_line_starts);
    let separator = choice((
        dot.to(()),
        just(TokenKind::ColonColon).to(()),
    ));

    let thread_operation_keyword_ident = identifiers::build_thread_operation_keyword_ident;

    let effect_segment = identifiers::build_effect_segment(source, ident);

    let qualified_tail_ident = identifiers::build_qualified_tail_ident(ident);

    let qualified_ident = name_paths::build_qualified_ident(ident, separator, qualified_tail_ident);

    let effect_ident = name_paths::build_effect_ident(effect_segment, separator);

    let qualified_name = name_paths::build_qualified_name(ident, separator, qualified_tail_ident);

    let dotted_ident = name_paths::build_dotted_ident(ident, qualified_tail_ident);

    let module_path_segment = module_paths::build_module_path_segment(source);

    let module_path_root = module_paths::build_module_path_root(module_path_segment);

    let module_path_super = module_paths::build_module_path_super();

    let module_path_self = module_paths::build_module_path_self();

    let module_path_head_ident = module_paths::build_module_path_head_ident(source);

    let module_path_head = module_paths::build_module_path_head(
        module_path_self,
        module_path_super,
        module_path_head_ident,
    );

    let module_path_relative =
        module_paths::build_module_path_relative(module_path_head, module_path_segment);

    let module_path = choice((module_path_root, module_path_relative));

    let mut type_parser = Recursive::declare();
    let mut lambda_return_type = Recursive::declare();

    let type_parser_for_expr = type_parser.clone();
    let type_for_lambda_return = lambda_return_type.clone();
    let constructor_name = pattern_grammar::build_constructor_name(ident, qualified_tail_ident);
    let pattern = pattern_grammar::build_pattern(source, ident, constructor_name);

    let pattern_for_expr = pattern.clone();
    let pattern_for_block = pattern.clone();
    // Lambda parameters exclude or-patterns because the pattern's `|` conflicts with the closing delimiter.
    // For example, in `|_| (|x| x)` and `|(a, b)| a + b`, the closing `|` ends the parameter list.
    let pattern_for_lambda_param = pattern_grammar::build_lambda_parameter_pattern(ident);

    let ident_for_expr = ident;
    let expr = recursive(move |expr| {
        let attr_list =
            attribute_grammar::build_attribute_list(expr.clone(), ident_for_expr, syntax_recovery);
        let ident_expr = expr_primitives::build_identifier_expression(ident_for_expr);

        let bool_literal = scalar_literals::build_bool_literal();
        let float_literal = scalar_literals::build_float_literal(source);

        let string_literal = scalar_literals::build_string_literal(source);
        let c_string_literal = scalar_literals::build_c_string_literal(source);

        let char_literal = scalar_literals::build_char_literal(source);

        let fixity_literal = scalar_literals::build_fixity_literal();

        let unit_literal = scalar_literals::build_unit_literal();

        let paren_or_tuple = expr_primitives::build_parenthesized_or_tuple(&expr, syntax_recovery);

        let repeat_length = type_grammar::build_length(
            source,
            ident_for_expr,
            qualified_ident,
            &type_parser_for_expr,
        );
        let array_literal =
            expr_collections::build_array_literal(&expr, &pattern_for_expr, &repeat_length);

        let record_literal_fields = expr_collections::build_record_fields(source, &expr, ident);

        let record_literal = expr_collections::build_record_literal(&record_literal_fields);
        let record_update_fields = expr_collections::build_record_update_fields(&expr, ident);

        let typed_record_literal = expr_collections::build_typed_record_literal(
            upper_ident,
            &record_literal_fields,
            statement_line_starts,
        );

        let qualified_record_name = ident_for_expr
            .then_ignore(dot)
            .then(
                qualified_tail_ident
                    .then_ignore(dot)
                    .repeated(),
            )
            .then(upper_ident)
            .map(|((first, mut qualifiers), name)| {
                qualifiers.push(name);
                name_paths::merge_dotted_ident(first, qualifiers)
            });
        let contextual_variant = name_paths::build_contextual_variant(ident);
        let qualified_record_literal = expr_collections::build_typed_record_literal(
            contextual_variant.or(qualified_record_name),
            &record_literal_fields,
            statement_line_starts,
        );

        let set_literal = expr_collections::build_set_literal(&expr);

        // PMW-1 defines canonical owner syntax in the grammar and keeps the lossless
        // owner and separator structure in `ParseResult::path_syntax`. Until the PMW-2
        // resolver migration, the expression AST folds the entire source form into one `Ident` for compatibility.
        let type_owner_selection =
            expr_owners::build_type_owner_selection(&type_parser_for_expr, ident_for_expr);
        let witness_owner_selection = expr_owners::build_witness_owner_selection(
            lower_ident,
            &type_parser_for_expr,
            ident_for_expr,
        );

        let lambda_param =
            expr_lambdas::build_lambda_parameter(&pattern_for_lambda_param, &type_parser_for_expr);
        let lambda_params = expr_lambdas::build_lambda_parameters(&lambda_param);
        let local_param = declaration_parameters::build_parameter(
            &pattern_for_lambda_param,
            &type_parser_for_expr,
            &expr,
        );
        let local_params = declaration_parameters::build_parameters(&local_param);

        let assign_target = expr_assignment::build_assignment_place(
            source,
            ident_for_expr,
            separator,
            &expr,
            statement_line_starts,
            assignment_prefixes,
            syntax_recovery,
        );

        let string_literal_value = expr_primitives::build_string_value(source);

        let asm_expr = expr_asm::build_asm(source, lower_ident, &type_parser_for_expr, &expr);
        let retired_asm_expr = expr_asm::build_retired_asm(lower_ident);

        let llvm_ir_expr = expr_llvm_ir::build_llvm_ir(
            lower_ident,
            string_literal_value,
            &type_parser_for_expr,
            &expr,
        );

        let stmt = build_stmt_parser(
            expr.clone(),
            pattern_for_expr.clone(),
            lower_ident,
            local_params,
            type_parser_for_expr.clone(),
            assign_target.clone(),
            statement_line_starts,
        )
        .boxed();

        let raw_block = expr_blocks::build_raw_block(&stmt, source);

        let block_expr = expr_blocks::build_block_expr(&attr_list, &raw_block);
        let comptime_expr = just(TokenKind::KeywordComptime)
            .ignore_then(raw_block)
            .map_with_span(|(statements, _), span: Range<usize>| {
                let mut block = Expr::block(statements, range_to_span(span));
                if let ExprKind::Block { comptime, .. } = &mut block.kind {
                    *comptime = true;
                }
                block
            })
            .boxed();

        let unsafe_expr = expr_blocks::build_unsafe_expr(&attr_list, &block_expr);

        let effect_block_expr =
            expr_effect_blocks::build_effect_expr(source, ident, &block_expr, &expr);

        let match_expr =
            expr_match::build_match(lower_ident, &pattern_for_expr, &expr, syntax_recovery);

        let continue_expr = expr_jumps::build_continue_expr();

        let break_expr = expr_jumps::build_break_expr(&expr, statement_line_starts);

        let return_expr = expr_jumps::build_return_expr(&expr, statement_line_starts);

        let loop_expr = expr_jumps::build_loop_expr(&expr);

        let handle_expr = expr_handlers::build_handle_expr(
            ident_for_expr,
            operation_keyword,
            &pattern_for_expr,
            &type_parser_for_expr,
            &expr,
            &attr_list,
            &block_expr,
        );

        let lambda_body_expr = choice((block_expr.clone(), expr.clone())).boxed();

        let fn_lambda_body = choice((
            function_bodies::build_function_body(&lambda_body_expr, &block_expr),
            expr_lambdas::retired_lambda_arrow().ignore_then(lambda_body_expr.clone()),
        ))
        .boxed();
        let fn_lambda_expr =
            expr_lambdas::build_fn_lambda(&lambda_params, &type_for_lambda_return, &fn_lambda_body);
        let retired_bar_lambda_expr =
            expr_lambdas::build_retired_bar_lambda(&pattern_for_lambda_param, &lambda_body_expr);
        let arrow_lambda_expr = expr_lambdas::build_arrow_lambda(
            &pattern_for_lambda_param,
            &lambda_param,
            &type_for_lambda_return,
            &lambda_body_expr,
            source,
            arrow_lambda_starts,
        );
        let test_parser_expr = expr_test_parser::build_test_parser(source, lower_ident, &expr);

        let special_atoms = choice((
            arrow_lambda_expr,
            asm_expr,
            retired_asm_expr,
            llvm_ir_expr,
            test_parser_expr,
            type_owner_selection,
            witness_owner_selection,
        ))
        .boxed();

        let scope_expr =
            expr_concurrency::build_scope(lower_ident, &block_expr, &expr).boxed();
        let race_expr =
            expr_concurrency::build_race(concurrency_syntax, &pattern_for_expr, &expr).boxed();

        let control_atoms = choice((
            scope_expr,
            race_expr,
            block_expr.clone(),
            comptime_expr,
            effect_block_expr,
            match_expr,
            handle_expr,
            retired_bar_lambda_expr,
            fn_lambda_expr,
        ))
        .boxed();

        let value_atoms = choice((
            int_literal,
            float_literal,
            bool_literal,
            string_literal,
            c_string_literal,
            char_literal,
            fixity_literal,
            array_literal,
            typed_record_literal,
            record_literal,
            set_literal,
            unit_literal,
            paren_or_tuple,
            contextual_variant.map(Expr::identifier),
            ident_expr,
        ))
        .boxed();

        let atom = choice((special_atoms, control_atoms, value_atoms)).boxed();
        // ヘッダーは後置式まで解析し、`as` を型変換に取り込まず束縛名へつなぐ。
        let grouped_with_call = expr_postfix::build_postfix_with_record_update(
            source,
            ident_for_expr,
            &expr,
            &qualified_record_literal.clone().or(atom.clone()).boxed(),
            &record_update_fields,
            statement_line_starts,
        );
        let grouped_with_expr =
            expr_postfix::build_grouped_with(lower_ident, &grouped_with_call, &block_expr);
        let atom = grouped_with_expr.or(atom).boxed();

        let match_arm_start =
            expr_match::build_match_arm_start(lower_ident, &pattern_for_expr, statement_line_starts)
                .boxed();
        let build_pipe_expr = |atom| {
            let call = expr_postfix::build_postfix_with_record_update(
                source,
                ident_for_expr,
                &expr,
                &atom,
                &record_update_fields,
                statement_line_starts,
            );
            let unary = expr_unary::build_unary(&call);
            let cast_target =
                expr_cast::build_cast_target(source, upper_ident, separator, qualified_tail_ident);
            let operand =
                expr_cast::build_power_operand(&unary, cast_target, statement_line_starts);
            expr_precedence::build_precedence(
                &operand,
                &match_arm_start,
                statement_line_starts,
                &concurrency_syntax.bar_boundaries,
            )
                .boxed()
        };
        // 修飾名の直後の波括弧が本体にも見えるときは、ヘッダからやり直す。
        let header_without_qualified_record = build_pipe_expr(atom.clone());
        let pipe_expr = build_pipe_expr(qualified_record_literal.or(atom).boxed());
        let if_expr = expr_if::build_if_expr(
            &expr,
            &block_expr,
            &header_without_qualified_record,
            &pattern_for_expr,
        );
        let loop_body = expr_loops::build_delimited_body(
            &expr,
            &block_expr,
            &assign_target,
            statement_line_starts,
        );
        let while_expr = choice((
            expr_loops::build_while_let_expr(&pattern_for_expr, &expr, &loop_body).boxed(),
            expr_loops::build_while_let_expr(
                &pattern_for_expr,
                &header_without_qualified_record,
                &loop_body,
            )
            .boxed(),
            expr_loops::build_while_expr(source, &expr, &expr, &loop_body).boxed(),
            expr_loops::build_while_expr(
                source,
                &expr,
                &header_without_qualified_record,
                &loop_body,
            )
            .boxed(),
        ))
        .boxed();
        let for_expr = choice((
            expr_loops::build_for_expr(&pattern_for_expr, &expr, &loop_body),
            expr_loops::build_for_expr(
                &pattern_for_expr,
                &header_without_qualified_record,
                &loop_body,
            ),
        ))
        .boxed();

        let perform_expr = expr_perform::build_perform(effect_ident, &expr);

        let invalid_assignment = expr_assignment::recover_assignment_in_expression(
            assign_target,
            &expr,
            statement_line_starts,
        );

        choice((
            if_expr,
            while_expr,
            for_expr,
            loop_expr,
            break_expr,
            continue_expr,
            return_expr,
            perform_expr,
            invalid_assignment,
            block_expr,
            unsafe_expr,
            pipe_expr,
        ))
        .boxed()
    });

    let type_parser_definition = type_grammar::build_type_with_boundary(
        source,
        ident,
        lower_ident,
        qualified_ident,
        &expr,
        None,
        type_grammar::TypeBoundary::General,
        type_syntax,
    );
    type_parser.define(type_parser_definition);
    lambda_return_type.define(type_grammar::build_type_with_boundary(
        source,
        ident,
        lower_ident,
        qualified_ident,
        &expr,
        Some(type_parser.clone()),
        type_grammar::TypeBoundary::FunctionBody,
        type_syntax,
    ));

    let attr_list = attribute_grammar::build_attribute_list(expr.clone(), ident, syntax_recovery);
    let visibility = declaration_leaves::build_visibility();

    let receiver = declaration_leaves::build_borrowed_receiver(source).map(|(pattern, mutable)| {
        let annotation = declaration_leaves::receiver_annotation(&pattern, mutable);
        ((pattern, Some(annotation)), None)
    });
    let ordinary_param =
        declaration_parameters::build_parameter(&pattern_for_block, &type_parser, &expr);
    let param = receiver.or(ordinary_param);
    let active_pattern_params = declaration_parameters::build_parameters(&param);
    let params = declaration_parameters::build_named_parameters(
        &param,
        ident,
        lower_ident,
        &type_parser,
        &expr,
    );
    let params_with_varargs = declaration_parameters::build_params_with_varargs(&params);
    let extern_params = declaration_parameters::build_extern_parameters(&param);

    let generic_param = declaration_generics::build_generic_parameter(ident, &type_parser);
    let generic_params = declaration_generics::build_generic_parameters(generic_param);
    let parse_generics = declaration_generics::build_generics(&generic_params);
    let parse_function_generics = declaration_generics::build_function_generics(&generic_params);
    let trait_reference = declaration_generics::build_trait_reference(&type_parser);
    let bound_reference = choice((
        declaration_generics::build_trait_reference_before_body(qualified_ident, &type_parser),
        trait_reference.clone(),
    ));
    let type_bound = declaration_generics::build_type_bound(&type_parser, &bound_reference);
    let where_clause = declaration_generics::build_where_clause(&type_bound);

    let effect_annotation = declaration_leaves::build_effect_annotation(ident);

    let unsafe_flag = declaration_leaves::build_unsafe_flag();

    let fn_prefix =
        declaration_signatures::build_function_prefix(unsafe_flag, qualified_name);
    let fn_signature = declaration_signatures::build_function_signature(
        fn_prefix,
        &parse_function_generics,
        &params_with_varargs,
        &type_parser,
        &effect_annotation,
        &where_clause,
    );
    let receiver_type = declaration_signatures::build_receiver_type(dotted_ident, &type_parser);
    let method_prefix = declaration_signatures::build_method_prefix(
        unsafe_flag,
        receiver_type,
        separator,
        ident,
    );
    let method_signature = declaration_signatures::build_method_signature(
        method_prefix,
        &parse_function_generics,
        &params_with_varargs,
        &type_parser,
        &effect_annotation,
        &where_clause,
    );
    let extern_prefix =
        declaration_signatures::build_function_prefix(unsafe_flag, qualified_name);
    let extern_fn_signature = declaration_signatures::build_function_signature(
        extern_prefix,
        &parse_function_generics,
        &extern_params,
        &type_parser,
        &effect_annotation,
        &where_clause,
    );

    let abi_literal = extern_declarations::build_abi_literal(source);

    let let_decl_raw = build_let_decl_parser(
        pattern.clone(),
        lower_ident,
        params.clone(),
        type_parser.clone(),
        expr.clone(),
    );
    let let_decl =
        value_declarations::build_visible_declaration(&attr_list, &visibility, &let_decl_raw);

    let var_decl_raw = build_var_decl_parser(pattern.clone(), type_parser.clone(), expr.clone());
    let var_decl = value_declarations::build_attributed_declaration(&attr_list, &var_decl_raw);

    let const_decl_raw =
        value_declarations::build_const_declaration(qualified_ident, &type_parser, &expr);
    let const_decl =
        value_declarations::build_visible_declaration(&attr_list, &visibility, &const_decl_raw);
    let comptime_decl_raw =
        value_declarations::build_comptime_declaration(ident, &type_parser, &expr);
    let comptime_decl =
        value_declarations::build_visible_declaration(&attr_list, &visibility, &comptime_decl_raw);

    let type_decl_name = type_declarations::build_type_declaration_name(ident, &parse_generics);
    let type_decl = type_declarations::build_type_declarations(
        ident,
        &type_decl_name,
        &type_parser,
        &expr,
        &visibility,
        &attr_list,
    );

    let (struct_decl, enum_decl) = nominal_declarations::build_nominal_declarations(
        ident,
        &type_decl_name,
        &type_parser,
        &expr,
        &visibility,
        &attr_list,
    );

    let assign_target = expr_assignment::build_assignment_place(
        source,
        ident,
        separator,
        &expr,
        statement_line_starts,
        assignment_prefixes,
        syntax_recovery,
    );
    let block_body_parser = function_bodies::build_block_body(
        source,
        statement_line_starts,
        assign_target,
        &expr,
        &pattern_for_block,
        lower_ident,
        &params,
        &type_parser,
    );
    let fn_body = function_bodies::build_function_body(&expr, &block_body_parser);

    let test_display_name = test_declarations::build_test_display_name(source);
    let test_decl = test_declarations::build_test_declaration(
        &attr_list,
        &visibility,
        lower_ident,
        test_display_name,
        &block_body_parser,
    );

    let streaming_state_success_fn = streaming_state_success.clone();
    let streaming_state_success_method = streaming_state_success.clone();

    let fn_core = function_declarations::build_function_core(
        &visibility,
        &fn_signature,
        &fn_body,
        streaming_state_success_fn,
    );
    let function = function_declarations::build_attributed_function(&attr_list, &fn_core);
    let fn_decl_raw = function_declarations::build_function_declaration(&visibility, &fn_signature);
    let fn_decl = value_declarations::build_attributed_declaration(&attr_list, &fn_decl_raw);
    let method_core = function_declarations::build_method_core(
        &visibility,
        &method_signature,
        fn_body,
        streaming_state_success_method,
    );
    let method_decl = function_declarations::build_attributed_method(&attr_list, &method_core);

    let active_pattern_head =
        active_pattern_declarations::build_active_pattern_head(pattern_keyword, ident);
    let active_pattern_decl = active_pattern_declarations::build_active_pattern_declaration(
        &attr_list,
        &visibility,
        active_pattern_head,
        &active_pattern_params,
        &expr,
    );

    let extern_fn_decl =
        extern_declarations::build_extern_item(&attr_list, &visibility, &extern_fn_signature);
    let extern_block = extern_declarations::build_extern_block(&extern_fn_decl);
    let extern_decl_raw = extern_declarations::build_extern_declaration(
        &visibility,
        abi_literal,
        &extern_block,
        &extern_fn_decl,
    );
    let extern_decl =
        value_declarations::build_attributed_declaration(&attr_list, &extern_decl_raw);

    let trait_item_body = trait_declarations::build_trait_item_body(&expr, &block_body_parser);
    let trait_function_item =
        trait_declarations::build_trait_function_item(&attr_list, &fn_signature, &trait_item_body);
    let trait_associated_const_raw =
        trait_declarations::build_trait_const_raw(ident, &type_parser, &expr);
    let trait_associated_const =
        trait_declarations::build_trait_const(&attr_list, trait_associated_const_raw);
    let trait_assoc_bounds = trait_declarations::build_trait_associated_bounds(&trait_reference);
    let trait_assoc_default = trait_declarations::build_trait_associated_default(&type_parser);
    let trait_associated_type_raw =
        trait_declarations::build_trait_type_raw(ident, trait_assoc_bounds, trait_assoc_default);
    let trait_associated_type =
        trait_declarations::build_trait_type(&attr_list, trait_associated_type_raw);
    let trait_prop = prop_declarations::build_trait_prop(
        &attr_list,
        source,
        ident,
        &type_parser,
        &expr,
        &block_body_parser,
    );
    let trait_item = trait_declarations::build_trait_item(
        trait_prop,
        trait_associated_type,
        trait_associated_const,
        trait_function_item,
    );
    let trait_supertraits = trait_declarations::build_trait_supertraits(&trait_reference);
    let trait_decl_raw = trait_declarations::build_trait_declaration(
        &visibility,
        ident,
        &parse_generics,
        trait_supertraits,
        &where_clause,
        trait_item,
    );
    let trait_decl = value_declarations::build_attributed_declaration(&attr_list, &trait_decl_raw);

    let impl_comptime = value_declarations::build_comptime_impl_item(ident, &type_parser, &expr);
    let impl_const = const_decl
        .clone()
        .or(value_declarations::build_attributed_declaration(
            &attr_list,
            &impl_comptime,
        ));
    let impl_prop = prop_declarations::build_impl_prop(
        &attr_list,
        &visibility,
        source,
        ident,
        &type_parser,
        &expr,
        &block_body_parser,
    );
    let impl_function = impl_prop.or(function.clone()).boxed();
    let impl_item = impl_declarations::build_impl_item(
        &impl_function,
        &impl_const,
        &type_decl,
        &let_decl,
        &var_decl,
    );
    let impl_body = impl_declarations::build_impl_body(impl_item);
    let impl_nominal_args = impl_declarations::build_impl_nominal_arguments(&type_parser);
    let impl_nominal_type =
        impl_declarations::build_impl_nominal_type(qualified_ident, impl_nominal_args);
    let impl_empty_head_type =
        impl_declarations::build_impl_empty_head_type(&impl_nominal_type, &type_parser);
    let empty_impl_decl_raw =
        impl_declarations::build_empty_impl(&parse_generics, &impl_empty_head_type, &where_clause);
    let impl_decl_raw = impl_declarations::build_impl_declaration(
        &parse_generics,
        &type_parser,
        &where_clause,
        impl_body,
    );
    let impl_decl =
        impl_declarations::build_attributed_impl(&attr_list, empty_impl_decl_raw, &impl_decl_raw);

    let effect_operation_name =
        effect_declarations::build_operation_name(ident, thread_operation_keyword_ident());
    let effect_operation = effect_declarations::build_operation(
        &attr_list,
        operation_keyword,
        effect_operation_name,
        &type_parser,
    );
    let effect_body = effect_declarations::build_effect_body(effect_operation);
    let effect_decl_raw = effect_declarations::build_effect_declaration(ident, &effect_body);
    let effect_decl = effect_declarations::build_attributed_effect(&attr_list, effect_decl_raw);

    let top_level_defer = module_expressions::build_top_level_defer(&expr);
    let top_level_expr = module_expressions::build_top_level_expression(&expr);

    let module_item = recursive(move |module_item| {
        let module_block_decl_raw =
            module_blocks::build_module_block(&visibility, module_path, &module_item);
        let module_block_decl =
            module_blocks::build_attributed_module_block(&attr_list, module_block_decl_raw);

        let scope_items = choice((
            effect_decl.clone().map(ModuleItem::Effect),
            test_decl.clone().map(ModuleItem::Decl),
            module_block_decl,
        ))
        .boxed();

        let type_items = choice((
            trait_decl.clone().map(ModuleItem::Decl),
            impl_decl.clone().map(ModuleItem::Decl),
            type_decl.clone().map(ModuleItem::Decl),
            struct_decl.clone().map(ModuleItem::Decl),
            enum_decl.clone().map(ModuleItem::Decl),
        ))
        .boxed();

        let value_items = choice((
            extern_decl.clone().map(ModuleItem::Decl),
            const_decl.clone().map(ModuleItem::Decl),
            comptime_decl.clone().map(ModuleItem::Decl),
            let_decl.clone().map(ModuleItem::Decl),
            var_decl.clone().map(ModuleItem::Decl),
        ))
        .boxed();

        let named_items = choice((
            active_pattern_decl.clone().map(ModuleItem::ActivePattern),
            method_decl.clone().map(ModuleItem::Decl),
        ))
        .boxed();

        let tail_items = choice((
            function.clone().map(ModuleItem::Function),
            fn_decl.clone().map(ModuleItem::Decl),
            top_level_defer,
            top_level_expr,
        ))
        .boxed();

        choice((
            scope_items,
            type_items,
            value_items,
            named_items,
            tail_items,
        ))
    });

    module_item
        .repeated()
        .then_ignore(just(TokenKind::EndOfFile))
        .map(module_items::finish_module)
}

/// Lookahead information for a top-level header or `use` declaration.
#[derive(Default)]
struct TopLevelPrefix {
    header: Option<ModuleHeader>,
    uses: Vec<UseDecl>,
    consumed: usize,
    events: Vec<ParserTraceEvent>,
}

/// Combines two source spans.
fn span_union(left: Span, right: Span) -> Span {
    Span::new(left.start.min(right.start), left.end.max(right.end))
}

/// Converts a byte range to a source span.
fn range_to_span(span: Range<usize>) -> Span {
    Span::new(span.start as u32, span.end as u32)
}

/// Converts a source span to a byte range.
fn span_to_range(span: Span) -> Range<usize> {
    (span.start as usize)..(span.end as usize)
}

/// Applies cut within a delimited parser.
fn delimited_with_cut<P, O>(
    open: TokenKind,
    parser: P,
    close: TokenKind,
) -> impl ChumskyParser<TokenKind, O, Error = Simple<TokenKind>> + Clone
where
    P: ChumskyParser<TokenKind, O, Error = Simple<TokenKind>> + Clone,
{
    just(open)
        .ignore_then(parser.cut())
        .then_ignore(just(close).cut())
}

/// Aggregates recovery diagnostics during streaming parsing.
pub struct StreamingRecoverController {
    enabled: bool,
    pending: Option<PendingRecover>,
    limiter: Option<recover_control::StreamingRecoverLimiter>,
    recovered: bool,
}

/// Recovery information pending aggregation.
pub(crate) struct PendingRecover {
    span: Option<Span>,
    error: FormattedSimpleError,
}

#[cfg(test)]
mod driver {
    use super::*;
    use crate::diagnostic::{DiagnosticBuilder, ExpectedTokenCollector};

    struct Case {
        source: &'static str,
        expected_ast: Option<&'static str>,
        expected_messages: &'static [&'static str],
    }

    fn run_case(case: &Case) {
        let result = ParserDriver::parse(case.source);

        match (result.ast_render(), case.expected_ast) {
            (Some(actual), Some(expected)) => assert_eq!(actual, expected),
            (None, None) => {}
            (actual, expected) => panic!("AST mismatch: actual={actual:?}, expected={expected:?}"),
        }

        assert_eq!(
            result.diagnostics.len(),
            case.expected_messages.len(),
            "diagnostic count mismatch"
        );

        for (diag, expected_message) in result.diagnostics.iter().zip(case.expected_messages.iter())
        {
            assert_eq!(&diag.message, expected_message);
        }
    }

    #[test]
    fn basic_roundtrip() {
        let cases = [
            Case {
                source: "fn answer() = 42",
                expected_ast: Some("fn answer() = int(42:base10)"),
                expected_messages: &[],
            },
            Case {
                source: "fn log(x) = x\nfn log_twice(x) = log(log(x))",
                expected_ast: Some(
                    "fn log(x) = var(x)\nfn log_twice(x) = call(var(log))[call(var(log))[var(x)]]",
                ),
                expected_messages: &[],
            },
            Case {
                source: "fn add(x, y) = x + y",
                expected_ast: Some("fn add(x, y) = binary(var(x) + var(y))"),
                expected_messages: &[],
            },
            Case {
                source: "fn pow(a, b, c) = a ** b ** c",
                expected_ast: Some("fn pow(a, b, c) = binary(var(a) ** binary(var(b) ** var(c)))"),
                expected_messages: &[],
            },
            Case {
                source: "fn mix(a, b, c) = a ** b * c",
                expected_ast: Some("fn mix(a, b, c) = binary(binary(var(a) ** var(b)) * var(c))"),
                expected_messages: &[],
            },
            Case {
                source: "fn logic(a, b, c) = a || b && c",
                expected_ast: Some("fn logic(a, b, c) = binary(var(a) || binary(var(b) && var(c)))"),
                expected_messages: &[],
            },
            Case {
                source: r#"effect ConsoleLog
fn emit(msg: string) = perform ConsoleLog(msg)
fn main() = emit("leak")"#,
                expected_ast: Some(
                    "effect ConsoleLog\nfn emit(msg: string) = perform ConsoleLog var(msg)\nfn main() = call(var(emit))[str(\"leak\")]",
                ),
                expected_messages: &[],
            },
            Case {
                source: "fn missing(x = x",
                expected_ast: None,
                expected_messages: &["構文エラー: 入力を解釈できません"],
            },
        ];

        for case in cases.iter() {
            run_case(case);
        }

        let error_case = ParserDriver::parse("fn missing(x = x");
        assert_eq!(error_case.diagnostics.len(), 1);
        let diag = &error_case.diagnostics[0];
        assert_eq!(diag.message, "構文エラー: 入力を解釈できません");
        assert!(!diag.notes.is_empty());
        assert_eq!(diag.notes[0].label, "recover.expected_tokens");
        assert_eq!(
            diag.notes[0].message,
            "ここで`as`、`!=`、`%`、`&`、`&&`、`(`、`)`、`*`、`**`、`+`、`,`、`-`、`.`、`..`、`/`、`::`、`<`、`<=`、`<|`、`==`、`>`、`>=`、`?`、`[`、`^`、`|`、`|>` または `||`のいずれかが必要です"
        );
    }

    #[test]
    fn integer_literals_preserve_base_and_reject_overflow() {
        assert!(matches!(
            parse_integer_literal("0b1010_0011"),
            Some((163, IntBase::Base2))
        ));
        assert!(matches!(
            parse_integer_literal("0o7_55"),
            Some((493, IntBase::Base8))
        ));
        assert!(matches!(
            parse_integer_literal("0xFF_FF"),
            Some((65_535, IntBase::Base16))
        ));
        assert!(matches!(
            parse_integer_literal("9_223_372_036_854_775_807"),
            Some((i64::MAX, IntBase::Base10))
        ));
        assert!(parse_integer_literal("9223372036854775808").is_none());

        let accepted = ParserDriver::parse("fn value() = 0xFF_FF");
        assert!(accepted.diagnostics.is_empty());
        assert_eq!(
            accepted.ast_render().as_deref(),
            Some("fn value() = int(65535:base16)")
        );

        let large = ParserDriver::parse("fn value() -> u64 = 18446744073709551615");
        assert!(large.diagnostics.is_empty(), "{:?}", large.diagnostics);
        let rejected = ParserDriver::parse("fn value() = 18446744073709551616");
        assert!(!rejected.diagnostics.is_empty());
        assert_ne!(
            rejected.ast_render().as_deref(),
            Some("fn value() = int(0:base10)")
        );
    }

    #[test]
    fn interpolation_scanner_ignores_braces_inside_tokens() {
        let cases = [
            (r#"value {format("}")}"#, r#"format("}")"#),
            ("value {1 /* } /* { */ */ + 2}", "1 /* } /* { */ */ + 2"),
            ("value {1 // }\n + 2}", "1 // }\n + 2"),
        ];
        for (value, expected_expr) in cases {
            let segments = scan_interpolation_segments(value)
                .expect("token-aware scan should succeed")
                .expect("interpolation should be found");
            assert!(segments.iter().any(|segment| matches!(
                segment,
                InterpolationSegmentDraft::Expr { source, .. } if source == expected_expr
            )));
        }

        let parsed = ParserDriver::parse(r#"fn value() = "value {format(\"}\")}""#);
        assert!(
            parsed.diagnostics.is_empty(),
            "quoted brace in interpolation must parse: {:?}",
            parsed.diagnostics
        );
        assert!(parsed.value.is_some());
    }

    #[test]
    fn fatal_interpolation_diagnostic_does_not_publish_ast() {
        let result = ParserDriver::parse("fn value() = \"value {missing\"");
        assert!(result.diagnostics.iter().any(|diagnostic| {
            diagnostic.code.as_deref() == Some("language.string.interpolation_unclosed")
        }));
        assert!(result.value.is_none());
    }

    #[test]
    fn delimiter_failures_are_not_silent() {
        for source in ["fn value() = (1", "fn value() = (1))"] {
            let result = ParserDriver::parse(source);
            assert!(
                !result.diagnostics.is_empty(),
                "delimiter failure must emit a diagnostic: {source:?}"
            );
        }
    }

    #[test]
    fn consume_to_end_stops_at_source_length_from_nonzero_offset() {
        let mut state = State::new("abcdef", RunConfig::default());
        state.input = state.input.advance(2);
        state.consume_to_end();
        assert_eq!(state.input.offset, state.input.source.len());
        assert_eq!(state.input.rest(), "");
    }

    #[test]
    fn unterminated_lexical_forms_remain_fail_visible() {
        let cases = [
            "fn value() = \"unterminated",
            "fn value() = r\"unterminated",
            "fn value() = \"\"\"unterminated",
            "fn value() = 'x",
            "fn value() = 1 /* outer /* inner */",
        ];
        for source in cases {
            let result = ParserDriver::parse(source);
            assert!(
                !result.diagnostics.is_empty(),
                "unterminated input must emit a diagnostic: {source:?}"
            );
            assert!(
                result
                    .diagnostics
                    .iter()
                    .any(|diagnostic| diagnostic.has_primary_span()),
                "unterminated diagnostic must retain a primary span: {source:?}"
            );
        }
    }

    #[test]
    fn accepts_phase1_syntax_samples() {
        let source = r#"
const strict_json: ConfigTriviaProfile = todo
struct LexPack { profile: ConfigTriviaProfile, radix: 2|8|10|16 }
let sym(s) = s
fn demo() = {"fn", "let"}
"#;
        let result = ParserDriver::parse(source);
        assert!(
            result.diagnostics.is_empty(),
            "unexpected diagnostics: {:?}",
            result.diagnostics
        );
        assert!(result.value.is_some());
    }

    #[test]
    fn retired_proof_attributes_are_unknown_in_traits() {
        let rejected = ParserDriver::parse(
            "module Demo\ntrait Identity<T> {\n  @requires(true)\n  @ensures(result == value)\n  fn identity(value: T) -> T;\n  @law\n  fn identity_law(value: T) -> bool = value == value\n}",
        );
        for expected in ["@requires", "@ensures", "@law"] {
            assert!(
                rejected.diagnostics.iter().any(|diagnostic| {
                    diagnostic.code.as_deref() == Some("language.attribute.unknown")
                        && diagnostic.message.contains(expected)
                }),
                "{expected}: {:?}",
                rejected.diagnostics
            );
        }
    }

    fn sample_error(tokens: &[&str]) -> FormattedSimpleError {
        let mut collector = ExpectedTokenCollector::new();
        for token in tokens {
            collector.push_keyword(*token);
        }
        FormattedSimpleError {
            inserted_delimiter: None,
            message: "構文エラー: 入力を解釈できません".to_string(),
            summary: collector.summarize(),
        }
    }

    #[test]
    fn streaming_recover_coalesces_errors() {
        let mut builder = DiagnosticBuilder::with_capacity(2);
        let mut controller = StreamingRecoverController::new(true);

        controller.record(Some(Span::new(0, 1)), sample_error(&["fn"]), &mut builder);
        controller.record(Some(Span::new(2, 3)), sample_error(&["if"]), &mut builder);
        controller.checkpoint_end(&mut builder);

        let diagnostics = builder.into_vec();
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].expected_tokens,
            vec!["fn".to_string(), "if".to_string()]
        );
    }

    #[test]
    fn non_streaming_emits_all_errors() {
        let mut builder = DiagnosticBuilder::with_capacity(2);
        let mut controller = StreamingRecoverController::new(false);

        controller.record(Some(Span::new(0, 1)), sample_error(&["fn"]), &mut builder);
        controller.record(Some(Span::new(2, 3)), sample_error(&["if"]), &mut builder);
        controller.checkpoint_end(&mut builder);

        let diagnostics = builder.into_vec();
        assert_eq!(diagnostics.len(), 2);
    }
}

#[cfg(test)]
mod diagnostic_behavior_tests;

#[cfg(test)]
mod parser_option_tests {
    use super::api::RunConfig;
    use super::*;
    use serde_json::{json, Value};

    #[test]
    fn parser_options_follow_lex_identifier_profile_extension() {
        let run_config = RunConfig::default().with_extension("lex", |existing| {
            let mut payload = existing
                .and_then(|value| value.as_object().cloned())
                .unwrap_or_default();
            payload.insert("identifier_profile".to_string(), json!("ascii-compat"));
            Value::Object(payload)
        });
        let options = ParserOptions::from_run_config(&run_config);
        assert_eq!(
            options.lex_identifier_profile,
            IdentifierProfile::AsciiCompat
        );
    }
}

#[cfg(test)]
mod expectation_tests {
    use super::{token_kind_expectations, TokenKind};
    use crate::diagnostic::{
        ExpectedToken, ExpectedTokenCollector, FrontendDiagnostic, EXPECTED_PLACEHOLDER_TOKEN,
        PARSE_EXPECTED_EMPTY_KEY,
    };

    #[test]
    fn keyword_expectations_cover_spec_keywords() {
        let keywords = [
            (TokenKind::KeywordVar, "var"),
            (TokenKind::KeywordMatch, "match"),
            (TokenKind::KeywordType, "type"),
        ];

        for &(kind, label) in keywords.iter() {
            let expectations = token_kind_expectations(&kind);
            assert_eq!(expectations, vec![ExpectedToken::keyword(label)]);
        }
    }

    #[test]
    fn identifier_expectations_group_by_profile() {
        let upper = token_kind_expectations(&TokenKind::UpperIdentifier);
        assert_eq!(upper, vec![ExpectedToken::class("upper-identifier")]);

        let lower = token_kind_expectations(&TokenKind::Identifier);
        assert_eq!(lower, vec![ExpectedToken::class("identifier")]);
    }

    #[test]
    fn empty_expected_summary_injects_placeholder_tokens() {
        let summary = ExpectedTokenCollector::new().summarize();
        assert!(summary.alternatives.is_empty());

        let diagnostic = FrontendDiagnostic::new("oops").apply_expected_summary(&summary);
        assert_eq!(
            diagnostic.expected_tokens,
            vec![EXPECTED_PLACEHOLDER_TOKEN.to_string()]
        );
        assert_eq!(
            diagnostic.expected_message_key.as_deref(),
            Some(PARSE_EXPECTED_EMPTY_KEY)
        );
        assert!(diagnostic.expected_alternatives.is_empty());
    }
}

#[cfg(test)]
mod parse_result_tests {
    use super::ParserDriver;
    use crate::parser::ast::{DeclKind, ExprKind, PatternKind, StmtKind, TypeDeclBody, UnaryOp};

    fn test_indentation_at(source: &str, offset: usize) -> usize {
        let offset = offset.min(source.len());
        let line_start = source[..offset].rfind('\n').map(|pos| pos + 1).unwrap_or(0);
        source[line_start..offset].chars().count()
    }

    fn canonical_nested_match_collect_source() -> String {
        [
            "use std.collections.list as List",
            "use std.collections.map as Map",
            "type Diagnostic = { message: string }",
            "type Entry = { name: string }",
            "fn empty_diagnostic(message: string) -> Diagnostic {",
            "  Diagnostic { message: message }",
            "}",
            "fn validate_entry(entry: Entry, expected_name: Option<string>) -> Option<Diagnostic> {",
            "  match expected_name with",
            "  | Some(name) ->",
            "    if entry.name == name {",
            "      None",
            "    } else {",
            "      Some(empty_diagnostic(\"bad\"))",
            "    }",
            "  | Option.None -> None",
            "}",
            "fn collect(expected_map: Map<string, string>, acc: List<Diagnostic>, entry: Entry) -> List<Diagnostic> {",
            "  match Map.get(expected_map, entry.name) with",
            "  | Some(name) ->",
            "    match validate_entry(entry, Some(name)) with",
            "    | Some(diagnostic) -> List.push_back(acc, diagnostic)",
            "    | Option.None -> acc",
            "  | Option.None -> acc",
            "}",
        ]
        .join("\n")
    }

    #[test]
    fn parse_failure_records_offset_and_expected_summary() {
        let result = ParserDriver::parse("fn broken( ->");
        assert!(result.value.is_none());
        assert!(!result.diagnostics.is_empty());
        assert!(result.farthest_error_offset.is_some());

        let diag = result.diagnostics.first().expect("diagnostics missing");
        assert!(
            diag.expected_summary
                .as_ref()
                .map(|summary| summary.has_alternatives())
                .unwrap_or(false),
            "expected summary alternatives missing"
        );

        let legacy = result.legacy_error.expect("legacy error missing");
        assert!(
            !legacy.expected.is_empty(),
            "legacy expected tokens should not be empty"
        );
    }

    #[test]
    fn lexer_error_generates_diagnostics() {
        let result = ParserDriver::parse(
            "fn use crate::parser::parse_error::Simple;
@",
        );
        assert!(
            !result.diagnostics.is_empty(),
            "lexer error should produce diagnostics"
        );
    }

    #[test]
    fn keyword_member_access_is_accepted_after_dot() {
        let result = ParserDriver::parse(
            r#"
fn access_keywords(proc_handle, command, options, sig) {
  let _ = Process.spawn(command, options)
  let _ = Process.wait(proc_handle, None)
  let _ = Process.kill(proc_handle, sig)
  let _ = Signal.raise(sig)
  let _ = std.concurrency.actor.create_channel(8, identity_int_codec())
  let _ = std.path.join(command, "child")
  let _ = FixtureApi.use(proc_handle, identity)
}

fn identity_int_codec() -> Codec<int, int> {
  "identity"
}
"#,
        );
        assert!(
            result.diagnostics.is_empty(),
            "keyword member access should parse: {:?}",
            result
                .diagnostics
                .iter()
                .map(|diag| &diag.message)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn keyword_actor_is_accepted_in_use_path_after_dot() {
        let result = ParserDriver::parse(
            r#"
use std.concurrency.actor as Actor

fn identity_int_codec() -> Codec<int, int> {
  "identity"
}

fn build() {
  let _ = Actor.create_channel(8, identity_int_codec())
}
"#,
        );
        assert!(
            result.diagnostics.is_empty(),
            "actor in use path should parse: {:?}",
            result
                .diagnostics
                .iter()
                .map(|diag| &diag.message)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn single_line_sum_type_without_leading_bar_parses_as_sum_decl() {
        let result = ParserDriver::parse("type Op = Add | Sub | Mul | Div\n");
        assert!(
            result.diagnostics.is_empty(),
            "single-line sum type should parse: {:?}",
            result
                .diagnostics
                .iter()
                .map(|diag| &diag.message)
                .collect::<Vec<_>>()
        );

        let module = result.value.expect("AST を取得できるはず");
        let decl = module.decls.first().expect("型宣言が 1 つあるはず");
        let DeclKind::Type { decl } = &decl.kind else {
            panic!("type 宣言として解釈されていません: {:?}", decl.kind);
        };
        let Some(TypeDeclBody::Sum { variants }) = &decl.body else {
            panic!(
                "single-line sum type が alias になっています: {:?}",
                decl.body
            );
        };
        assert_eq!(
            variants
                .iter()
                .map(|variant| variant.name.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Add", "Sub", "Mul", "Div"]
        );
    }

    #[test]
    fn spawn_prefix_expression_still_parses() {
        let result = ParserDriver::parse(
            r#"
fn spawn_task(task) {
  scope { spawn task }
}
"#,
        );
        assert!(
            result.diagnostics.is_empty(),
            "spawn prefix expression should keep parsing: {:?}",
            result
                .diagnostics
                .iter()
                .map(|diag| &diag.message)
                .collect::<Vec<_>>()
        );

        let module = result.value.expect("AST を取得できるはず");
        let function = module.functions.first().expect("関数が 1 つあるはず");
        match &function.body.kind {
            ExprKind::Block { statements, .. } => {
                let stmt = statements.first().expect("式文が 1 つあるはず");
                let crate::parser::ast::StmtKind::Expr { expr } = &stmt.kind else {
                    panic!(
                        "spawn prefix expression の文が変化しています: {:?}",
                        stmt.kind
                    );
                };
                let ExprKind::Scope { body, .. } = &expr.kind else {
                    panic!("scope 式の AST が変化しています: {:?}", expr.kind);
                };
                let ExprKind::Block { statements, .. } = &body.kind else {
                    panic!("scope 本体の AST が変化しています: {:?}", body.kind);
                };
                let crate::parser::ast::StmtKind::Expr { expr } = &statements[0].kind else {
                    panic!("scope 本体の文が変化しています: {:?}", statements[0].kind);
                };
                match &expr.kind {
                    ExprKind::Spawn { .. } => {}
                    other => {
                        panic!("spawn prefix expression の AST が変化しています: {other:?}")
                    }
                }
            }
            other => panic!("関数本体の AST が変化しています: {other:?}"),
        }
    }

    #[test]
    fn deref_prefix_expression_parses() {
        let result = ParserDriver::parse(
            r#"
fn read_box(value) {
  *value
}
"#,
        );
        assert!(
            result.diagnostics.is_empty(),
            "deref prefix expression should parse: {:?}",
            result
                .diagnostics
                .iter()
                .map(|diag| &diag.message)
                .collect::<Vec<_>>()
        );

        let module = result.value.expect("AST を取得できるはず");
        let function = module.functions.first().expect("関数が 1 つあるはず");
        match &function.body.kind {
            ExprKind::Block { statements, .. } => {
                let stmt = statements.first().expect("式文が 1 つあるはず");
                let crate::parser::ast::StmtKind::Expr { expr } = &stmt.kind else {
                    panic!(
                        "deref prefix expression の文が変化しています: {:?}",
                        stmt.kind
                    );
                };
                match &expr.kind {
                    ExprKind::Unary {
                        operator: UnaryOp::Deref,
                        ..
                    } => {}
                    other => panic!("deref prefix expression の AST が変化しています: {other:?}"),
                }
            }
            other => panic!("関数本体の AST が変化しています: {other:?}"),
        }
    }

    #[test]
    fn nested_match_body_keeps_outer_match_arms() {
        let result = ParserDriver::parse(
            r#"
type RepeatKind = | ZeroOrMore | OneOrMore
type AnchorKind = | Start | End
type Regex =
  | Literal(string)
  | CharClass(int)
  | Dot
  | Concat(List<Regex>)
  | Alternation(List<Regex>)
  | Repeat(Regex, RepeatKind)
  | Group(Regex)
  | Anchor(AnchorKind)

fn check(regex: Regex) -> bool {
  match regex with
  | Literal(_s) -> true
  | CharClass(_cs) -> true
  | Regex.Dot -> true
  | Concat(_terms) -> true
  | Alternation(_alts) -> true
  | Repeat(_inner, kind) ->
    match kind with
    | RepeatKind.ZeroOrMore -> true
    | RepeatKind.OneOrMore -> true
  | Group(_inner) -> true
  | Anchor(kind) ->
    match kind with
    | AnchorKind.Start -> true
    | AnchorKind.End -> true
}
"#,
        );
        assert!(
            result.diagnostics.is_empty(),
            "nested match should parse without diagnostics: {:?}",
            result
                .diagnostics
                .iter()
                .map(|diag| &diag.message)
                .collect::<Vec<_>>()
        );

        let module = result.value.expect("AST を取得できるはず");
        let function = module.functions.first().expect("関数が 1 つあるはず");
        let ExprKind::Block { statements, .. } = &function.body.kind else {
            panic!("関数本体は block のはず: {:?}", function.body.kind);
        };
        let StmtKind::Expr { expr } = &statements[0].kind else {
            panic!("先頭文は式文のはず: {:?}", statements[0].kind);
        };
        let ExprKind::Match { arms, .. } = &expr.kind else {
            panic!("関数本体先頭は match のはず: {:?}", expr.kind);
        };
        assert_eq!(arms.len(), 8, "outer match arm 数が崩れてはいけない");
        let ExprKind::Match {
            arms: repeat_arms, ..
        } = &arms[5].body.kind
        else {
            panic!(
                "Repeat arm の本体は nested match のはず: {:?}",
                arms[5].body.kind
            );
        };
        assert_eq!(repeat_arms.len(), 2, "inner match は 2 arm のままのはず");
    }

    #[test]
    fn nested_match_in_block_tail_keeps_outer_match_arms() {
        let result = ParserDriver::parse(
            r#"
fn collect() -> List<int> {
  match Some(1) with
  | Some(x) ->
    match Some(x) with
    | Some(y) -> [y]
    | Option.None -> []
  | Option.None -> []
}
"#,
        );
        assert!(
            result.diagnostics.is_empty(),
            "block tail nested match should parse without diagnostics: {:?}",
            result
                .diagnostics
                .iter()
                .map(|diag| &diag.message)
                .collect::<Vec<_>>()
        );

        let module = result.value.expect("AST を取得できるはず");
        let function = module.functions.first().expect("関数が 1 つあるはず");
        let ExprKind::Block { statements, .. } = &function.body.kind else {
            panic!("関数本体は block のはず: {:?}", function.body.kind);
        };
        let StmtKind::Expr { expr } = &statements[0].kind else {
            panic!("先頭文は式文のはず: {:?}", statements[0].kind);
        };
        let ExprKind::Match { arms, .. } = &expr.kind else {
            panic!("関数本体先頭は match のはず: {:?}", expr.kind);
        };
        assert_eq!(arms.len(), 2, "outer match arm 数が崩れてはいけない");
        match &arms[0].pattern.kind {
            PatternKind::Constructor { name, .. } => assert_eq!(name.name, "Some"),
            other => panic!("先頭 outer arm は Some constructor のはず: {:?}", other),
        }
        match &arms[1].pattern.kind {
            PatternKind::Constructor { name, .. } => assert_eq!(name.name, "Option::None"),
            other => panic!("2 本目 outer arm は None constructor のはず: {:?}", other),
        }
        let ExprKind::Match {
            arms: inner_arms, ..
        } = &arms[0].body.kind
        else {
            panic!(
                "Some arm の本体は nested match のはず: {:?}",
                arms[0].body.kind
            );
        };
        assert_eq!(inner_arms.len(), 2, "inner match は 2 arm のままのはず");
    }

    #[test]
    fn nested_match_in_block_tail_with_calls_keeps_outer_match_arms() {
        let result = ParserDriver::parse(
            r#"
use std.collections.list as List
fn collect() -> List<int> {
  match Some(1) with
  | Some(x) ->
    match Some(x) with
    | Some(y) -> List.push_back(List.empty(), y)
    | Option.None -> List.empty()
  | Option.None -> List.empty()
}
"#,
        );
        assert!(
            result.diagnostics.is_empty(),
            "nested match with calls should parse without diagnostics: {:?}",
            result
                .diagnostics
                .iter()
                .map(|diag| &diag.message)
                .collect::<Vec<_>>()
        );

        let module = result.value.expect("AST を取得できるはず");
        let function = module.functions.first().expect("関数が 1 つあるはず");
        let ExprKind::Block { statements, .. } = &function.body.kind else {
            panic!("関数本体は block のはず: {:?}", function.body.kind);
        };
        let StmtKind::Expr { expr } = &statements[0].kind else {
            panic!("先頭文は式文のはず: {:?}", statements[0].kind);
        };
        let ExprKind::Match { arms, .. } = &expr.kind else {
            panic!("関数本体先頭は match のはず: {:?}", expr.kind);
        };
        assert_eq!(arms.len(), 2, "outer match arm 数が崩れてはいけない");
        let ExprKind::Match {
            arms: inner_arms, ..
        } = &arms[0].body.kind
        else {
            panic!(
                "Some arm の本体は nested match のはず: {:?}",
                arms[0].body.kind
            );
        };
        assert_eq!(inner_arms.len(), 2, "inner match は 2 arm のままのはず");
        match &inner_arms[0].pattern.kind {
            PatternKind::Constructor { name, .. } => assert_eq!(name.name, "Some"),
            other => panic!("先頭 inner arm は Some constructor のはず: {:?}", other),
        }
        match &inner_arms[1].pattern.kind {
            PatternKind::Constructor { name, .. } => assert_eq!(name.name, "Option::None"),
            other => panic!("2 本目 inner arm は None constructor のはず: {:?}", other),
        }
    }

    #[test]
    fn nested_match_under_map_get_outer_arm_keeps_inner_arms() {
        let result = ParserDriver::parse(
            r#"
use std.collections.list as List
use std.collections.map as Map
type Diagnostic = { message: string }
type Entry = { name: string }
fn empty_diagnostic(message: string) -> Diagnostic {
  Diagnostic { message: message }
}
fn validate_entry(entry: Entry, expected_name: Option<string>) -> Option<Diagnostic> {
  match expected_name with
  | Some(name) ->
    if entry.name == name {
      None
    } else {
      Some(empty_diagnostic("bad"))
    }
  | Option.None -> None
}
fn collect(expected_map: Map<string, string>, acc: List<Diagnostic>, entry: Entry) -> List<Diagnostic> {
  match Map.get(expected_map, entry.name) with
  | Some(name) ->
    match validate_entry(entry, Some(name)) with
    | Some(diagnostic) -> List.push_back(acc, diagnostic)
    | Option.None -> acc
  | Option.None -> acc
}
"#,
        );
        assert!(
            result.diagnostics.is_empty(),
            "Map.get outer arm 配下の canonical nested match は parser diagnostics なしで通ること: {:?}",
            result
                .diagnostics
                .iter()
                .map(|diag| &diag.message)
                .collect::<Vec<_>>()
        );

        let module = result.value.expect("AST を取得できるはず");
        let function = module
            .functions
            .iter()
            .find(|function| function.name.name == "collect")
            .expect("collect 関数があるはず");
        let ExprKind::Block { statements, .. } = &function.body.kind else {
            panic!("関数本体は block のはず: {:?}", function.body.kind);
        };
        let StmtKind::Expr { expr } = &statements[0].kind else {
            panic!("先頭文は式文のはず: {:?}", statements[0].kind);
        };
        let ExprKind::Match { arms, .. } = &expr.kind else {
            panic!("関数本体先頭は match のはず: {:?}", expr.kind);
        };
        assert_eq!(arms.len(), 2, "outer match arm 数が崩れてはいけない");
        let ExprKind::Match {
            arms: inner_arms, ..
        } = &arms[0].body.kind
        else {
            panic!(
                "Some arm の本体は nested match のはず: {:?}",
                arms[0].body.kind
            );
        };
        assert_eq!(inner_arms.len(), 2, "inner match は 2 arm のままのはず");
        match &inner_arms[0].pattern.kind {
            PatternKind::Constructor { name, .. } => assert_eq!(name.name, "Some"),
            other => panic!("先頭 inner arm は Some constructor のはず: {:?}", other),
        }
        match &inner_arms[1].pattern.kind {
            PatternKind::Constructor { name, .. } => assert_eq!(name.name, "Option::None"),
            other => panic!("2 本目 inner arm は None constructor のはず: {:?}", other),
        }
    }

    #[test]
    fn nested_match_under_map_get_outer_arm_driver_exact_source_keeps_inner_arms() {
        let source = canonical_nested_match_collect_source();
        let result = ParserDriver::parse(&source);
        assert!(
            result.diagnostics.is_empty(),
            "driver 側 exact source でも parser diagnostics なしで通ること: {:?}",
            result
                .diagnostics
                .iter()
                .map(|diag| &diag.message)
                .collect::<Vec<_>>()
        );

        let module = result.value.expect("AST を取得できるはず");
        let function = module
            .functions
            .iter()
            .find(|function| function.name.name == "collect")
            .expect("collect 関数があるはず");
        let ExprKind::Block { statements, .. } = &function.body.kind else {
            panic!("関数本体は block のはず: {:?}", function.body.kind);
        };
        let StmtKind::Expr { expr } = &statements[0].kind else {
            panic!("先頭文は式文のはず: {:?}", statements[0].kind);
        };
        let ExprKind::Match { arms, .. } = &expr.kind else {
            panic!("関数本体先頭は match のはず: {:?}", expr.kind);
        };
        let ExprKind::Match {
            arms: inner_arms, ..
        } = &arms[0].body.kind
        else {
            panic!(
                "Some arm の本体は nested match のはず: {:?}",
                arms[0].body.kind
            );
        };
        assert_eq!(
            inner_arms.len(),
            2,
            "インデント保持された exact source では inner match arm が維持されること"
        );
    }

    #[test]
    fn rust_line_continuation_fixture_strips_match_arm_indentation() {
        let continued = "fn collect() {\n\
  match value with\n\
  | Some(name) -> value\n\
}";
        let lines = continued.lines().collect::<Vec<_>>();
        assert_eq!(lines[1], "match value with");
        assert_eq!(lines[2], "| Some(name) -> value");
    }

    #[test]
    fn nested_match_under_map_get_outer_arm_driver_source_keeps_inner_arms_with_leading_newline() {
        let source_without_leading_newline = canonical_nested_match_collect_source();
        let source_with_leading_newline = format!("\n{source_without_leading_newline}\n");

        let parse_inner_arm_count = |source: &str| {
            let result = ParserDriver::parse(source);
            assert!(
                result.diagnostics.is_empty(),
                "parser diagnostics なしで通ること: {:?}",
                result
                    .diagnostics
                    .iter()
                    .map(|diag| &diag.message)
                    .collect::<Vec<_>>()
            );
            let module = result.value.expect("AST を取得できるはず");
            let function = module
                .functions
                .iter()
                .find(|function| function.name.name == "collect")
                .expect("collect 関数があるはず");
            let ExprKind::Block { statements, .. } = &function.body.kind else {
                panic!("関数本体は block のはず: {:?}", function.body.kind);
            };
            let StmtKind::Expr { expr } = &statements[0].kind else {
                panic!("先頭文は式文のはず: {:?}", statements[0].kind);
            };
            let ExprKind::Match { arms, .. } = &expr.kind else {
                panic!("関数本体先頭は match のはず: {:?}", expr.kind);
            };
            let ExprKind::Match {
                arms: inner_arms, ..
            } = &arms[0].body.kind
            else {
                panic!(
                    "Some arm の本体は nested match のはず: {:?}",
                    arms[0].body.kind
                );
            };
            inner_arms.len()
        };

        assert_eq!(parse_inner_arm_count(&source_without_leading_newline), 2);
        assert_eq!(parse_inner_arm_count(&source_with_leading_newline), 2);
    }

    #[test]
    fn nested_match_under_map_get_outer_arm_reports_spill_boundary_inputs() {
        let raw_fixture = r#"
use std.collections.list as List
use std.collections.map as Map
type Diagnostic = { message: string }
type Entry = { name: string }
fn empty_diagnostic(message: string) -> Diagnostic {
  Diagnostic { message: message }
}
fn validate_entry(entry: Entry, expected_name: Option<string>) -> Option<Diagnostic> {
  match expected_name with
  | Some(name) ->
    if entry.name == name {
      None
    } else {
      Some(empty_diagnostic("bad"))
    }
  | Option.None -> None
}
fn collect(expected_map: Map<string, string>, acc: List<Diagnostic>, entry: Entry) -> List<Diagnostic> {
  match Map.get(expected_map, entry.name) with
  | Some(name) ->
    match validate_entry(entry, Some(name)) with
    | Some(diagnostic) -> List.push_back(acc, diagnostic)
    | Option.None -> acc
  | Option.None -> acc
}
"#;
        let driver_exact_source = canonical_nested_match_collect_source();

        let capture = |source: &str| {
            let result = ParserDriver::parse(source);
            assert!(
                result.diagnostics.is_empty(),
                "parser diagnostics なしで通ること: {:?}",
                result
                    .diagnostics
                    .iter()
                    .map(|diag| &diag.message)
                    .collect::<Vec<_>>()
            );
            let module = result.value.expect("AST を取得できるはず");
            let function = module
                .functions
                .iter()
                .find(|function| function.name.name == "collect")
                .expect("collect 関数があるはず");
            let ExprKind::Block { statements, .. } = &function.body.kind else {
                panic!("関数本体は block のはず: {:?}", function.body.kind);
            };
            let StmtKind::Expr { expr } = &statements[0].kind else {
                panic!("先頭文は式文のはず: {:?}", statements[0].kind);
            };
            let ExprKind::Match { arms, .. } = &expr.kind else {
                panic!("関数本体先頭は match のはず: {:?}", expr.kind);
            };
            let outer_arm = &arms[0];
            let ExprKind::Match {
                arms: inner_arms, ..
            } = &outer_arm.body.kind
            else {
                panic!(
                    "Some arm の本体は nested match のはず: {:?}",
                    outer_arm.body.kind
                );
            };
            (
                outer_arm.span,
                outer_arm.pattern.span,
                test_indentation_at(source, outer_arm.span.start as usize),
                test_indentation_at(source, outer_arm.pattern.span.start as usize),
                inner_arms
                    .iter()
                    .map(|arm| {
                        (
                            arm.pattern.render(),
                            arm.span,
                            arm.pattern.span,
                            test_indentation_at(source, arm.span.start as usize),
                            test_indentation_at(source, arm.pattern.span.start as usize),
                        )
                    })
                    .collect::<Vec<_>>(),
            )
        };

        let raw = capture(raw_fixture);
        let exact = capture(&driver_exact_source);
        println!(
            "nested_match spill boundary raw outer=({:?},{:?},arm_indent={},pattern_indent={}) inner={:?}",
            raw.0, raw.1, raw.2, raw.3, raw.4
        );
        println!(
            "nested_match spill boundary exact outer=({:?},{:?},arm_indent={},pattern_indent={}) inner={:?}",
            exact.0, exact.1, exact.2, exact.3, exact.4
        );

        assert_eq!(
            raw.4.len(),
            2,
            "raw fixture では inner arms が 2 本残る観測"
        );
        assert_eq!(
            exact.4.len(),
            2,
            "joined source では inner arms が 2 本残る観測"
        );
    }

    #[test]
    fn end_style_nested_match_is_rejected() {
        let result = ParserDriver::parse(
            "fn collect() -> int\n\\
{\n\\
  match Some(1) with\n\\
    | Some(x) ->\n\\
      match Some(x) with\n\\
        | Some(y) -> y\n\\
        | Option.None -> 0\n\\
      end\n\\
    | Option.None -> 0\n\\
  end\n\\
}",
        );
        assert!(
            !result.diagnostics.is_empty(),
            "end-style nested match must be rejected by the canonical parser"
        );
    }
}
