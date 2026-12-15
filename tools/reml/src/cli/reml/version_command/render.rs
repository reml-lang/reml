//! Borrow the compile-time version for human/JSON/NDJSON/LSP display.
use super::super::CliOutputFormat;
use super::unicode::UnicodeReport;

pub(super) fn print(version: &str, output: CliOutputFormat, unicode: Option<&UnicodeReport>) {
    let mut params = serde_json::json!({"name": "reml", "version": version});
    if let Some(report) = unicode {
        params["unicode"] = serde_json::json!(report);
    }
    match output {
        CliOutputFormat::Human => {
            println!("reml {version}");
            if let Some(report) = unicode {
                report.print();
            }
        }
        CliOutputFormat::Json | CliOutputFormat::Ndjson => println!("{params}"),
        CliOutputFormat::Lsp => println!(
            "{}",
            serde_json::json!({
                "jsonrpc": "2.0",
                "method": "reml/version",
                "params": params
            })
        ),
    }
}
