//! Writes the existing single or multiple JSON and TSV output, including TSV for the ndjson option.
use reml_contracts::testing::TestDiscoveryArtifact;

pub(super) fn emit(artifacts: &[TestDiscoveryArtifact], report: &str) {
    if report == "json" {
        let value = if artifacts.len() == 1 {
            serde_json::to_value(&artifacts[0]).expect("serialize test discovery")
        } else {
            serde_json::json!({
                "schema": "reml.test-discovery-list/1",
                "artifacts": artifacts,
            })
        };
        println!(
            "{}",
            serde_json::to_string_pretty(&value).expect("serialize test discovery JSON")
        );
    } else {
        for artifact in artifacts {
            for test in &artifact.tests {
                println!("{}\t{}", test.id, test.source.logical_path);
            }
        }
    }
}
