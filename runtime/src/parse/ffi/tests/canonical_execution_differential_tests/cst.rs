//! Existing CST outputs, rejection cases, and ownership.
use super::*;

pub(super) fn lossless_cst_preserves_complete_lines_and_trailing_padding_byte_for_byte() {
    fn count(node: &crate::parse::CstNode) -> usize {
        1 + node
            .children
            .iter()
            .filter_map(|child| match child {
                crate::parse::CstChild::Node(node) => Some(count(node)),
                crate::parse::CstChild::Token(_) => None,
            })
            .sum::<usize>()
    }

    let source = "let x = 1  /* trivia */\r\nlet x = 1  /* trivia */\r\n   ";
    let cst = lossless_cst_from_source(source);
    assert_eq!(count(&cst), 3);
    let rendered = crate::text::render(crate::text::CstPrinter::new().doc(&cst), 80);
    assert_eq!(rendered, source);
}
