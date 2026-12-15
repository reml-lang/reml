//! First help ignores remaining args; otherwise exactly one supported shell is required.
pub(super) fn parse(args: &[String]) -> Option<&str> {
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        println!("usage: reml completion bash|zsh|fish");
        return None;
    }
    let shell = args.first().map(String::as_str).unwrap_or_else(|| {
        eprintln!("cli.command.usage_invalid: completion requires bash|zsh|fish");
        std::process::exit(2);
    });
    if args.len() != 1 || !matches!(shell, "bash" | "zsh" | "fish") {
        eprintln!("cli.command.usage_invalid: completion requires bash|zsh|fish");
        std::process::exit(2);
    }
    Some(shell)
}
