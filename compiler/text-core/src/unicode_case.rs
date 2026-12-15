//! 実行系で共有するバージョン固定のUnicodeケース変換。

#[path = "unicode_case_tables.rs"]
mod tables;
use tables::{CASED, CASEFOLD, CASE_IGNORABLE, LOWERCASE, UPPERCASE};

pub const UNICODE_VERSION: &str = tables::VERSION;

pub fn to_casefold(input: &str) -> String {
    if input.is_ascii() {
        return input.to_ascii_lowercase();
    }
    map_case(input, CASEFOLD)
}

pub fn to_uppercase(input: &str) -> String {
    if input.is_ascii() {
        return input.to_ascii_uppercase();
    }
    map_case(input, UPPERCASE)
}

/// 文字列全体を変換するときは、単語末尾のギリシャ語シグマを処理する。
pub fn to_lowercase(input: &str) -> String {
    if input.is_ascii() {
        return input.to_ascii_lowercase();
    }
    if !input.contains('Σ') {
        return map_case(input, LOWERCASE);
    }
    let mut output = String::with_capacity(input.len());
    let mut preceding_cased = false;
    for (index, scalar) in input.char_indices() {
        if scalar == 'Σ'
            && preceding_cased
            && !input[index + scalar.len_utf8()..]
                .chars()
                .find(|next| !has_property(CASE_IGNORABLE, *next))
                .is_some_and(|next| has_property(CASED, next))
        {
            output.push('ς');
        } else {
            push_mapping(&mut output, LOWERCASE, scalar);
        }
        if !has_property(CASE_IGNORABLE, scalar) {
            preceding_cased = has_property(CASED, scalar);
        }
    }
    output
}

pub fn push_scalar_lowercase(output: &mut String, scalar: char) {
    push_mapping(output, LOWERCASE, scalar);
}

pub fn push_scalar_uppercase(output: &mut String, scalar: char) {
    push_mapping(output, UPPERCASE, scalar);
}

fn map_case(input: &str, table: &[(char, &str)]) -> String {
    let mut output = String::with_capacity(input.len());
    for scalar in input.chars() {
        push_mapping(&mut output, table, scalar);
    }
    output
}

fn push_mapping(output: &mut String, table: &[(char, &str)], scalar: char) {
    match table.binary_search_by_key(&scalar, |&(key, _)| key) {
        Ok(index) => output.push_str(table[index].1),
        Err(_) => output.push(scalar),
    }
}

fn has_property(ranges: &[(char, char)], scalar: char) -> bool {
    let index = ranges.partition_point(|&(_, end)| end < scalar);
    ranges.get(index).is_some_and(|&(start, _)| start <= scalar)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn final_sigma_skips_case_ignorable_scalars() {
        assert_eq!(to_lowercase("ΟΣ"), "ος");
        assert_eq!(to_lowercase("Ο\u{0301}Σ\u{0301}"), "ο\u{0301}ς\u{0301}");
        assert_eq!(to_lowercase("ΟΣ\u{0301}Α"), "οσ\u{0301}α");
        assert_eq!(to_lowercase("Σ"), "σ");
    }

    #[test]
    fn case_mappings_use_unicode_17() {
        assert_eq!(to_lowercase("\u{16EA0} İ"), "\u{16EBB} i\u{0307}");
        assert_eq!(to_uppercase("\u{16EBB} ß"), "\u{16EA0} SS");
    }
}
