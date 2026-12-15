//! Entry point for frontend diagnostics.
//!
//! Provides APIs for structuring and formatting diagnostics and generating extension
//! metadata throughout the frontend.
//!
//! See [`FrontendDiagnostic`] and [`DiagnosticBuilder`].

pub mod filter;
pub mod formatter;
pub mod json;
pub mod messages;
pub mod recover;
pub mod unicode;

mod model;

pub use filter::{apply_experimental_stage_policy, should_downgrade_experimental};
pub use formatter::FormatterContext;
pub use model::*;
pub use recover::{ExpectedToken, ExpectedTokenCollector, ExpectedTokensSummary};

use crate::canonical_profile::{CanonicalProfileAdapter, CanonicalProfileConsumer};

/// The versioned canonical profile used by the compatibility diagnostic catalog.
pub fn canonical_profile() -> CanonicalProfileAdapter {
    CanonicalProfileAdapter::for_consumer(CanonicalProfileConsumer::Diagnostic)
}
