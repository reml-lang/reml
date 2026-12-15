//! Converts operator precedence DSL declarations to runtime tables.
//!
//! Collects precedence, associativity, and operator tokens from the OpBuilder DSL
//! and converts them to the runtime `OpTable` and RunConfig extension JSON.

use crate::run_config::RunConfigExtensionValue;
use indexmap::IndexMap;
use serde_json::{json, Value};
use std::fmt;

/// Fixity symbols used by the DSL.
///
/// Specifies the form and associativity of operators in precedence declarations.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::FixitySymbol;
///
/// let fixity = FixitySymbol::Prefix;
/// assert_eq!(fixity.keyword(), ":prefix");
/// ```
///
/// # Notes
///
/// - Values can be copied without transferring ownership.
/// - The type is stateless, so shared access is thread-safe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FixitySymbol {
    /// Prefix operator.
    Prefix,
    /// Postfix operator.
    Postfix,
    /// Left-associative infix operator.
    InfixLeft,
    /// Right-associative infix operator.
    InfixRight,
    /// Non-associative infix operator.
    InfixNonassoc,
    /// Ternary operator with an opening and middle token.
    Ternary,
}

impl FixitySymbol {
    /// Returns the DSL keyword spelling.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::parse::FixitySymbol;
    ///
    /// assert_eq!(FixitySymbol::InfixLeft.keyword(), ":infix_left");
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned string has static storage.
    /// - `FixitySymbol` can be copied without transferring ownership.
    pub fn keyword(self) -> &'static str {
        match self {
            FixitySymbol::Prefix => ":prefix",
            FixitySymbol::Postfix => ":postfix",
            FixitySymbol::InfixLeft => ":infix_left",
            FixitySymbol::InfixRight => ":infix_right",
            FixitySymbol::InfixNonassoc => ":infix_nonassoc",
            FixitySymbol::Ternary => ":ternary",
        }
    }

    /// Returns a label for internal error messages.
    fn label(self) -> &'static str {
        match self {
            FixitySymbol::Prefix => "prefix",
            FixitySymbol::Postfix => "postfix",
            FixitySymbol::InfixLeft => "infix_left",
            FixitySymbol::InfixRight => "infix_right",
            FixitySymbol::InfixNonassoc => "infix_nonassoc",
            FixitySymbol::Ternary => "ternary",
        }
    }
}

/// Collects `builder.level(...)` declarations in the OpBuilder DSL.
///
/// Groups fixity and operator tokens by precedence into an `OpTable`.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::{FixitySymbol, OpBuilder};
///
/// let mut builder = OpBuilder::new();
/// builder
///     .level(70, FixitySymbol::InfixLeft, ["+", "-"])
///     .unwrap();
/// let table = builder.build().unwrap();
/// assert_eq!(table.levels().len(), 1);
/// ```
///
/// # Notes
///
/// - `OpBuilder` owns the collected tokens.
#[derive(Debug, Clone, Default)]
pub struct OpBuilder {
    /// Definitions at each precedence.
    levels: IndexMap<i64, LevelDefinition>,
}

impl OpBuilder {
    /// Creates a builder.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::parse::OpBuilder;
    ///
    /// let builder = OpBuilder::new();
    /// let _ = builder;
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the new builder.
    /// - `OpBuilder` contains no mutable references.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a declaration such as `builder.level(priority, :fixity, ["+"])`.
    ///
    /// Additional declarations at the same `priority` must use the same `fixity`.
    /// The `:ternary` fixity requires exactly two tokens, one opening and one middle token.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::parse::{FixitySymbol, OpBuilder};
    ///
    /// let mut builder = OpBuilder::new();
    /// builder
    ///     .level(70, FixitySymbol::InfixLeft, ["+", "-"])
    ///     .unwrap();
    /// ```
    ///
    /// # Errors
    ///
    /// - Returns `OpBuilderErrorKind::LevelConflict` for a different `fixity` at the same precedence.
    /// - Returns `OpBuilderErrorKind::EmptyTokenList` for an empty token list.
    /// - Returns `OpBuilderErrorKind::InvalidTernaryTokenCount` if `:ternary` has other than two tokens.
    ///
    /// # Notes
    ///
    /// - The builder takes ownership of the supplied tokens.
    pub fn level<T, S>(
        &mut self,
        priority: i64,
        fixity: FixitySymbol,
        tokens: T,
    ) -> Result<&mut Self, OpBuilderError>
    where
        T: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let values = tokens.into_iter().map(Into::into).collect::<Vec<String>>();
        match self.levels.entry(priority) {
            indexmap::map::Entry::Occupied(mut entry) => {
                let existing = entry.get_mut();
                if existing.fixity != fixity {
                    return Err(OpBuilderErrorKind::LevelConflict {
                        priority,
                        existing: existing.fixity,
                        incoming: fixity,
                    }
                    .into());
                }
                existing.add_tokens(fixity, values)?;
            }
            indexmap::map::Entry::Vacant(entry) => {
                entry.insert(LevelDefinition::new(fixity, values)?);
            }
        }
        Ok(self)
    }

    /// Finalizes the precedence levels into a runtime table.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::parse::{FixitySymbol, OpBuilder};
    ///
    /// let mut builder = OpBuilder::new();
    /// builder
    ///     .level(70, FixitySymbol::InfixLeft, ["+", "-"])
    ///     .unwrap();
    /// let table = builder.build().unwrap();
    /// assert_eq!(table.levels().len(), 1);
    /// ```
    ///
    /// # Errors
    ///
    /// Currently returns `Ok` in every case. The `Result` return type allows future errors.
    ///
    /// # Notes
    ///
    /// - The caller owns the returned `OpTable`.
    pub fn build(self) -> Result<OpTable, OpBuilderError> {
        let mut entries = self
            .levels
            .into_iter()
            .enumerate()
            .map(|(order, (priority, level))| LevelWithOrder {
                priority,
                order,
                level,
            })
            .collect::<Vec<_>>();
        entries.sort_by(|a, b| b.priority.cmp(&a.priority).then(a.order.cmp(&b.order)));
        let levels = entries
            .into_iter()
            .map(|entry| entry.level.into_level(entry.priority))
            .collect();
        Ok(OpTable { levels })
    }
}

/// Preserves precedence and registration order for stable sorting.
struct LevelWithOrder {
    priority: i64,
    order: usize,
    level: LevelDefinition,
}

#[derive(Debug, Clone)]
/// Stores the fixity and token definitions for one precedence level.
struct LevelDefinition {
    fixity: FixitySymbol,
    operators: OperatorCollection,
}

impl LevelDefinition {
    /// Creates a level definition from fixity and tokens.
    fn new(fixity: FixitySymbol, tokens: Vec<String>) -> Result<Self, OpBuilderError> {
        Ok(Self {
            fixity,
            operators: OperatorCollection::new(fixity, tokens)?,
        })
    }

    /// Appends tokens to the existing level.
    fn add_tokens(
        &mut self,
        fixity: FixitySymbol,
        tokens: Vec<String>,
    ) -> Result<(), OpBuilderError> {
        self.operators.extend(fixity, tokens)
    }

    /// Converts to an `OpLevel` with its precedence.
    fn into_level(self, priority: i64) -> OpLevel {
        OpLevel {
            priority,
            fixity: self.fixity,
            operators: self.operators.into_specs(),
        }
    }
}

#[derive(Debug, Clone)]
/// Internal token storage by fixity.
enum OperatorCollection {
    /// Prefix, postfix, or infix token list.
    Operators(Vec<String>),
    /// Opening and middle tokens for a ternary operator.
    Ternary(Vec<TernaryToken>),
}

impl OperatorCollection {
    /// Initializes token storage for the given fixity.
    fn new(fixity: FixitySymbol, tokens: Vec<String>) -> Result<Self, OpBuilderError> {
        match fixity {
            FixitySymbol::Ternary => Ok(Self::Ternary(vec![TernaryToken::try_from(tokens)?])),
            _ => {
                if tokens.is_empty() {
                    Err(OpBuilderErrorKind::EmptyTokenList { fixity }.into())
                } else {
                    Ok(Self::Operators(tokens))
                }
            }
        }
    }

    /// Extends the token storage according to the fixity.
    fn extend(&mut self, fixity: FixitySymbol, tokens: Vec<String>) -> Result<(), OpBuilderError> {
        match (fixity, self) {
            (FixitySymbol::Ternary, OperatorCollection::Ternary(existing)) => {
                existing.push(TernaryToken::try_from(tokens)?);
            }
            (FixitySymbol::Ternary, OperatorCollection::Operators(_)) => {
                unreachable!("OpBuilder level fixity mismatch should be caught earlier");
            }
            (_, OperatorCollection::Operators(existing)) => {
                if tokens.is_empty() {
                    return Err(OpBuilderErrorKind::EmptyTokenList { fixity }.into());
                }
                existing.extend(tokens);
            }
            (_, OperatorCollection::Ternary(_)) => {
                unreachable!("OpBuilder level fixity mismatch should be caught earlier");
            }
        }
        Ok(())
    }

    /// Converts the collected tokens to `OperatorSpec` values.
    fn into_specs(self) -> Vec<OperatorSpec> {
        match self {
            OperatorCollection::Operators(tokens) => {
                tokens.into_iter().map(OperatorSpec::token).collect()
            }
            OperatorCollection::Ternary(tokens) => tokens
                .into_iter()
                .map(|token| OperatorSpec::Ternary {
                    head: token.head,
                    mid: token.mid,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone)]
/// Holds the opening and middle tokens of a ternary operator.
struct TernaryToken {
    head: String,
    mid: String,
}

impl TryFrom<Vec<String>> for TernaryToken {
    type Error = OpBuilderError;

    /// Converts two tokens into a ternary operator definition.
    fn try_from(tokens: Vec<String>) -> Result<Self, Self::Error> {
        if tokens.len() != 2 {
            return Err(OpBuilderErrorKind::InvalidTernaryTokenCount {
                actual: tokens.len(),
            }
            .into());
        }
        let mut iter = tokens.into_iter();
        let head = iter.next().unwrap();
        let mid = iter.next().unwrap();
        Ok(Self { head, mid })
    }
}

/// Precedence level declared by `builder.level`.
///
/// Holds a fixity and a set of operators in an `OpTable`.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::{FixitySymbol, OpBuilder};
///
/// let mut builder = OpBuilder::new();
/// builder
///     .level(20, FixitySymbol::InfixLeft, ["+"])
///     .unwrap();
/// let table = builder.build().unwrap();
/// let level = &table.levels()[0];
/// assert_eq!(level.priority, 20);
/// ```
///
/// # Notes
///
/// - Borrow an `OpLevel` from the `OpTable` to inspect it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpLevel {
    /// Precedence, with higher numbers binding more tightly.
    pub priority: i64,
    /// Operator fixity.
    pub fixity: FixitySymbol,
    /// Operator token definitions.
    pub operators: Vec<OperatorSpec>,
}

/// Result of `OpBuilder.build()`.
///
/// Stores `OpLevel` values in descending precedence order.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::{FixitySymbol, OpBuilder};
///
/// let mut builder = OpBuilder::new();
/// builder
///     .level(10, FixitySymbol::Prefix, ["-"])
///     .unwrap()
///     .level(30, FixitySymbol::InfixLeft, ["*"])
///     .unwrap();
/// let table = builder.build().unwrap();
/// assert_eq!(table.levels()[0].priority, 30);
/// ```
///
/// # Notes
///
/// - The caller owns the `OpTable`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpTable {
    /// Levels ordered by precedence.
    levels: Vec<OpLevel>,
}

impl OpTable {
    /// Returns precedence levels from highest to lowest.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::parse::{FixitySymbol, OpBuilder};
    ///
    /// let mut builder = OpBuilder::new();
    /// builder
    ///     .level(10, FixitySymbol::Prefix, ["-"])
    ///     .unwrap();
    /// let table = builder.build().unwrap();
    /// assert_eq!(table.levels().len(), 1);
    /// ```
    ///
    /// # Notes
    ///
    /// - The slice borrows `self`.
    pub fn levels(&self) -> &[OpLevel] {
        &self.levels
    }

    /// Creates a JSON-compatible value for RunConfig.extensions["parse"].
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::parse::{FixitySymbol, OpBuilder};
    ///
    /// let mut builder = OpBuilder::new();
    /// builder
    ///     .level(50, FixitySymbol::InfixLeft, ["+"])
    ///     .unwrap();
    /// let table = builder.build().unwrap();
    /// let ext = table.to_run_config_extension();
    /// assert!(ext.contains_key("operator_table"));
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the JSON object.
    pub fn to_run_config_extension(&self) -> RunConfigExtensionValue {
        let levels = self
            .levels
            .iter()
            .map(|lvl| {
                let mut obj = serde_json::Map::new();
                obj.insert("priority".into(), json!(lvl.priority));
                obj.insert(
                    "fixity".into(),
                    json!(match lvl.fixity {
                        FixitySymbol::Prefix => "prefix",
                        FixitySymbol::Postfix => "postfix",
                        FixitySymbol::InfixLeft => "infix_left",
                        FixitySymbol::InfixRight => "infix_right",
                        FixitySymbol::InfixNonassoc => "infix_nonassoc",
                        FixitySymbol::Ternary => "ternary",
                    }),
                );
                let operators = lvl
                    .operators
                    .iter()
                    .map(|op| match op {
                        OperatorSpec::Token(t) => Value::String(t.clone()),
                        OperatorSpec::Ternary { head, mid } => Value::Array(vec![
                            Value::String(head.clone()),
                            Value::String(mid.clone()),
                        ]),
                    })
                    .collect();
                obj.insert("operators".into(), Value::Array(operators));
                Value::Object(obj)
            })
            .collect();
        let mut ext = RunConfigExtensionValue::new();
        ext.insert("operator_table".into(), Value::Array(levels));
        ext
    }
}

/// Kind of operator token specification.
///
/// Represents a single prefix, postfix, or infix token, or a ternary token pair.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::OperatorSpec;
///
/// let spec = OperatorSpec::Token("+".into());
/// assert!(matches!(spec, OperatorSpec::Token(_)));
/// ```
///
/// # Notes
///
/// - `OperatorSpec` owns its tokens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OperatorSpec {
    /// Single-token operator.
    Token(String),
    /// Opening and middle tokens for a ternary operator.
    Ternary { head: String, mid: String },
}

impl OperatorSpec {
    /// Creates a single-token operator definition.
    fn token(value: String) -> Self {
        Self::Token(value)
    }
}

/// Error from the OpBuilder DSL.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::{FixitySymbol, OpBuilder, OpBuilderErrorKind};
///
/// let mut builder = OpBuilder::new();
/// builder.level(10, FixitySymbol::Prefix, ["-"]).unwrap();
/// let err = builder.level(10, FixitySymbol::Postfix, ["!"]).unwrap_err();
/// assert!(matches!(err.kind(), OpBuilderErrorKind::LevelConflict { .. }));
/// ```
///
/// # Notes
///
/// - The caller owns the error value.
#[derive(Debug, Clone)]
pub struct OpBuilderError {
    kind: OpBuilderErrorKind,
}

impl OpBuilderError {
    /// Returns the error kind.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::parse::{FixitySymbol, OpBuilder, OpBuilderErrorKind};
    ///
    /// let mut builder = OpBuilder::new();
    /// builder.level(10, FixitySymbol::Prefix, ["-"]).unwrap();
    /// let err = builder.level(10, FixitySymbol::Postfix, ["!"]).unwrap_err();
    /// assert!(matches!(err.kind(), OpBuilderErrorKind::LevelConflict { .. }));
    /// ```
    ///
    /// # Notes
    ///
    /// - Returned references borrow `self`.
    pub fn kind(&self) -> &OpBuilderErrorKind {
        &self.kind
    }
}

impl fmt::Display for OpBuilderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.kind)
    }
}

impl std::error::Error for OpBuilderError {}

impl From<OpBuilderErrorKind> for OpBuilderError {
    fn from(kind: OpBuilderErrorKind) -> Self {
        Self { kind }
    }
}

/// Error kind.
///
/// Common validation failures for OpBuilder inputs.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::{FixitySymbol, OpBuilder, OpBuilderErrorKind};
///
/// let mut builder = OpBuilder::new();
/// let err = builder.level(1, FixitySymbol::Ternary, ["?"]).unwrap_err();
/// assert!(matches!(
///     err.kind(),
///     OpBuilderErrorKind::InvalidTernaryTokenCount { .. }
/// ));
/// ```
///
/// # Notes
///
/// - `OpBuilderErrorKind` is a small non-Copy value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpBuilderErrorKind {
    /// Different fixities were declared at the same precedence.
    LevelConflict {
        priority: i64,
        existing: FixitySymbol,
        incoming: FixitySymbol,
    },
    /// An empty token list was supplied.
    EmptyTokenList { fixity: FixitySymbol },
    /// The ternary operator had the wrong number of tokens.
    InvalidTernaryTokenCount { actual: usize },
}

impl fmt::Display for OpBuilderErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpBuilderErrorKind::LevelConflict {
                priority,
                existing,
                incoming,
            } => write!(
                f,
                "priority {} already uses `{}` fixity and cannot be redeclared as `{}`",
                priority,
                existing.label(),
                incoming.label()
            ),
            OpBuilderErrorKind::EmptyTokenList { fixity } => write!(
                f,
                "`{}` fixity requires at least one operator token",
                fixity.keyword()
            ),
            OpBuilderErrorKind::InvalidTernaryTokenCount { actual } => write!(
                f,
                "`:ternary` fixity requires exactly two tokens (head/mid), got {}",
                actual
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_tokens_with_same_fixity() {
        let mut builder = OpBuilder::new();
        builder
            .level(70, FixitySymbol::InfixLeft, ["+", "-"])
            .unwrap();
        builder.level(70, FixitySymbol::InfixLeft, ["*"]).unwrap();
        let table = builder.build().unwrap();
        assert_eq!(table.levels().len(), 1);
        let level = &table.levels()[0];
        assert_eq!(level.priority, 70);
        assert_eq!(level.fixity, FixitySymbol::InfixLeft);
        assert_eq!(
            level.operators,
            vec![
                OperatorSpec::Token("+".into()),
                OperatorSpec::Token("-".into()),
                OperatorSpec::Token("*".into())
            ]
        );
    }

    #[test]
    fn detects_conflicting_fixity() {
        let mut builder = OpBuilder::new();
        builder.level(10, FixitySymbol::Prefix, ["-"]).unwrap();
        let err = builder.level(10, FixitySymbol::Postfix, ["!"]).unwrap_err();
        assert!(matches!(
            err.kind(),
            OpBuilderErrorKind::LevelConflict { priority: 10, .. }
        ));
    }

    #[test]
    fn enforces_ternary_pair() {
        let mut builder = OpBuilder::new();
        let err = builder.level(5, FixitySymbol::Ternary, ["?"]).unwrap_err();
        assert!(matches!(
            err.kind(),
            OpBuilderErrorKind::InvalidTernaryTokenCount { actual: 1 }
        ));
    }

    #[test]
    fn build_orders_by_priority_desc() {
        let mut builder = OpBuilder::new();
        builder
            .level(40, FixitySymbol::InfixLeft, ["+", "-"])
            .unwrap()
            .level(80, FixitySymbol::Prefix, ["-"])
            .unwrap()
            .level(60, FixitySymbol::InfixLeft, ["*", "/"])
            .unwrap();
        let table = builder.build().unwrap();
        let priorities = table
            .levels()
            .iter()
            .map(|level| level.priority)
            .collect::<Vec<_>>();
        assert_eq!(priorities, vec![80, 60, 40]);
    }
}
