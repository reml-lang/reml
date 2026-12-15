//! 一回のHTTP呼び出しに属する試行と、呼び出し全体の通信結果を記録する。

use crate::audit::{
    insert_net_http_audit_metadata, AuditEnvelope, NetHttpAuditEvent, NetHttpAuditInfo,
};
use crate::net_audit_abi::record_network_envelope;
use crate::net_http_stream::CANCELLED_KEY;
use reml_contracts::net_http_audit::{self, HttpAuditOutcome};
use serde_json::json;
use std::{ffi::c_void, time::Instant};
use uuid::Uuid;

pub(super) struct HttpCallAudit {
    id: Uuid,
    helper: &'static str,
    started: Instant,
    endpoint: Option<(String, String)>,
    attempt: u64,
    status: Option<u16>,
    request_bytes: u64,
    response_bytes: u64,
    outcome: HttpAuditOutcome,
}

pub(super) fn with_http_call_audit(
    helper: &'static str,
    execute: impl FnOnce(&mut HttpCallAudit) -> *mut c_void,
) -> *mut c_void {
    let mut audit = HttpCallAudit {
        id: Uuid::new_v4(),
        helper,
        started: Instant::now(),
        endpoint: None,
        attempt: 0,
        status: None,
        request_bytes: 0,
        response_bytes: 0,
        outcome: HttpAuditOutcome::Rejected,
    };
    audit.record(NetHttpAuditEvent::Start, None);
    let result = execute(&mut audit);
    audit.finish(result);
    result
}

impl HttpCallAudit {
    pub(super) fn begin_attempt(&mut self, url: &str, method: &str) {
        self.endpoint = Some((url.to_owned(), method.to_owned()));
        self.attempt += 1;
        self.status = None;
        self.request_bytes = 0;
        self.response_bytes = 0;
        self.outcome = HttpAuditOutcome::TransportError;
    }

    pub(super) fn request_bytes(&mut self, bytes: usize) {
        self.request_bytes = bytes as u64;
    }

    pub(super) fn request_written(&self) {
        self.record(NetHttpAuditEvent::Request, None);
    }

    pub(super) fn response_observed(&mut self, status: Option<i64>, bytes: usize) {
        self.status = status.and_then(|value| u16::try_from(value).ok());
        self.response_bytes = bytes as u64;
    }

    pub(super) fn response_complete(&mut self, status: i64, bytes: usize) {
        self.response_observed(Some(status), bytes);
        self.outcome = HttpAuditOutcome::ResponseComplete;
        self.record(NetHttpAuditEvent::Response, None);
    }

    pub(super) fn timed_out(&mut self) {
        self.outcome = HttpAuditOutcome::TimedOut;
    }

    fn finish(mut self, result: *mut c_void) {
        let error_key = if !result.is_null()
            && unsafe { crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR) }
        {
            let error = unsafe { crate::reml_adt_payload(result) };
            unsafe { crate::net_string_from_value(crate::net_field_ptr(error, 1)) }
        } else {
            None
        };
        if error_key.as_deref() == Some(CANCELLED_KEY) {
            self.outcome = HttpAuditOutcome::Cancelled;
        }
        self.record(NetHttpAuditEvent::Finish, error_key.as_deref());
    }

    fn record(&self, event: NetHttpAuditEvent, error_key: Option<&str>) {
        let endpoint = self.endpoint.as_ref();
        let reports_request = matches!(
            event,
            NetHttpAuditEvent::Request | NetHttpAuditEvent::Finish
        );
        let method = endpoint
            .filter(|_| reports_request)
            .map(|(_, method)| method.as_str());
        let mut envelope = AuditEnvelope::new();
        envelope.audit_id = Some(self.id.to_string());
        insert_net_http_audit_metadata(
            &mut envelope,
            &NetHttpAuditInfo {
                event,
                url: endpoint.map(|(url, _)| url.as_str()),
                method,
                status: self.status,
                request_bytes: reports_request.then_some(self.request_bytes),
                response_bytes: matches!(
                    event,
                    NetHttpAuditEvent::Response | NetHttpAuditEvent::Finish
                )
                .then_some(self.response_bytes),
                elapsed_ms: u64::try_from(self.started.elapsed().as_millis()).ok(),
            },
        );
        envelope.insert_metadata(
            net_http_audit::ATTEMPT,
            json!((self.attempt > 0).then_some(self.attempt)),
        );
        if event == NetHttpAuditEvent::Finish {
            envelope.insert_metadata("net.outcome", json!(self.outcome));
            envelope.insert_metadata("error.code", json!(error_key));
        }
        record_network_envelope(envelope, self.helper, "net.http.client");
    }
}
