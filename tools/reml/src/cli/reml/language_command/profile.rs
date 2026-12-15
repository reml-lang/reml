//! Renders full and compact views of the owned registry.
use super::super::fail;

pub(super) fn run(args: &[String]) {
    let compact = match args {
        [] => false,
        [option] if option == "--compact" => true,
        [option] if matches!(option.as_str(), "--help" | "-h") => {
            println!("usage: reml language profile [--compact]");
            return;
        }
        _ => fail("cli.language.profile.args_invalid".into()),
    };
    let profile = reml_contracts::canonical_language_profile::registry();
    let output = if compact {
        serde_json::to_value(profile.compact_projection())
    } else {
        serde_json::to_value(profile)
    }
    .unwrap_or_else(|error| fail(format!("cli.language.profile.serialize_failed: {error}")));
    println!(
        "{}",
        serde_json::to_string_pretty(&output).unwrap_or_else(|error| fail(format!(
            "cli.language.profile.serialize_failed: {error}"
        )))
    );
}
