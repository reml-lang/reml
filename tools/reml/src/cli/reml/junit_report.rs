//! Own the original cloned case vector and consume it in order; helpers borrow each live case.
mod counts;
mod display;
mod xml;

use counts::Counts;
pub(super) use xml::xml_escape;

pub(super) fn junit_from_test_report(report: &serde_json::Value) -> String {
    let cases = report["cases"].as_array().cloned().unwrap_or_default();
    let Counts {
        failures,
        errors,
        skipped,
    } = counts::counts(&cases);
    let mut xml = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuite name=\"reml\" tests=\"{}\" failures=\"{failures}\" errors=\"{errors}\" skipped=\"{skipped}\">\n", cases.len());
    for case in cases {
        display::append(&mut xml, &case);
    }
    xml.push_str("</testsuite>\n");
    xml
}
