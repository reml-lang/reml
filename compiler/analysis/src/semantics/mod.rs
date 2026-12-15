//! Semantics layer for the Reml typed AST and MIR.
//!
//! See [`typed`] for the typed AST and [`mir`] for MIR generation.

/// Defines the typed AST and its supporting metadata.
pub mod typed;

/// Defines the serializable MIR and lowers the typed AST to it.
pub mod mir;
