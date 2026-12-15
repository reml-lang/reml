//! Directory-backed audit destination with per-record expiry.

use super::{AuditError, AuditErrorKind, AuditEvent, AuditSink, OffsetDateTime};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use uuid::Uuid;

const SCHEMA: &str = "reml.audit.retained/1";
const PREFIX: &str = "reml-audit.v1.";
const SECONDS_PER_DAY: i64 = 86_400;

pub(crate) struct FileAuditSink {
    directory: PathBuf,
    retention_days: Option<u32>,
}

#[derive(Serialize, Deserialize)]
struct StoredAuditEvent {
    schema: String,
    expires_at_unix: Option<i64>,
    event: AuditEvent,
}

impl FileAuditSink {
    pub(crate) fn open(directory: &Path, retention_days: Option<u32>) -> Result<Self, AuditError> {
        let directory = fs::canonicalize(directory).map_err(transport_error)?;
        if !directory.is_dir() {
            return Err(AuditError::new(
                AuditErrorKind::PolicyViolation,
                "audit destination must be an existing directory",
            ));
        }
        let mut sink = Self {
            directory,
            retention_days: None,
        };
        if let Some(days) = retention_days {
            sink.configure_retention(days)?;
        }
        sink.expire(OffsetDateTime::now_utc().unix_timestamp())?;
        Ok(sink)
    }

    fn expire(&self, now: i64) -> Result<(), AuditError> {
        for entry in fs::read_dir(&self.directory).map_err(transport_error)? {
            let entry = entry.map_err(transport_error)?;
            let name = entry.file_name();
            let expiry = name.to_str().and_then(|name| {
                let (expiry, id) = name
                    .strip_prefix(PREFIX)?
                    .strip_suffix(".json")?
                    .split_once('.')?;
                Uuid::parse_str(id).ok()?;
                expiry.parse::<i64>().ok()
            });
            let Some(expiry) = expiry.filter(|expiry| *expiry <= now) else {
                continue;
            };
            if !entry.file_type().map_err(transport_error)?.is_file() {
                continue;
            }
            let bytes = match fs::read(entry.path()) {
                Ok(bytes) => bytes,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => return Err(transport_error(error)),
            };
            let Ok(record) = serde_json::from_slice::<StoredAuditEvent>(&bytes) else {
                continue;
            };
            if record.schema == SCHEMA && record.expires_at_unix == Some(expiry) {
                if let Err(error) = fs::remove_file(entry.path()) {
                    if error.kind() != std::io::ErrorKind::NotFound {
                        return Err(transport_error(error));
                    }
                }
            }
        }
        Ok(())
    }
}

impl AuditSink for FileAuditSink {
    fn configure_retention(&mut self, days: u32) -> Result<(), AuditError> {
        if days == 0 {
            return Err(AuditError::new(
                AuditErrorKind::PolicyViolation,
                "audit retention_days must be greater than zero",
            ));
        }
        self.retention_days = Some(days);
        Ok(())
    }

    fn send(&mut self, event: &AuditEvent) -> Result<(), AuditError> {
        let now = OffsetDateTime::now_utc().unix_timestamp();
        self.expire(now)?;
        let expiry = self
            .retention_days
            .map(|days| now + (i64::from(days) * SECONDS_PER_DAY));
        let record = StoredAuditEvent {
            schema: SCHEMA.into(),
            expires_at_unix: expiry,
            event: event.clone(),
        };
        let filename = format!(
            "{PREFIX}{}.{}.json",
            expiry.map_or_else(|| "none".to_owned(), |expiry| expiry.to_string()),
            Uuid::new_v4(),
        );
        let mut pending =
            tempfile::NamedTempFile::new_in(&self.directory).map_err(transport_error)?;
        let encoded = serde_json::to_vec(&record)
            .map_err(|error| AuditError::new(AuditErrorKind::Encoding, error.to_string()))?;
        pending.write_all(&encoded).map_err(transport_error)?;
        pending.as_file().sync_all().map_err(transport_error)?;
        pending
            .persist_noclobber(self.directory.join(filename))
            .map_err(|error| transport_error(error.error))?;
        Ok(())
    }
}

fn transport_error(error: std::io::Error) -> AuditError {
    AuditError::new(AuditErrorKind::Transport, error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::AuditEnvelope;

    #[test]
    fn configured_sink_prunes_its_expired_records_only() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path();
        let mut sink = FileAuditSink::open(path, Some(2)).unwrap();
        let event = AuditEvent::new("2026-12-07T00:00:00Z", AuditEnvelope::new());
        let expiry = 15;
        let expired = path.join(format!("{PREFIX}{expiry}.{}.json", Uuid::new_v4()));
        fs::write(
            &expired,
            serde_json::to_vec(&StoredAuditEvent {
                schema: SCHEMA.into(),
                expires_at_unix: Some(expiry),
                event: event.clone(),
            })
            .unwrap(),
        )
        .unwrap();
        let unrelated = path.join(format!("{PREFIX}{expiry}.{}.json", Uuid::new_v4()));
        fs::write(&unrelated, "another application").unwrap();
        sink.expire(expiry - 1).unwrap();
        assert!(expired.exists());
        sink.send(&event).unwrap();
        assert!(!expired.exists());
        assert_eq!(
            fs::read_to_string(unrelated).unwrap(),
            "another application"
        );
    }
}
