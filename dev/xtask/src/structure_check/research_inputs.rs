//! Rust ソースと実行契約の表に研究用の入力が残っていないか調べる。
use proc_macro2::{TokenStream, TokenTree};
use std::{error::Error, fs, path::Path};

const RESEARCH: [&str; 2] = ["docs/notes/", "docs/plans/"];

fn collect(tokens: TokenStream, inputs: &mut Vec<String>) {
    let mut tokens = tokens.into_iter().peekable();
    while let Some(token) = tokens.next() {
        match token {
            TokenTree::Ident(name)
                if matches!(
                    name.to_string().as_str(),
                    "include" | "include_str" | "include_bytes"
                ) && matches!(tokens.peek(), Some(TokenTree::Punct(p)) if p.as_char() == '!') =>
            {
                tokens.next();
                if let Some(TokenTree::Group(args)) = tokens.next() {
                    let path = args.stream().to_string();
                    if RESEARCH.iter().any(|prefix| path.contains(prefix)) {
                        inputs.push(path);
                    }
                }
            }
            TokenTree::Group(group) => collect(group.stream(), inputs),
            _ => {}
        }
    }
}

pub(super) fn check(root: &Path) -> Result<(), Box<dyn Error>> {
    let mut pending = [
        "compiler",
        "tests",
        "libraries",
        "tools",
        "runtime",
        "dev",
        "spec",
        "examples",
    ]
    .map(|dir| root.join(dir))
    .into_iter()
    .filter(|dir| dir.is_dir())
    .collect::<Vec<_>>();
    let mut findings = Vec::new();
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let file = entry.path();
            if kind.is_dir()
                && !matches!(
                    entry.file_name().to_str(),
                    Some("target" | "node_modules" | "build" | ".git")
                )
            {
                pending.push(file);
            } else if kind.is_file()
                && (file.starts_with(root.join("compiler/contracts/data"))
                    || file.starts_with(root.join("compiler/driver/routes/data")))
                && file.extension().is_some_and(|ext| ext == "csv")
            {
                for (line, row) in fs::read_to_string(&file)?.lines().enumerate() {
                    if RESEARCH.iter().any(|prefix| row.contains(prefix)) {
                        findings.push(format!(
                            "{}:{}",
                            file.strip_prefix(root)?.display(),
                            line + 1
                        ));
                    }
                }
            } else if kind.is_file() && file.extension().is_some_and(|ext| ext == "rs") {
                let source = fs::read_to_string(&file)?;
                if !RESEARCH.iter().any(|prefix| source.contains(prefix)) {
                    continue;
                }
                let tokens = source
                    .parse::<TokenStream>()
                    .map_err(|e| format!("{}: {e}", file.display()))?;
                let mut inputs = Vec::new();
                collect(tokens, &mut inputs);
                for path in inputs {
                    findings.push(format!("{} → {path}", file.strip_prefix(root)?.display()));
                }
            }
        }
    }
    findings.sort();
    for finding in &findings {
        eprintln!("研究資料の直接参照: {finding}");
    }
    println!("研究資料の直接参照は {} か所", findings.len());
    if !findings.is_empty() {
        return Err("研究資料を埋め込む入力を、規則または実装の担当箇所に移してください".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_research_dependencies_in_test_sources() {
        let root =
            std::env::temp_dir().join(format!("reml-research-inputs-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let dir = root.join("compiler/tests");
        fs::create_dir_all(&dir).unwrap();
        let test = dir.join("case.rs");
        fs::write(
            &test,
            r#"const X: &[u8] = include_bytes!("../../docs/notes/input.bin");"#,
        )
        .unwrap();
        let rejected = check(&root);
        fs::write(
            &test,
            r#"const X: &[u8] = include_bytes!("../../spec/input.bin");"#,
        )
        .unwrap();
        let accepted = check(&root);
        let data = root.join("compiler/contracts/data");
        fs::create_dir_all(&data).unwrap();
        fs::write(data.join("routes.csv"), "op,docs/plans/evidence.md").unwrap();
        assert!(check(&root).is_err());
        fs::remove_dir_all(root).unwrap();
        assert!(rejected.unwrap_err().to_string().contains("研究資料"));
        accepted.unwrap();
    }

    #[test]
    fn distinguish_macros_from_comments_and_strings() {
        let mut paths = Vec::new();
        collect(
            r#"
            // include_str!("docs/plans/example.txt")
            const HELP: &str = "docs/notes/about.md";
            const INPUT: &str = include_str!("../../spec/test.reml");
            fn test() {
                include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/plans/data.csv"));
                include_bytes!("../../docs/notes/input.bin");
            }
        "#
            .parse()
            .unwrap(),
            &mut paths,
        );
        assert_eq!(paths.len(), 2);
        assert!(paths[0].contains("data.csv"));
        assert!(paths[1].contains("input.bin"));
    }
}
