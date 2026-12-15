use reml_contracts::promotion::verify_promotion_document;
use std::{env, fs};

fn main() {
    let mut args = env::args().skip(1);
    let input = args.next().unwrap_or_else(|| usage());
    let now = args
        .next()
        .unwrap_or_else(|| usage())
        .parse::<u64>()
        .unwrap_or_else(|_| usage());
    if args.next().is_some() {
        usage();
    }
    let bytes = fs::read(input).unwrap_or_else(|error| fail("promotion.input_unavailable", &error));
    let decision = verify_promotion_document(&bytes, now)
        .unwrap_or_else(|error| fail("promotion.input_invalid", &error));
    println!(
        "{}",
        serde_json::to_string_pretty(&decision).expect("decision must serialize")
    );
    if !decision.passed() {
        std::process::exit(1);
    }
}

fn usage() -> ! {
    eprintln!("usage: reml_promotion_verify REQUEST.json NOW_EPOCH_SECONDS");
    std::process::exit(2)
}

fn fail(code: &str, error: &dyn std::fmt::Display) -> ! {
    eprintln!("{code}: {error}");
    std::process::exit(2)
}
