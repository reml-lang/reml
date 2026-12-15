use std::collections::BTreeSet;
use std::env;

use reml_contracts::execution::{
    jit_runtime_symbols, jit_std_parse_provider_image, JIT_CORE_RUNTIME_SYMBOLS,
    JIT_PLUGIN_BOOTSTRAP_SYMBOL,
};

fn retain_std_parse_provider_image(target: &str) {
    let mut symbols: BTreeSet<String> = JIT_CORE_RUNTIME_SYMBOLS
        .iter()
        .map(|symbol| (*symbol).to_owned())
        .collect();
    symbols.extend(jit_runtime_symbols().map(str::to_owned));
    let image = jit_std_parse_provider_image()
        .unwrap_or_else(|error| panic!("invalid std.parse JIT provider image: {error}"));
    symbols.extend(image.iter().map(|entry| entry.symbol.clone()));
    symbols.insert(JIT_PLUGIN_BOOTSTRAP_SYMBOL.to_owned());

    for symbol in symbols {
        let arguments = if target.contains("windows") {
            vec![format!("/INCLUDE:{symbol}"), format!("/EXPORT:{symbol}")]
        } else if target.contains("apple") {
            vec![format!("-Wl,-u,_{symbol}")]
        } else {
            vec![format!("-Wl,--undefined={symbol}")]
        };
        for argument in arguments {
            for binary in ["reml", "reml_jit_bench", "reml_orc_executor"] {
                println!("cargo:rustc-link-arg-bin={binary}={argument}");
            }
        }
    }
}

fn main() {
    // ネイティブ依存の探索先は Cargo が伝播する。最終リンクで必要な引数も順番を保って引き継ぐ。
    let mut args: Vec<_> = env::vars()
        .filter(|(name, _)| name.starts_with("DEP_REML_EXECUTION_LINK_ARG_"))
        .collect();
    args.sort_by(|a, b| a.0.cmp(&b.0));
    for (_, argument) in args {
        println!("cargo:rustc-link-arg={argument}");
    }
    if env::var_os("CARGO_FEATURE_ORC_JIT").is_some() {
        retain_std_parse_provider_image(&env::var("TARGET").unwrap());
    }
}
