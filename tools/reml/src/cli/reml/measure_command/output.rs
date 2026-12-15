//! Encodes the report and writes stdout or a file. The entry point owns the encoded bytes.
use super::super::fail;
use reml_contracts::measurement::MeasurementReport;
use std::fs;
use std::path::PathBuf;

pub(super) fn encode(report: &MeasurementReport) -> Vec<u8> {
    serde_json::to_vec_pretty(report).expect("measurement report must serialize")
}

pub(super) fn emit(encoded: &[u8], report_path: Option<PathBuf>) {
    if let Some(path) = report_path {
        fs::write(&path, encoded)
            .unwrap_or_else(|error| fail(format!("measurement.report.unavailable: {error}")));
        println!("{}", path.display());
    } else {
        println!("{}", String::from_utf8_lossy(encoded));
    }
}
