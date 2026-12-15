//! Concrete syntax trees and trivia associated with parser output.
//!
//! Records parser combinator tokens as a tree of nodes with associated trivia.
//! Use [`CstBuilder`] to build a tree and [`CstNode`] or [`CstOutput`] to inspect it.

use crate::text::String as TextString;

use super::{InputPosition, Span};

/// Kind of trivia.
///
/// Classifies layout, comments, and other elements outside the main parse.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::TriviaKind;
///
/// let kind = TriviaKind::Whitespace;
/// assert_eq!(kind, TriviaKind::Whitespace);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TriviaKind {
    /// Whitespace such as spaces or line breaks.
    Whitespace,
    /// Line or block comments.
    Comment,
    /// Trivia from layout, such as line breaks or indentation.
    Layout,
}

/// Trivia contents and source span.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::{InputPosition, Span, Trivia, TriviaKind};
/// use reml_runtime::text::String as TextString;
///
/// let pos = InputPosition { byte: 0, line: 1, column: 1 };
/// let trivia = Trivia {
///     kind: TriviaKind::Whitespace,
///     text: TextString::from_slice(" "),
///     span: Span::new(pos, pos),
/// };
/// assert_eq!(trivia.kind, TriviaKind::Whitespace);
/// ```
///
/// # Notes
///
/// - This value owns `text` and `span`.
/// - The result contains no references that tie its lifetime to `self`.
/// - Access through shared references is thread-safe because there is no internal shared state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trivia {
    /// Kind of trivia.
    pub kind: TriviaKind,
    /// Original source text.
    pub text: TextString,
    /// Span in the original input.
    pub span: Span,
}

/// Token stored in a CST.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::{CstToken as Token, InputPosition, Span};
/// use reml_runtime::text::String as TextString;
///
/// let pos = InputPosition { byte: 0, line: 1, column: 1 };
/// let token = Token {
///     kind: TextString::from_slice("ident"),
///     text: TextString::from_slice("x"),
///     span: Span::new(pos, pos),
/// };
/// assert_eq!(token.text.as_str(), "x");
/// ```
///
/// # Notes
///
/// - This value owns `kind`, `text`, and `span`.
/// - The result contains no references that tie its lifetime to `self`.
/// - Access through shared references is thread-safe because there is no internal shared state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    /// Token kind name.
    pub kind: TextString,
    /// Original token text.
    pub text: TextString,
    /// Span in the original input.
    pub span: Span,
}

/// Child of a CST node.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::{CstChild, CstNode};
///
/// let node = CstNode::empty();
/// let child = CstChild::Node(Box::new(node));
/// assert!(matches!(child, CstChild::Node(_)));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CstChild {
    /// Child node.
    Node(Box<CstNode>),
    /// Token.
    Token(Token),
}

/// Node in a concrete syntax tree.
///
/// Holds a `kind`, `children`, leading and trailing trivia, and a source span.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::CstNode;
///
/// let node = CstNode::empty();
/// assert_eq!(node.kind.as_str(), "empty");
/// ```
///
/// # Notes
///
/// - The node owns its children.
/// - The result contains no references that tie its lifetime to `self`.
/// - Access through shared references is thread-safe because there is no internal shared state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CstNode {
    /// Node kind name.
    pub kind: TextString,
    /// Ordered children.
    pub children: Vec<CstChild>,
    /// Trivia attached to the start of the node.
    pub trivia_leading: Vec<Trivia>,
    /// Trivia attached to the end of the node.
    pub trivia_trailing: Vec<Trivia>,
    /// Span in the input.
    pub span: Span,
}

impl CstNode {
    /// Creates an empty CST node.
    ///
    /// The kind is `"empty"` and the span has zero width.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::parse::CstNode;
    ///
    /// let node = CstNode::empty();
    /// assert_eq!(node.kind.as_str(), "empty");
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the result.
    /// - The result contains no references that tie its lifetime to `self`.
    /// - Access through shared references is thread-safe because there is no internal shared state.
    pub fn empty() -> Self {
        let pos = InputPosition {
            byte: 0,
            line: 1,
            column: 1,
        };
        Self {
            kind: TextString::from("empty"),
            children: Vec::new(),
            trivia_leading: Vec::new(),
            trivia_trailing: Vec::new(),
            span: Span::new(pos, pos),
        }
    }
}

/// Output containing both the AST and CST.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::{CstNode, CstOutput};
///
/// let output = CstOutput {
///     ast: 1usize,
///     cst: CstNode::empty(),
/// };
/// assert_eq!(output.ast, 1);
/// ```
///
/// # Notes
///
/// - This value owns `ast` and `cst`.
/// - The result contains no references that tie its lifetime to `self`.
/// - Access through shared references is thread-safe because there is no internal shared state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CstOutput<T> {
    /// AST produced by parsing.
    pub ast: T,
    /// CST produced by parsing.
    pub cst: CstNode,
}

/// Builder for a concrete syntax tree.
///
/// Takes tokens and trivia and builds the root node.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::{CstBuilder, InputPosition};
///
/// let start = InputPosition { byte: 0, line: 1, column: 1 };
/// let builder = CstBuilder::new(start);
/// let _ = builder;
/// ```
///
/// # Notes
///
/// - The builder owns nodes under construction.
/// - The result contains no references that tie its lifetime to `self`.
/// - Access through shared references is thread-safe because there is no internal shared state.
#[derive(Clone, Debug)]
pub struct CstBuilder {
    /// Stack of completed nodes.
    nodes: Vec<CstNode>,
    /// Stores pending trivia temporarily.
    pending_trivia: Vec<Trivia>,
    /// Start position for the tree.
    start: InputPosition,
    /// End position of the last token.
    end: Option<InputPosition>,
}

impl CstBuilder {
    /// Creates a builder at the given starting position.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::parse::{CstBuilder, InputPosition};
    ///
    /// let start = InputPosition { byte: 0, line: 1, column: 1 };
    /// let builder = CstBuilder::new(start);
    /// let _ = builder;
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the result.
    /// - The result contains no references that tie its lifetime to `self`.
    /// - Access through shared references is thread-safe because there is no internal shared state.
    pub fn new(start: InputPosition) -> Self {
        Self {
            nodes: Vec::new(),
            pending_trivia: Vec::new(),
            start,
            end: None,
        }
    }

    /// Adds a token.
    ///
    /// Attaches pending trivia as leading trivia.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::parse::{CstBuilder, CstToken as Token, InputPosition, Span};
    /// use reml_runtime::text::String as TextString;
    ///
    /// let start = InputPosition { byte: 0, line: 1, column: 1 };
    /// let mut builder = CstBuilder::new(start);
    /// let token = Token {
    ///     kind: TextString::from_slice("ident"),
    ///     text: TextString::from_slice("x"),
    ///     span: Span::new(start, start),
    /// };
    /// builder.push_token(token);
    /// let cst = builder.finish(start);
    /// assert_eq!(cst.children.len(), 1);
    /// ```
    ///
    /// # Notes
    ///
    /// - Takes ownership of `token`.
    /// - The result contains no references that tie its lifetime to `self`.
    /// - Access through shared references is thread-safe because there is no internal shared state.
    pub fn push_token(&mut self, token: Token) {
        let leading = std::mem::take(&mut self.pending_trivia);
        let span = token.span.clone();
        let kind = token.kind.clone();
        self.end = Some(span.end);
        self.nodes.push(CstNode {
            kind,
            children: vec![CstChild::Token(token)],
            trivia_leading: leading,
            trivia_trailing: Vec::new(),
            span,
        });
    }

    /// Adds trivia.
    ///
    /// When `trailing` is true, also adds it as trailing trivia on the previous node.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::parse::{CstBuilder, InputPosition, Span, Trivia, TriviaKind};
    /// use reml_runtime::text::String as TextString;
    ///
    /// let start = InputPosition { byte: 0, line: 1, column: 1 };
    /// let mut builder = CstBuilder::new(start);
    /// let trivia = Trivia {
    ///     kind: TriviaKind::Whitespace,
    ///     text: TextString::from_slice(" "),
    ///     span: Span::new(start, start),
    /// };
    /// builder.push_trivia(trivia, false);
    /// let _ = builder;
    /// ```
    ///
    /// # Notes
    ///
    /// - Takes ownership of `trivia`.
    /// - The result contains no references that tie its lifetime to `self`.
    /// - Access through shared references is thread-safe because there is no internal shared state.
    pub fn push_trivia(&mut self, trivia: Trivia, trailing: bool) {
        if trailing {
            if let Some(last) = self.nodes.last_mut() {
                last.trivia_trailing.push(trivia.clone());
            }
        }
        self.pending_trivia.push(trivia);
    }

    /// Finalizes the nodes and returns the CST root.
    ///
    /// Adds pending trivia to the last node, or to the root's leading trivia if there are no nodes.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::parse::{CstBuilder, InputPosition};
    ///
    /// let start = InputPosition { byte: 0, line: 1, column: 1 };
    /// let builder = CstBuilder::new(start);
    /// let cst = builder.finish(start);
    /// assert_eq!(cst.kind.as_str(), "root");
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the result.
    /// - Uses `fallback_end` when the end position is still unknown.
    /// - Access through shared references is thread-safe because there is no internal shared state.
    pub fn finish(mut self, fallback_end: InputPosition) -> CstNode {
        let mut leading = Vec::new();
        if !self.pending_trivia.is_empty() {
            if let Some(last) = self.nodes.last_mut() {
                last.trivia_trailing.append(&mut self.pending_trivia);
            } else {
                leading = std::mem::take(&mut self.pending_trivia);
            }
        }
        let end = self.end.unwrap_or(fallback_end);
        CstNode {
            kind: TextString::from("root"),
            children: self
                .nodes
                .into_iter()
                .map(|node| CstChild::Node(Box::new(node)))
                .collect(),
            trivia_leading: leading,
            trivia_trailing: Vec::new(),
            span: Span::new(self.start, end),
        }
    }
}
