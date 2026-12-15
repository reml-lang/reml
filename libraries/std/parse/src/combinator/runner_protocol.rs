//! 回復を有効にする公開実行関数の設定。パーサーの実行状態には触れない。

use super::{Map, RunConfig, Value};

pub(super) fn collect_config(cfg: &RunConfig) -> RunConfig {
    cfg.with_extension("recover", collect_extension)
}

fn collect_extension(mut ext: Map<String, Value>) -> Map<String, Value> {
    ext.insert("mode".into(), Value::String("collect".into()));
    if !ext.contains_key("sync_tokens") {
        ext.insert(
            "sync_tokens".into(),
            Value::Array(vec![Value::String(";".into())]),
        );
    }
    ext
}

#[cfg(test)]
mod tests;
