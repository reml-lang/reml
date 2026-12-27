//! 長さの上限を検査する JSON の書き出し。ネイティブランタイムと MIR が同じ実装を使う。

use super::json::Json;
use super::json_read::{JsonReadError, DEFAULT_MAX_BYTES};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JsonWriteOptions {
    pub pretty: bool,
    pub sort_keys: bool,
    pub max_output_bytes: usize,
}

impl Default for JsonWriteOptions {
    fn default() -> Self {
        Self {
            pretty: false,
            sort_keys: true,
            max_output_bytes: DEFAULT_MAX_BYTES,
        }
    }
}

/// `value` を JSON テキストにする。上限を超えたら途中の結果を返さずに失敗する。
pub fn write(value: &Json, options: JsonWriteOptions) -> Result<String, JsonReadError> {
    let error = |code, message: String| JsonReadError { code, message };
    // キーは常に辞書順に並ぶ。`sort_keys` が false でも順序は変わらない。
    let output = if options.pretty {
        serde_json::to_string_pretty(value.as_serde())
    } else {
        serde_json::to_string(value.as_serde())
    }
    .map_err(|cause| error("std.encode.json.encode_failed", cause.to_string()))?;
    if output.len() > options.max_output_bytes {
        return Err(error(
            "std.encode.json.output_limit_exceeded",
            "JSON output byte limit exceeded".into(),
        ));
    }
    Ok(output)
}
