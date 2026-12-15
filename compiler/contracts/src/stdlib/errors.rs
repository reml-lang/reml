use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StdlibContractValidationError {
    EmptyField {
        canonical_path: String,
        field: &'static str,
    },
    DuplicateCanonicalPath(String),
    StdApiIdCollision {
        first: String,
        second: String,
    },
    InvalidSignature {
        canonical_path: String,
        reason: String,
    },
    MissingSignature(String),
    InvalidRouteAbi {
        canonical_path: String,
        reason: String,
    },
    InvalidAvailability {
        canonical_path: String,
        reason: String,
    },
    DuplicateHook {
        kind: &'static str,
        id: String,
    },
}

impl fmt::Display for StdlibContractValidationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for StdlibContractValidationError {}
