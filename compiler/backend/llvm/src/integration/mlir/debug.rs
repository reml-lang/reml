//! MIR の関数・式を MLIR のファイル位置に対応付ける。生成物の一時パスは使わない。
use reml_mir::{MirDebugInfo, MirDebugRange};
use std::collections::HashMap;
use std::fmt::Write;

// 位置がない宣言・初期化・C 入口に、パーサが一時ファイルの行番号を付けるのを防ぐ。
// この生成器は命令を1行ずつ出力し、領域の末尾に位置を置く。
pub(super) fn mark_generated(module: &str) -> String {
    let mut result = String::with_capacity(module.len());
    for line in module.lines() {
        result.push_str(line);
        let text = line.trim();
        if !text.is_empty() && !text.ends_with(['{', ':']) && !text.contains(" loc(") {
            // LLVM は呼び出しの位置を必須とする。生成コードは行0に分離する。
            result.push_str(" loc(\"<reml>\":0:0)");
        }
        result.push('\n');
    }
    result
}

#[derive(Default)]
pub(super) struct Locations {
    functions: HashMap<String, HashMap<Option<usize>, String>>,
}

impl Locations {
    pub(super) fn new(debug: Option<&MirDebugInfo>) -> Self {
        let mut locations = Self::default();
        let Some(debug) = debug else { return locations };
        let sources = debug
            .sources
            .iter()
            .map(|source| {
                let mut path = String::new();
                for byte in source.path.bytes() {
                    if byte.is_ascii_graphic() && !matches!(byte, b'"' | b'\\') {
                        path.push(byte as char);
                    } else {
                        write!(path, "\\{byte:02X}").unwrap();
                    }
                }
                (source.id, path)
            })
            .collect::<HashMap<_, _>>();
        let mut add = |name: &str, expr: Option<usize>, range: MirDebugRange| {
            if let Some(path) = sources.get(&range.file_id) {
                let location = format!(
                    " loc(\"{path}\":{}:{})",
                    range.start_line,
                    // LLVM 19 のスコープ生成は関数の列を scopeLine に転記する。
                    // 式については元の列を保ち、関数に列を指定しない。
                    if expr.is_some() {
                        range.start_column
                    } else {
                        0
                    }
                );
                locations
                    .functions
                    .entry(name.to_owned())
                    .or_default()
                    .insert(expr, location);
            }
        };
        for function in &debug.functions {
            add(&function.name, None, function.source);
        }
        for location in &debug.locations {
            if let ("expr", Some(id)) = (location.kind.as_str(), location.mir_id) {
                add(&location.scope.function, Some(id), location.source);
            }
        }
        locations
    }

    pub(super) fn get(&self, name: &str, expr: Option<usize>) -> &str {
        self.functions
            .get(name)
            .and_then(|map| map.get(&expr).or_else(|| map.get(&None)))
            .map_or("", String::as_str)
    }
}
