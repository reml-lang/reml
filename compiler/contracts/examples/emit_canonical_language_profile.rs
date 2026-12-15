use reml_contracts::canonical_language_profile::registry;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let profile = registry();
    let human = std::env::args().any(|argument| argument == "--human");
    if human {
        print!("{}", profile.human_projection());
    } else {
        println!(
            "{}",
            serde_json::to_string_pretty(&profile.compact_projection())?
        );
    }
    Ok(())
}
