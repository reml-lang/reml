//! 効果集合の公開順序と、関数の効果検査で確定した情報。

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

/// コア効果を仕様順に、拡張効果を辞書順に比較する。
pub fn compare_effects(left: &str, right: &str) -> Ordering {
    fn rank(tag: &str) -> u8 {
        match tag {
            "write" => 0,
            "io" => 1,
            "panic" => 2,
            "unsafe" => 3,
            "ffi" => 4,
            _ => 5,
        }
    }
    rank(left).cmp(&rank(right)).then_with(|| left.cmp(right))
}

/// 集合として比較済みの効果を、重複のない公開順に整列する。
pub fn canonicalize_effect_row<T: AsRef<str>>(effects: &mut Vec<T>) {
    effects.sort_unstable_by(|left, right| compare_effects(left.as_ref(), right.as_ref()));
    effects.dedup_by(|left, right| left.as_ref() == right.as_ref());
}

/// 関数の公開型に属する効果行。確定できなかった場合も判明した効果は保持する。
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CallableEffectRow {
    pub effects: Vec<String>,
    pub complete: bool,
}

impl CallableEffectRow {
    pub fn new(mut effects: Vec<String>, complete: bool) -> Self {
        canonicalize_effect_row(&mut effects);
        Self { effects, complete }
    }

    pub fn validate_projection(
        &self,
        legacy_effects: Option<&[String]>,
        legacy_complete: Option<bool>,
    ) -> Result<(), &'static str> {
        if self.effects.iter().any(|tag| tag.trim().is_empty())
            || self
                .effects
                .windows(2)
                .any(|pair| !compare_effects(&pair[0], &pair[1]).is_lt())
        {
            return Err("関数型の効果行が正準の集合順になっていません。");
        }
        if let Some(legacy) = legacy_effects {
            let mut legacy = legacy.to_vec();
            canonicalize_effect_row(&mut legacy);
            if self.effects != legacy {
                return Err("関数型の効果行と旧形式の効果集合が一致しません。");
            }
        }
        if legacy_complete.is_some_and(|complete| self.complete != complete) {
            return Err("関数型の効果行と旧形式の確定状態が一致しません。");
        }
        Ok(())
    }
}

/// 宣言、本体、DSL 公開設定のそれぞれから得た効果行。
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FunctionEffectDetails {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declared_upper_bound: Option<Vec<String>>,
    pub inferred_effects: Vec<String>,
    /// 動的な呼び出し先などにより、推論行を確定できなかった場合は false。
    pub inference_complete: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dsl_allowed_effects: Option<Vec<String>>,
}
