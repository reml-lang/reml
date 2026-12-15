fn main() {
    println!(
        "{}",
        serde_json::to_string(&reml_parse_plan::analysis_corpus::evaluate_annotated_corpus())
            .expect("corpus report must serialize")
    );
}
