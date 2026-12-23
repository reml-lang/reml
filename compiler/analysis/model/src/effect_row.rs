//! 効果集合の公開順序と、関数の効果検査で確定した情報。

use serde::{Deserialize, Serialize};
use std::{cmp::Ordering, collections::BTreeSet};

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

/// Futureの実行に必要な効果。仮引数から引き継ぐ効果は宣言順の位置で表す。
#[derive(Clone, Debug, Default, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FutureEffectRow {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub parameters: BTreeSet<usize>,
    /// 仮引数のFutureを一段だけ実行するときの効果。
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub polled_parameters: BTreeSet<usize>,
    /// 仮引数を指定回数だけ待機した後、得られるFutureの効果を引き継ぐ。
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub projected_parameters: BTreeSet<FutureParameterProjection>,
    /// 仮引数の関数を呼ぶ効果、または呼び出し結果のFutureの効果。
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub callbacks: BTreeSet<FutureCallbackProjection>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub unresolved: bool,
    /// このFutureの完了値がFutureである場合、その完了値の効果。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<Box<FutureEffectRow>>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FutureParameterProjection {
    pub parameter: usize,
    pub awaits: usize,
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FutureCallbackProjection {
    pub parameter: usize,
    /// 0は関数の呼び出し、1は戻り値のFuture、以降はその結果を一段ずつたどる。
    pub depth: usize,
    /// 変換関数へ渡す値がFutureなら、その値が伝える効果行。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub argument: Option<Box<FutureEffectRow>>,
}

impl FutureEffectRow {
    pub fn depends_on_parameters(&self) -> bool {
        !self.parameters.is_empty()
            || !self.polled_parameters.is_empty()
            || !self.projected_parameters.is_empty()
            || !self.callbacks.is_empty()
    }
}

/// 関数を呼んだときに実行されるFutureと、戻り値となるFutureの契約。
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FutureCallableContract {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<FutureEffectRow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invoked: Option<FutureEffectRow>,
}

impl FutureCallableContract {
    pub fn is_empty(&self) -> bool {
        self.result.is_none() && self.invoked.is_none()
    }

    pub fn validate(&self, arity: usize) -> Result<(), &'static str> {
        let mut rows: Vec<_> = [&self.result, &self.invoked]
            .into_iter()
            .flatten()
            .collect();
        while let Some(row) = rows.pop() {
            CallableEffectRow {
                effects: row.effects.clone(),
                complete: !row.unresolved,
            }
            .validate_projection(None, None)?;
            if row
                .parameters
                .iter()
                .chain(&row.polled_parameters)
                .any(|position| *position >= arity)
                || row
                    .callbacks
                    .iter()
                    .any(|callback| callback.parameter >= arity)
                || row
                    .projected_parameters
                    .iter()
                    .any(|projection| projection.parameter >= arity || projection.awaits == 0)
            {
                return Err("Futureの効果行が無効な仮引数または待機の位置を参照しています。");
            }
            rows.extend(row.output.as_deref());
            rows.extend(
                row.callbacks
                    .iter()
                    .filter_map(|callback| callback.argument.as_deref()),
            );
        }
        Ok(())
    }
}

fn is_false(value: &bool) -> bool {
    !*value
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
