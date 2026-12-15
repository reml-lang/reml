//! 標準・公式HTTPのランタイムと監査集計が共有するイベント契約。

pub const START: &str = "net.http.start";
pub const REQUEST: &str = "net.http.request";
pub const RESPONSE: &str = "net.http.response";
pub const FINISH: &str = "net.http.finish";
pub const MISSING_METADATA: &str = "net.audit.missing_metadata";
pub const ATTEMPT: &str = "net.attempt";

const FIELDS: &[&str] = &[
    "net.url",
    "net.method",
    "net.status",
    "net.request_bytes",
    "net.response_bytes",
    "net.elapsed_ms",
    ATTEMPT,
];

const FINISH_FIELDS: &[&str] = &[
    "net.url",
    "net.method",
    "net.status",
    "net.request_bytes",
    "net.response_bytes",
    "net.elapsed_ms",
    ATTEMPT,
    "net.outcome",
    "error.code",
];

pub fn required_metadata(kind: &str) -> Option<&'static [&'static str]> {
    match kind {
        START | REQUEST | RESPONSE => Some(FIELDS),
        FINISH => Some(FINISH_FIELDS),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HttpAuditOutcome {
    ResponseComplete,
    TransportError,
    TimedOut,
    Cancelled,
    Rejected,
}
