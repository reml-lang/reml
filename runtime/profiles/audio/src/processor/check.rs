//! 独自 DSP 試験専用の保守的な MIR 検査。機器への登録許可を発行する機能は持たない。
use reml_mir::mir_function_allocation_body_sha256;
use serde_json::Value;
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

const MAX_DEPTH: usize = 16;
const MAX_WORK: usize = 256;

#[derive(Debug, PartialEq, Eq)]
pub struct Rejection {
    pub path: Vec<String>,
    pub reason: &'static str,
}

impl std::fmt::Display for Rejection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "audio.processor.rejected  {}  {}",
            self.path.join(" → "),
            self.reason
        )
    }
}

impl std::error::Error for Rejection {}

struct Inspector<'a> {
    functions: BTreeMap<&'a str, &'a Value>,
    stack: Vec<String>,
    work: usize,
}

impl Inspector<'_> {
    fn reject(&self, reason: &'static str) -> Rejection {
        Rejection {
            path: self.stack.clone(),
            reason,
        }
    }

    fn visit(&mut self, name: &str, arity: usize) -> Result<(), Rejection> {
        let recursive = self.stack.iter().any(|s| s == name);
        self.stack.push(name.to_owned());
        if recursive {
            return Err(self.reject("再帰の上限を証明できない"));
        }
        if self.stack.len() > MAX_DEPTH {
            return Err(self.reject("呼び出し段数の上限超過"));
        }
        let Some(&f) = self.functions.get(name) else {
            return Err(self.reject("外部関数、待機、入出力、または呼び出し先が未確認"));
        };
        let exprs = f["exprs"]
            .as_array()
            .ok_or_else(|| self.reject("式が未確認"))?;
        self.work = self.work.saturating_add(exprs.len() + 1);
        if self.work > MAX_WORK {
            return Err(self.reject("1標本あたりの操作上限超過"));
        }
        let params = f["params"]
            .as_array()
            .ok_or_else(|| self.reject("仮引数が未確認"))?;
        if params.len() != arity
            || params.iter().any(|p| p["ty"] != "f64")
            || f["return_type"] != "f64"
        {
            return Err(self.reject("数値以外の所有・暗黙の破棄、または引数の不一致"));
        }
        if f["is_async"] == true || f["is_unsafe"] == true || f["varargs"] == true {
            return Err(self.reject("待機・非安全操作・可変長引数"));
        }
        if f["allocation_summary_schema"] != "reml.allocation-summary/1"
            || f["allocation_body_sha256"].as_str()
                != Some(
                    mir_function_allocation_body_sha256(f)
                        .map_err(|_| self.reject("本体の検証失敗"))?
                        .as_str(),
                )
        {
            return Err(self.reject("本体と割り当て証拠の不一致"));
        }
        if f["body"].as_u64() != exprs.len().checked_sub(1).map(|i| i as u64) || exprs.is_empty() {
            return Err(self.reject("本体の構造が未確認"));
        }
        for (i, e) in exprs.iter().enumerate() {
            let k = &e["kind"];
            if e["id"].as_u64() != Some(i as u64)
                || !e["runtime_call_id"].is_null()
                || !e["std_api_id"].is_null()
                || e["dict_ref_ids"].as_array().is_some_and(|v| !v.is_empty())
            {
                return Err(self.reject("組み込み・辞書・式番号が未確認"));
            }
            let scalar = |v: &Value| {
                v.as_u64()
                    .is_some_and(|n| n < i as u64 && exprs[n as usize]["ty"] == "f64")
            };
            let kind = k["kind"].as_str().unwrap_or("");
            match kind {
                "call" => {
                    let id = k["callee"]
                        .as_u64()
                        .filter(|&n| n < i as u64)
                        .ok_or_else(|| self.reject("動的な呼び出し先"))?
                        as usize;
                    let callee = &exprs[id]["kind"];
                    let args = k["args"]
                        .as_array()
                        .ok_or_else(|| self.reject("引数が未確認"))?;
                    if callee["kind"] != "identifier"
                        || !args.iter().all(scalar)
                        || e["ty"] != "f64"
                    {
                        return Err(self.reject("間接呼び出し、または非数値の引数"));
                    }
                    let target = callee["ident"]["name"]
                        .as_str()
                        .ok_or_else(|| self.reject("関数名が未確認"))?;
                    self.visit(target, args.len())?;
                }
                "identifier" => {
                    let ident = &k["ident"]["name"];
                    let parameter = e["ty"] == "f64" && params.iter().any(|p| p["name"] == *ident);
                    let direct = exprs
                        .iter()
                        .any(|call| call["kind"]["kind"] == "call" && call["kind"]["callee"] == i);
                    if !parameter && !direct {
                        return Err(self.reject("外部状態または暗黙の破棄"));
                    }
                }
                "literal" if e["ty"] == "f64" && k["value"]["kind"] == "float" => {}
                "binary"
                    if e["ty"] == "f64"
                        && matches!(k["operator"].as_str(), Some("+" | "-" | "*"))
                        && scalar(&k["left"])
                        && scalar(&k["right"]) => {}
                "loop" | "for" | "while" => return Err(self.reject("反復回数の上限を証明できない")),
                "await" | "spawn" | "join" => return Err(self.reject("非同期処理・待機")),
                "record" | "tuple" | "lambda" | "list" | "defer" => {
                    return Err(self.reject("割り当てまたは暗黙の破棄"))
                }
                _ => return Err(self.reject("実時間動作が未確認の命令")),
            }
        }
        if f["allocation_summary"] != "no_alloc"
            || f["call_effects"]["complete"] != true
            || !f["call_effects"]["effects"]
                .as_array()
                .is_some_and(Vec::is_empty)
            || [
                "effects",
                "declared_effects",
                "capability_requirements",
                "dict_ref_ids",
                "generic_layout_params",
            ]
            .iter()
            .any(|key| !f[*key].is_null() && !f[*key].as_array().is_some_and(Vec::is_empty))
        {
            return Err(self.reject("割り当て・入出力・効果や呼び出し先が未確認"));
        }
        self.stack.pop();
        Ok(())
    }
}

/// 対象は (f64, f64) -> f64 の直線的な処理。呼び出しごとに子の仕事量も加算する。
pub fn inspect(module: &Value, entry: &str) -> Result<usize, Rejection> {
    let mut proof = Inspector {
        functions: BTreeMap::new(),
        stack: Vec::new(),
        work: 0,
    };
    let funcs = module["functions"]
        .as_array()
        .ok_or_else(|| proof.reject("MIR 関数一覧がない"))?;
    for f in funcs {
        let name = f["name"]
            .as_str()
            .ok_or_else(|| proof.reject("関数名がない"))?;
        if proof.functions.insert(name, f).is_some() {
            return Err(proof.reject("関数名が重複"));
        }
    }
    proof.visit(entry, 2)?;
    Ok(proof.work)
}
