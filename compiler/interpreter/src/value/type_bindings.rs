//! 総称関数の型引数に、呼び出しごとの型を対応させる。
use std::{collections::BTreeMap, rc::Rc};

/// `'t1` のような型変数から、呼び出し側で決まった型の表記を引く。
#[derive(Clone, Debug, Default)]
pub(crate) struct TypeBindings(Option<Rc<BTreeMap<String, String>>>);

impl TypeBindings {
    /// 宣言の型と呼び出し側の型の組から作る。呼び出し側の型変数は `caller` で置き換える。
    pub(crate) fn infer<'a>(
        pairs: impl IntoIterator<Item = (&'a str, &'a str)>,
        caller: &TypeBindings,
    ) -> Self {
        let mut found = BTreeMap::new();
        for (declared, actual) in pairs {
            if declared.contains('\'') {
                bind(declared, &caller.resolve(actual), &mut found);
            }
        }
        Self((!found.is_empty()).then(|| Rc::new(found)))
    }

    /// 型の表記に含まれる型変数を置き換える。対応のない型変数は残す。
    pub(crate) fn resolve(&self, ty: &str) -> String {
        let Some(bindings) = &self.0 else {
            return ty.to_owned();
        };
        let mut result = String::with_capacity(ty.len());
        let mut rest = ty;
        while let Some(start) = rest.find('\'') {
            result.push_str(&rest[..start]);
            let end = start + variable_len(&rest[start..]);
            let name = &rest[start..end];
            result.push_str(bindings.get(name).map_or(name, String::as_str));
            rest = &rest[end..];
        }
        result.push_str(rest);
        result
    }
}

fn variable_len(ty: &str) -> usize {
    1 + ty[1..]
        .find(|character: char| !character.is_alphanumeric() && character != '_')
        .unwrap_or(ty.len() - 1)
}

/// 宣言の表記を先頭から照合し、型変数に当たる部分を取り出す。形が合わなければそこで終える。
fn bind(mut declared: &str, mut actual: &str, found: &mut BTreeMap<String, String>) {
    while let Some(start) = declared.find('\'') {
        if actual.get(..start) != Some(&declared[..start]) {
            return;
        }
        let end = start + variable_len(&declared[start..]);
        let length = type_len(&actual[start..]);
        found
            .entry(declared[start..end].to_owned())
            .or_insert_with(|| actual[start..start + length].to_owned());
        declared = &declared[end..];
        actual = &actual[start + length..];
    }
}

/// 先頭の一つの型の長さ。外側の区切りか閉じ括弧の手前で終わる。
fn type_len(ty: &str) -> usize {
    let mut depth = 0_usize;
    let mut previous = ' ';
    for (offset, character) in ty.char_indices() {
        match character {
            '(' | '[' | '{' | '<' => depth += 1,
            '>' if previous == '-' => {}
            ')' | ']' | '}' | '>' if depth == 0 => return offset,
            ')' | ']' | '}' | '>' => depth -= 1,
            ',' | ';' if depth == 0 => return offset,
            _ => {}
        }
        previous = character;
    }
    ty.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declared_types_bind_variables_at_any_depth() {
        let outer = TypeBindings::infer([("'t1", "u8")], &TypeBindings::default());
        let inner = TypeBindings::infer(
            [
                ("Atomic<'t10>", "Atomic<'t1>"),
                (
                    "('t2, {name: 't3}) -> 't4",
                    "((i64) -> Str, {name: [i32]}) -> Option<u16>",
                ),
                ("Buffer<'t5>", "List<Str>"),
            ],
            &outer,
        );
        assert_eq!(inner.resolve("'t10"), "u8");
        assert_eq!(inner.resolve("'t2"), "(i64) -> Str");
        assert_eq!(inner.resolve("Pair<'t3, 't4>"), "Pair<[i32], Option<u16>>");
        assert_eq!(inner.resolve("'t5"), "'t5");
        assert_eq!(inner.resolve("'t1"), "'t1");
    }
}
