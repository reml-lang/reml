//! Integration tests for the parser.
//!
//! Includes `tests/parser/packrat.rs` to verify the packrat metadata and expected-token
//! summary required by TPM-LEX-03.

#[path = "parser/packrat.rs"]
mod packrat;

#[path = "parser/defer.rs"]
mod defer;

#[path = "parser/qualified_fn_decl.rs"]
mod qualified_fn_decl;

#[path = "parser/if_expr.rs"]
mod if_expr;

#[path = "parser/effect_block.rs"]
mod effect_block;
