//! Document trees and rendering for pretty-printing.
//!
//! Use [`Doc`] to assemble a layout and [`render`] to fit it to a display width.
//! Use [`CstPrinter`] to build a document from a concrete syntax tree.

use unicode_width::UnicodeWidthStr;

use super::Str;
use crate::parse::cst::{CstChild, CstNode, Token as CstToken, Trivia, TriviaKind};

/// Document tree for pretty-printing.
///
/// Combine `Doc` values into a layout and use [`render`] to fit the width.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::{concat, group, nest, render, softline, text, Doc};
///
/// let doc: Doc = group(concat(
///     text("let"),
///     nest(2, concat(softline(), text("x = 1"))),
/// ));
/// assert_eq!(render(doc, 10), "let x = 1");
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Doc {
    /// Emits literal text.
    Text(String),
    /// Always emits a line break.
    Line,
    /// Emits a space or a line break depending on the group layout.
    Softline,
    /// Concatenates two documents in order.
    Concat(Box<Doc>, Box<Doc>),
    /// Increases the indent after line breaks.
    Nest(usize, Box<Doc>),
    /// Attempts to render the group on one line.
    Group(Box<Doc>),
}

/// Default printer that builds a `Doc` from a concrete syntax tree.
///
/// Preserves token and trivia text and concatenates it in source order.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::cst::CstNode;
/// use reml_runtime::text::{render, CstPrinter};
///
/// let printer = CstPrinter::new();
/// let doc = printer.doc(&CstNode::empty());
/// assert_eq!(render(doc, 80), "");
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct CstPrinter;

impl CstPrinter {
    /// Creates the default printer.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::parse::cst::CstNode;
    /// use reml_runtime::text::{render, CstPrinter};
    ///
    /// let printer = CstPrinter::new();
    /// let doc = printer.doc(&CstNode::empty());
    /// assert_eq!(render(doc, 80), "");
    /// ```
    pub fn new() -> Self {
        Self
    }

    /// Builds a `Doc` from a concrete syntax tree.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::parse::cst::CstNode;
    /// use reml_runtime::text::{render, CstPrinter};
    ///
    /// let printer = CstPrinter::new();
    /// let doc = printer.doc(&CstNode::empty());
    /// assert_eq!(render(doc, 80), "");
    /// ```
    pub fn doc(&self, node: &CstNode) -> Doc {
        self.doc_from_node(node)
    }

    /// Converts a concrete syntax tree node to a `Doc`.
    fn doc_from_node(&self, node: &CstNode) -> Doc {
        let mut docs = Vec::new();
        self.extend_trivia_docs(&mut docs, &node.trivia_leading);
        for child in node.children.iter() {
            docs.push(self.doc_from_child(child));
        }
        self.extend_trivia_docs(&mut docs, &node.trivia_trailing);
        concat_all(docs)
    }

    /// Builds a `Doc` from syntax tree children.
    fn doc_from_child(&self, child: &CstChild) -> Doc {
        match child {
            CstChild::Node(node) => self.doc_from_node(node),
            CstChild::Token(token) => self.doc_from_token(token),
        }
    }

    /// Converts the literal token text to a `Doc`.
    fn doc_from_token(&self, token: &CstToken) -> Doc {
        text(token.text.as_str())
    }

    /// Appends trivia to the document.
    fn extend_trivia_docs(&self, docs: &mut Vec<Doc>, trivia: &[Trivia]) {
        for entry in trivia.iter() {
            docs.push(self.doc_from_trivia(entry));
        }
    }

    /// Converts the literal trivia text to a `Doc`.
    fn doc_from_trivia(&self, trivia: &Trivia) -> Doc {
        match trivia.kind {
            TriviaKind::Whitespace | TriviaKind::Comment | TriviaKind::Layout => {
                text(trivia.text.as_str())
            }
        }
    }
}

/// Creates a concrete syntax tree printer.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::cst::CstNode;
/// use reml_runtime::text::{cst_printer, render};
///
/// let printer = cst_printer();
/// let doc = printer.doc(&CstNode::empty());
/// assert_eq!(render(doc, 80), "");
/// ```
pub fn cst_printer() -> CstPrinter {
    CstPrinter::new()
}

/// Builds a `Doc` from a concrete syntax tree.
///
/// # Examples
///
/// ```
/// use reml_runtime::parse::cst::CstNode;
/// use reml_runtime::text::{cst_doc, cst_printer, render};
///
/// let doc = cst_doc(cst_printer(), &CstNode::empty());
/// assert_eq!(render(doc, 80), "");
/// ```
pub fn cst_doc(printer: CstPrinter, node: &CstNode) -> Doc {
    printer.doc(node)
}

/// Layout mode used during rendering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Flat,
    Break,
}

/// Stack frame for a document segment being rendered.
#[derive(Clone, Debug)]
struct DocFrame {
    indent: usize,
    mode: Mode,
    doc: Doc,
}

/// Builds a literal text document.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::{render, text};
///
/// let doc = text("hello");
/// assert_eq!(render(doc, 10), "hello");
/// ```
pub fn text(value: impl Into<String>) -> Doc {
    Doc::Text(value.into())
}

/// Builds a document node that always emits a line break.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::{concat, line, render, text};
///
/// let doc = concat(text("a"), concat(line(), text("b")));
/// assert_eq!(render(doc, 10), "a\nb");
/// ```
pub fn line() -> Doc {
    Doc::Line
}

/// Builds a document node that can break within a group.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::{concat, group, nest, render, softline, text};
///
/// let doc = group(concat(text("a"), nest(2, concat(softline(), text("b")))));
/// assert_eq!(render(doc.clone(), 10), "a b");
/// assert_eq!(render(doc, 1), "a\n  b");
/// ```
pub fn softline() -> Doc {
    Doc::Softline
}

/// Groups a document.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::{concat, group, render, softline, text};
///
/// let doc = group(concat(text("a"), concat(softline(), text("b"))));
/// assert_eq!(render(doc, 10), "a b");
/// ```
pub fn group(doc: Doc) -> Doc {
    Doc::Group(Box::new(doc))
}

/// Increases the indentation after line breaks.
///
/// Treats negative indentation as zero.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::{concat, line, nest, render, text};
///
/// let doc = concat(text("a"), nest(2, concat(line(), text("b"))));
/// assert_eq!(render(doc, 10), "a\n  b");
/// ```
pub fn nest(indent: i64, doc: Doc) -> Doc {
    let indent = indent.max(0) as usize;
    Doc::Nest(indent, Box::new(doc))
}

/// Concatenates two documents.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::{concat, render, text};
///
/// let doc = concat(text("a"), text("b"));
/// assert_eq!(render(doc, 10), "ab");
/// ```
pub fn concat(left: Doc, right: Doc) -> Doc {
    Doc::Concat(Box::new(left), Box::new(right))
}

/// Concatenates documents from left to right.
fn concat_all(mut docs: Vec<Doc>) -> Doc {
    if docs.is_empty() {
        return text("");
    }
    while docs.len() > 1 {
        let mut next = Vec::with_capacity(docs.len().div_ceil(2));
        let mut iter = docs.into_iter();
        while let Some(left) = iter.next() {
            next.push(match iter.next() {
                Some(right) => concat(left, right),
                None => left,
            });
        }
        docs = next;
    }
    docs.pop().expect("non-empty balanced concat")
}

/// Renders the document at the requested width.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::{concat, group, nest, render, softline, text};
///
/// let doc = group(concat(text("let"), nest(2, concat(softline(), text("x = 1")))));
/// assert_eq!(render(doc.clone(), 10), "let x = 1");
/// assert_eq!(render(doc, 5), "let\n  x = 1");
/// ```
///
/// # Notes
///
/// - Consumes the `Doc`. The caller owns the returned `String`.
/// - Borrows text in `Doc::Text` only while rendering.
/// - Rendering separate clones concurrently is safe because they share no state.
/// - Treats negative width as zero and measures width in Unicode grapheme columns.
pub fn render(doc: Doc, width: i64) -> String {
    let width = width.max(0) as usize;
    let mut output = String::new();
    let mut stack = vec![DocFrame {
        indent: 0,
        mode: Mode::Break,
        doc,
    }];
    let mut column = 0usize;

    while let Some(frame) = stack.pop() {
        match frame.doc {
            Doc::Text(value) => {
                column += text_width(&value);
                output.push_str(&value);
            }
            Doc::Line => {
                output.push('\n');
                push_indent(&mut output, frame.indent);
                column = frame.indent;
            }
            Doc::Softline => match frame.mode {
                Mode::Flat => {
                    output.push(' ');
                    column += 1;
                }
                Mode::Break => {
                    output.push('\n');
                    push_indent(&mut output, frame.indent);
                    column = frame.indent;
                }
            },
            Doc::Concat(left, right) => {
                stack.push(DocFrame {
                    indent: frame.indent,
                    mode: frame.mode,
                    doc: *right,
                });
                stack.push(DocFrame {
                    indent: frame.indent,
                    mode: frame.mode,
                    doc: *left,
                });
            }
            Doc::Nest(indent, doc) => {
                let indent = frame.indent.saturating_add(indent);
                stack.push(DocFrame {
                    indent,
                    mode: frame.mode,
                    doc: *doc,
                });
            }
            Doc::Group(doc) => {
                let doc = *doc;
                let mut trial = stack.clone();
                trial.push(DocFrame {
                    indent: frame.indent,
                    mode: Mode::Flat,
                    doc: doc.clone(),
                });
                let remaining = width as isize - column as isize;
                let flat = fits(remaining, &trial);
                stack.push(DocFrame {
                    indent: frame.indent,
                    mode: if flat { Mode::Flat } else { Mode::Break },
                    doc,
                });
            }
        }
    }

    output
}

/// Checks whether the existing stack fits on one line.
fn fits(remaining: isize, stack: &[DocFrame]) -> bool {
    let mut remaining = remaining;
    let mut stack = stack.to_vec();

    while let Some(frame) = stack.pop() {
        if remaining < 0 {
            return false;
        }
        match frame.doc {
            Doc::Text(value) => {
                remaining -= text_width(&value) as isize;
            }
            Doc::Line => return true,
            Doc::Softline => match frame.mode {
                Mode::Flat => remaining -= 1,
                Mode::Break => return true,
            },
            Doc::Concat(left, right) => {
                stack.push(DocFrame {
                    indent: frame.indent,
                    mode: frame.mode,
                    doc: *right,
                });
                stack.push(DocFrame {
                    indent: frame.indent,
                    mode: frame.mode,
                    doc: *left,
                });
            }
            Doc::Nest(indent, doc) => {
                let indent = frame.indent.saturating_add(indent);
                stack.push(DocFrame {
                    indent,
                    mode: frame.mode,
                    doc: *doc,
                });
            }
            Doc::Group(doc) => {
                stack.push(DocFrame {
                    indent: frame.indent,
                    mode: frame.mode,
                    doc: *doc,
                });
            }
        }
        if remaining < 0 {
            return false;
        }
    }

    true
}

/// Computes a string's display width by Unicode grapheme cluster.
fn text_width(value: &str) -> usize {
    let str_ref = Str::from(value);
    str_ref
        .iter_graphemes()
        .map(|grapheme| UnicodeWidthStr::width(grapheme).max(1))
        .sum()
}

/// Appends the requested number of indentation spaces.
fn push_indent(output: &mut String, indent: usize) {
    if indent == 0 {
        return;
    }
    output.push_str(&" ".repeat(indent));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_group_uses_flat_layout_when_it_fits() {
        let doc = group(concat(
            text("let"),
            nest(2, concat(softline(), text("x = 1"))),
        ));
        assert_eq!(render(doc.clone(), 10), "let x = 1");
        assert_eq!(render(doc, 5), "let\n  x = 1");
    }

    #[test]
    fn std_text_pretty_extension_lane_root() {
        let doc = group(concat(
            text("let"),
            nest(2, concat(softline(), text("x = 1"))),
        ));
        let rendered = render(doc, 5);
        assert_eq!(rendered, "let\n  x = 1");
    }
}
