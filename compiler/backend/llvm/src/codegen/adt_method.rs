//! 値を取り出す `Option` と `Result` のメソッドのネイティブ呼び出し規約。
//!
//! 引数はすべて箱に入れて貸し、結果の所有権は呼び出し元が受け取る。

/// 名前、引数の数、箱から値を取り出すか、panic を伝えるか。
const METHODS: &[(&str, usize, bool, bool)] = &[
    ("Option.unwrap_or", 2, true, false),
    ("Option.unwrap_or_else", 2, true, true),
    ("Option.expect", 2, true, true),
    ("Option.match", 3, true, true),
    ("Result.unwrap_or", 2, true, false),
    ("Result.unwrap_or_else", 2, true, true),
    ("Result.expect", 2, true, true),
    ("Result.match", 3, true, true),
    ("Result.or_else", 2, false, true),
    ("Result.to_option", 1, false, false),
    ("Result.from_option", 2, false, false),
];

fn method(symbol: &str) -> Option<&'static (&'static str, usize, bool, bool)> {
    let (owner, name) = ["_u002E", "::", "."]
        .into_iter()
        .find_map(|separator| symbol.split_once(separator))?;
    METHODS
        .iter()
        .find(|(path, ..)| path.split_once('.') == Some((owner, name)))
}

pub(super) fn arity(symbol: &str) -> Option<usize> {
    method(symbol).map(|&(_, arity, ..)| arity)
}

pub(super) fn returns_payload(symbol: &str) -> bool {
    method(symbol).is_some_and(|&(_, _, payload, _)| payload)
}

pub(super) fn can_panic(symbol: &str) -> bool {
    method(symbol).is_some_and(|&(_, _, _, panics)| panics)
}
