//! Minimal implementation of `std.tools.cli`.
//!
//! Parses argument lists against a declarative [`CliSpec`](crate::cli::CliSpec).
//! [`parse`](crate::cli::parse) records a diagnostic on failure or an audit event on success.
//! Use [`builder`](crate::cli::builder) and [`build`](crate::cli::build) to define the CLI, then [`get_flag`](crate::cli::get_flag) and [`get_arg`](crate::cli::get_arg) to read the result.

use once_cell::sync::Lazy;
use serde_json::{Map as JsonMap, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::marker::PhantomData;
use std::sync::Mutex;
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

use crate::audit::{AuditEnvelope, AuditEvent};
use crate::prelude::ensure::{DiagnosticNote, DiagnosticSeverity, GuardDiagnostic};

const CLI_DIAGNOSTIC_CODE: &str = "cli.parse.failed";
const CLI_DOMAIN: &str = "cli";
const CLI_AUDIT_KIND: &str = "cli.parse";
const DEFAULT_CLI_NAME: &str = "cli";

static CLI_DIAGNOSTICS: Lazy<Mutex<Vec<GuardDiagnostic>>> = Lazy::new(|| Mutex::new(Vec::new()));
static CLI_AUDIT_EVENTS: Lazy<Mutex<Vec<AuditEvent>>> = Lazy::new(|| Mutex::new(Vec::new()));

/// CLI parsing specification.
///
/// Holds the CLI name, optional metadata, and argument definitions.
/// Each entry is a [`CliEntry`] created through the [`builder()`] API.
///
/// # Examples
///
/// ```
/// use reml_runtime::cli::{arg, build, builder, command, flag, CliSpec};
///
/// let child = build(arg(builder(), "path", "Input file"));
/// let spec: CliSpec = build(command(
///     flag(builder(), "verbose", "Enable verbose logging"),
///     "run",
///     "Run a command",
///     child,
/// ));
/// assert_eq!(spec.name, "cli");
/// ```
///
/// # Notes
///
/// - [`CliSpec`] owns its strings and vectors.
/// - [`parse()`] trims entry names and ignores names that become empty.
/// - Its strings and vectors can safely be read through shared references.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliSpec {
    /// CLI name.
    pub name: String,
    /// Version displayed to users.
    pub version: Option<String>,
    /// Description of the CLI.
    pub description: Option<String>,
    /// Definitions for flags, positional arguments, and subcommands.
    pub entries: Vec<CliEntry>,
}

/// One entry in a [`CliSpec`].
///
/// `Flag` is a boolean `--name` option, `Arg` is a positional argument, and `Command`
/// is a subcommand with its own specification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliEntry {
    /// Boolean flag supplied as `--name`.
    Flag {
        /// Flag name without the `--` prefix.
        name: String,
        /// Description displayed in help.
        help: String,
    },
    /// Positional argument.
    Arg {
        /// Argument name.
        name: String,
        /// Description displayed in help.
        help: String,
    },
    /// Subcommand.
    Command {
        /// Subcommand name.
        name: String,
        /// Description displayed in help.
        help: String,
        /// Specification for the subcommand.
        spec: CliSpec,
    },
}

/// Result of parsing CLI arguments.
///
/// Holds the flag set, positional argument values, and selected subcommand name.
/// Use [`get_flag()`] and [`get_arg()`] to read the values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliValues {
    /// Names of the flags that were supplied.
    pub flags: BTreeSet<String>,
    /// Positional argument names and their values.
    pub args: BTreeMap<String, String>,
    /// Name of the selected subcommand.
    pub command: Option<String>,
}

impl CliValues {
    /// Creates an empty parsing result.
    fn new() -> Self {
        Self {
            flags: BTreeSet::new(),
            args: BTreeMap::new(),
            command: None,
        }
    }
}

/// Builds a [`CliSpec`] incrementally.
///
/// The public API passes the builder by value and keeps its fields private.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliBuilder {
    /// CLI name being configured.
    name: String,
    /// Version being configured.
    version: Option<String>,
    /// Description being configured.
    description: Option<String>,
    /// Entries added so far.
    entries: Vec<CliEntry>,
}

/// Typed argument decoder for `std.system.cli`. The public type parameter preserves the source type,
/// while the runtime representation stores the decoder kind and owned strings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArgDecoder<T> {
    kind: ArgDecoderKind,
    marker: PhantomData<fn() -> T>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ArgDecoderKind {
    Flag { name: String, help: String },
}

/// Typed command carrier for `std.system.cli`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliCommand<T> {
    name: String,
    about: String,
    decoder: ArgDecoder<T>,
}

/// Creates a boolean flag decoder.
pub fn typed_flag(name: impl Into<String>, help: impl Into<String>) -> ArgDecoder<bool> {
    ArgDecoder {
        kind: ArgDecoderKind::Flag {
            name: name.into(),
            help: help.into(),
        },
        marker: PhantomData,
    }
}

/// Stores the decoder in the command.
pub fn typed_command<T>(
    name: impl Into<String>,
    about: impl Into<String>,
    decoder: ArgDecoder<T>,
) -> CliCommand<T> {
    CliCommand {
        name: name.into(),
        about: about.into(),
        decoder,
    }
}

/// Parses arguments using the currently exposed `ArgDecoder<Bool>`.
pub fn parse_typed_bool(
    command: &CliCommand<bool>,
    args: impl IntoIterator<Item = String>,
) -> Result<bool, CliError> {
    match &command.decoder.kind {
        ArgDecoderKind::Flag { name, .. } => {
            let expected = format!("--{name}");
            let mut present = false;
            for arg in args {
                if arg == expected {
                    present = true;
                } else if arg.starts_with('-') {
                    return Err(CliError::new(
                        CliErrorKind::UnknownFlag,
                        format!("未知のフラグです: {arg}"),
                    ));
                } else {
                    return Err(CliError::new(
                        CliErrorKind::ValueParseFailed,
                        format!("不明な引数が指定されました: {arg}"),
                    ));
                }
            }
            Ok(present)
        }
    }
}

/// CLI parsing error.
///
/// Holds a user-facing message and an optional hint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliError {
    /// Error kind.
    pub kind: CliErrorKind,
    /// Error message.
    pub message: String,
    /// Supplemental hint for the user.
    pub hint: Option<String>,
}

impl CliError {
    /// Creates a [`CliError`] from a kind and message.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::cli::{CliError, CliErrorKind};
    ///
    /// let err = CliError::new(CliErrorKind::UnknownFlag, "Unknown flag");
    /// assert_eq!(err.hint, None);
    /// ```
    pub fn new(kind: CliErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            hint: None,
        }
    }

    /// Returns a [`CliError`] with a hint.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::cli::{CliError, CliErrorKind};
    ///
    /// let err = CliError::new(CliErrorKind::MissingArgument, "Missing argument")
    ///     .with_hint("usage: cli <path>");
    /// assert!(err.hint.is_some());
    /// ```
    ///
    /// # Notes
    ///
    /// - Consumes `self` and returns the updated error.
    /// - Stores `hint` as an owned string in the [`CliError`].
    /// - Concurrent calls require no additional synchronization because they share no state.
    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Converts the error to a [`GuardDiagnostic`] for the diagnostic system.
    fn to_diagnostic(&self) -> GuardDiagnostic {
        let mut extensions = JsonMap::new();
        let mut cli_payload = JsonMap::new();
        cli_payload.insert(
            "error_kind".into(),
            Value::String(self.kind.as_str().to_string()),
        );
        if let Some(hint) = &self.hint {
            cli_payload.insert("hint".into(), Value::String(hint.clone()));
        }
        extensions.insert("cli".into(), Value::Object(cli_payload));

        let notes = self
            .hint
            .as_ref()
            .map(|hint| vec![DiagnosticNote::plain(hint.clone())])
            .unwrap_or_default();

        let mut audit_metadata = JsonMap::new();
        audit_metadata.insert(
            "cli.error.kind".into(),
            Value::String(self.kind.as_str().to_string()),
        );

        GuardDiagnostic {
            code: CLI_DIAGNOSTIC_CODE,
            domain: CLI_DOMAIN,
            severity: DiagnosticSeverity::Error,
            message: self.message.clone(),
            notes,
            extensions,
            audit_metadata,
        }
    }
}

/// CLI parsing error kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliErrorKind {
    /// A required positional argument is missing.
    MissingArgument,
    /// The input specifies an undefined flag.
    UnknownFlag,
    /// The input specifies an undefined subcommand.
    UnknownCommand,
    /// The input contains a value the specification cannot interpret.
    ValueParseFailed,
}

impl CliErrorKind {
    /// Returns a stable identifier for audit and diagnostic metadata.
    fn as_str(&self) -> &'static str {
        match self {
            CliErrorKind::MissingArgument => "missing_argument",
            CliErrorKind::UnknownFlag => "unknown_flag",
            CliErrorKind::UnknownCommand => "unknown_command",
            CliErrorKind::ValueParseFailed => "value_parse_failed",
        }
    }
}

/// Creates an empty [`CliBuilder`].
///
/// # Examples
///
/// ```
/// use reml_runtime::cli::builder;
///
/// let b = builder();
/// let _ = b;
/// ```
///
/// # Notes
///
/// - The caller owns the returned [`CliBuilder`].
/// - The builder starts with no entries and the default name `"cli"`.
/// - Concurrent calls require no extra synchronization because they share no state.
pub fn builder() -> CliBuilder {
    CliBuilder {
        name: DEFAULT_CLI_NAME.to_string(),
        version: None,
        description: None,
        entries: Vec::new(),
    }
}

/// Adds a flag definition to the [`CliBuilder`].
///
/// # Examples
///
/// ```
/// use reml_runtime::cli::{builder, flag};
///
/// let b = flag(builder(), "verbose", "Enable verbose logging");
/// let _ = b;
/// ```
///
/// # Notes
///
/// - Consumes `builder` and returns the updated builder.
/// - Stores `name` and `help` as owned strings.
/// - Concurrent calls require no extra synchronization because the function holds no shared state.
pub fn flag(
    mut builder: CliBuilder,
    name: impl Into<String>,
    help: impl Into<String>,
) -> CliBuilder {
    builder.entries.push(CliEntry::Flag {
        name: name.into(),
        help: help.into(),
    });
    builder
}

/// Adds a positional argument to the [`CliBuilder`].
///
/// # Examples
///
/// ```
/// use reml_runtime::cli::{arg, builder};
///
/// let b = arg(builder(), "path", "Input path");
/// let _ = b;
/// ```
///
/// # Notes
///
/// - Consumes `builder` and returns the updated builder.
/// - Stores `name` and `help` as owned strings.
/// - Concurrent calls require no extra synchronization because the function holds no shared state.
pub fn arg(
    mut builder: CliBuilder,
    name: impl Into<String>,
    help: impl Into<String>,
) -> CliBuilder {
    builder.entries.push(CliEntry::Arg {
        name: name.into(),
        help: help.into(),
    });
    builder
}

/// Adds a subcommand definition to the [`CliBuilder`].
///
/// # Examples
///
/// ```
/// use reml_runtime::cli::{arg, build, builder, command};
///
/// let run_spec = build(arg(builder(), "path", "Input path"));
/// let root = command(builder(), "run", "Run", run_spec);
/// let _ = root;
/// ```
///
/// # Notes
///
/// - Moves `builder` and `spec` into the result.
/// - Stores `name` and `help` as owned strings.
/// - Concurrent calls require no extra synchronization because the function holds no shared state.
pub fn command(
    mut builder: CliBuilder,
    name: impl Into<String>,
    help: impl Into<String>,
    spec: CliSpec,
) -> CliBuilder {
    builder.entries.push(CliEntry::Command {
        name: name.into(),
        help: help.into(),
        spec,
    });
    builder
}

/// Builds a [`CliSpec`] from a [`CliBuilder`].
///
/// # Examples
///
/// ```
/// use reml_runtime::cli::{build, builder, flag};
///
/// let spec = build(flag(builder(), "verbose", "Enable verbose logging"));
/// assert_eq!(spec.entries.len(), 1);
/// ```
///
/// # Notes
///
/// - Moves the builder's data into the returned [`CliSpec`].
/// - The returned specification owns its data.
/// - Concurrent calls require no additional synchronization because they share no state.
pub fn build(builder: CliBuilder) -> CliSpec {
    CliSpec {
        name: builder.name,
        version: builder.version,
        description: builder.description,
        entries: builder.entries,
    }
}

/// Parses arguments against the [`CliSpec`].
///
/// On failure, returns a [`CliError`] and records a diagnostic in the internal buffer.
/// On success, records an audit event in the internal buffer and returns [`CliValues`].
///
/// # Examples
///
/// ```
/// use reml_runtime::cli::{arg, build, builder, parse};
///
/// let spec = build(arg(builder(), "path", "Input path"));
/// let values = parse(spec, vec!["input.reml".into()]).expect("parse failed");
/// assert_eq!(values.args.get("path"), Some(&"input.reml".to_string()));
/// ```
///
/// # Errors
///
/// Returns `Err` in these cases.
///
/// - The arguments contain an undefined flag or subcommand.
/// - A required positional argument is missing.
/// - There are extra tokens that the specification cannot interpret.
///
/// # Notes
///
/// - Consumes `spec` and `argv`.
/// - The result owns its data independently of the inputs.
/// - The diagnostic and audit buffers use a `Mutex` for concurrent access.
pub fn parse(spec: CliSpec, argv: Vec<String>) -> Result<CliValues, CliError> {
    let mut values = CliValues::new();
    let mut index = CliSpecIndex::new(&spec);
    let mut arg_cursor = 0usize;
    let mut command_name = None;

    for token in argv {
        let token = token.trim().to_string();
        if token.is_empty() {
            continue;
        }

        if let Some(flag_name) = token.strip_prefix("--") {
            let flag_name = flag_name.trim();
            if flag_name.is_empty() {
                return record_cli_error(CliError::new(
                    CliErrorKind::UnknownFlag,
                    "空のフラグ名は指定できません",
                ));
            }
            if index.flags.contains_key(flag_name) {
                values.flags.insert(flag_name.to_string());
                continue;
            }
            return record_cli_error(unknown_flag_error(flag_name, &index));
        }

        if token.starts_with('-') {
            return record_cli_error(unknown_flag_error(&token, &index));
        }

        if command_name.is_none() {
            if let Some(command_spec) = index.commands.get(&token) {
                command_name = Some(token.clone());
                values.command = command_name.clone();
                index = CliSpecIndex::new(command_spec);
                arg_cursor = 0;
                continue;
            }
        }

        if let Some(arg_name) = index.args.get(arg_cursor) {
            values.args.insert(arg_name.clone(), token);
            arg_cursor += 1;
            continue;
        }

        if command_name.is_none() && !index.commands.is_empty() {
            return record_cli_error(unknown_command_error(&token, &index));
        }

        return record_cli_error(CliError::new(
            CliErrorKind::ValueParseFailed,
            format!("不明な引数が指定されました: {token}"),
        ));
    }

    if let Some(arg_name) = index.args.get(arg_cursor) {
        return record_cli_error(missing_argument_error(arg_name));
    }

    record_cli_audit(&values);
    Ok(values)
}

/// Checks whether a flag appears in the parsed values.
///
/// # Examples
///
/// ```
/// use reml_runtime::cli::{build, builder, flag, get_flag, parse};
///
/// let spec = build(flag(builder(), "verbose", "Enable verbose logging"));
/// let values = parse(spec, vec!["--verbose".into()]).expect("parse failed");
/// assert!(get_flag(values, "verbose"));
/// ```
///
/// # Notes
///
/// - Consumes `values`.
/// - Borrows `name` for the duration of the call.
/// - Concurrent calls require no extra synchronization because they share no state.
pub fn get_flag(values: CliValues, name: impl AsRef<str>) -> bool {
    values.flags.contains(name.as_ref())
}

/// Gets a positional argument from the parsed values.
///
/// # Examples
///
/// ```
/// use reml_runtime::cli::{arg, build, builder, get_arg, parse};
///
/// let spec = build(arg(builder(), "path", "Input path"));
/// let values = parse(spec, vec!["input.reml".into()]).expect("parse failed");
/// assert_eq!(get_arg(values, "path"), Some("input.reml".to_string()));
/// ```
///
/// # Notes
///
/// - Consumes `values`.
/// - Returns a clone of the matching string, if present.
/// - Concurrent calls require no extra synchronization because they share no state.
pub fn get_arg(values: CliValues, name: impl AsRef<str>) -> Option<String> {
    values.args.get(name.as_ref()).cloned()
}

/// Drains the recorded CLI diagnostics.
///
/// # Notes
///
/// - The caller owns the returned list of diagnostics.
/// - The buffer is empty after the drain.
/// - A `Mutex` protects the buffer during concurrent calls.
pub fn take_cli_diagnostics() -> Vec<GuardDiagnostic> {
    let mut diagnostics = CLI_DIAGNOSTICS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let drained = diagnostics.clone();
    diagnostics.clear();
    drained
}

/// Drains the recorded CLI audit events.
///
/// # Notes
///
/// - The caller owns the returned list of events.
/// - The buffer is empty after the drain.
/// - A `Mutex` protects the buffer during concurrent calls.
pub fn take_cli_audit_events() -> Vec<AuditEvent> {
    let mut events = CLI_AUDIT_EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let drained = events.clone();
    events.clear();
    drained
}

/// Lookup index built from a [`CliSpec`] for parsing.
struct CliSpecIndex {
    /// Maps available flag names to help text.
    flags: BTreeMap<String, String>,
    /// Positional argument names in declaration order.
    args: Vec<String>,
    /// Maps subcommand names to child specifications.
    commands: BTreeMap<String, CliSpec>,
}

impl CliSpecIndex {
    /// Builds a parser index from a [`CliSpec`] with entry names trimmed.
    fn new(spec: &CliSpec) -> Self {
        let mut flags = BTreeMap::new();
        let mut args = Vec::new();
        let mut commands = BTreeMap::new();

        for entry in &spec.entries {
            match entry {
                CliEntry::Flag { name, help } => {
                    let label = name.trim();
                    if !label.is_empty() {
                        flags.insert(label.to_string(), help.clone());
                    }
                }
                CliEntry::Arg { name, .. } => {
                    let label = name.trim();
                    if !label.is_empty() {
                        args.push(label.to_string());
                    }
                }
                CliEntry::Command { name, spec, .. } => {
                    let label = name.trim();
                    if !label.is_empty() {
                        commands.insert(label.to_string(), spec.clone());
                    }
                }
            }
        }

        Self {
            flags,
            args,
            commands,
        }
    }
}

/// Records a CLI parsing error in the diagnostic buffer and returns `Err`.
fn record_cli_error(error: CliError) -> Result<CliValues, CliError> {
    let diagnostic = error.to_diagnostic();
    let mut diagnostics = CLI_DIAGNOSTICS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    diagnostics.push(diagnostic);
    Err(error)
}

/// Creates and records an audit event for a successful CLI parse.
fn record_cli_audit(values: &CliValues) {
    let timestamp = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
    let mut metadata = JsonMap::new();
    metadata.insert(
        "event.kind".into(),
        Value::String(CLI_AUDIT_KIND.to_string()),
    );
    metadata.insert("event.domain".into(), Value::String(CLI_DOMAIN.to_string()));
    metadata.insert(
        "cli.command".into(),
        values
            .command
            .clone()
            .map(Value::String)
            .unwrap_or(Value::Null),
    );
    metadata.insert(
        "cli.flags".into(),
        Value::Array(values.flags.iter().cloned().map(Value::String).collect()),
    );
    let args = values
        .args
        .iter()
        .map(|(key, value)| (key.clone(), Value::String(value.clone())))
        .collect::<JsonMap<_, _>>();
    metadata.insert("cli.args".into(), Value::Object(args));
    let envelope = AuditEnvelope::from_parts(metadata, None, None, Some("cli".into()));
    let event = AuditEvent::new(timestamp, envelope);
    let mut events = CLI_AUDIT_EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    events.push(event);
}

/// Creates a [`CliError`] for an unknown flag with a hint listing valid flags.
fn unknown_flag_error(flag_name: &str, index: &CliSpecIndex) -> CliError {
    let mut error = CliError::new(
        CliErrorKind::UnknownFlag,
        format!("未知のフラグが指定されました: {flag_name}"),
    );
    if !index.flags.is_empty() {
        let hints = index
            .flags
            .keys()
            .map(|name| format!("--{name}"))
            .collect::<Vec<_>>()
            .join(", ");
        error = error.with_hint(format!("利用可能なフラグ: {hints}"));
    }
    error
}

/// Creates a [`CliError`] for an unknown subcommand with a hint listing valid subcommands.
fn unknown_command_error(command: &str, index: &CliSpecIndex) -> CliError {
    let mut error = CliError::new(
        CliErrorKind::UnknownCommand,
        format!("未知のサブコマンドが指定されました: {command}"),
    );
    if !index.commands.is_empty() {
        let hints = index
            .commands
            .keys()
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        error = error.with_hint(format!("利用可能なサブコマンド: {hints}"));
    }
    error
}

/// Creates a [`CliErrorKind::MissingArgument`] error for the missing argument.
fn missing_argument_error(name: &str) -> CliError {
    CliError::new(
        CliErrorKind::MissingArgument,
        format!("必須引数が不足しています: {name}"),
    )
}

#[cfg(test)]
mod typed_cli_tests {
    use super::*;

    #[test]
    fn typed_flag_command_parses_boolean_flags() {
        let decoder = typed_flag("verbose", "verbose output");
        let command = typed_command("reml", "compiler", decoder);
        assert_eq!(parse_typed_bool(&command, Vec::<String>::new()), Ok(false));
        assert_eq!(
            parse_typed_bool(&command, vec!["--verbose".into()]),
            Ok(true)
        );
    }

    #[test]
    fn typed_flag_command_maps_unknown_input_to_a_cli_error() {
        let command = typed_command("reml", "compiler", typed_flag("verbose", "verbose"));
        let error = parse_typed_bool(&command, vec!["--unknown".into()]).unwrap_err();
        assert_eq!(error.kind, CliErrorKind::UnknownFlag);
        let error = parse_typed_bool(&command, vec!["positional".into()]).unwrap_err();
        assert_eq!(error.kind, CliErrorKind::ValueParseFailed);
    }

    #[test]
    fn cloned_typed_carrier_outlives_inputs() {
        let decoder = typed_flag(String::from("verbose"), String::from("verbose output"));
        let command = typed_command(String::from("reml"), String::from("compiler"), decoder);
        let retained = command.clone();
        drop(command);
        assert_eq!(
            parse_typed_bool(&retained, vec!["--verbose".into()]),
            Ok(true)
        );
    }
}
