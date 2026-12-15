//! 公開 `IoError` の一行表示を各エンジンで揃える。

/// 操作名、対象パス、原因を改行なしで連結する。
pub fn format_line(operation: Option<&str>, path: Option<&str>, message: &str) -> String {
    let mut line = String::new();
    push_escaped(&mut line, operation.unwrap_or("I/O"));
    if let Some(path) = path {
        line.push(' ');
        push_escaped(&mut line, path);
    }
    line.push_str(": ");
    push_escaped(&mut line, message);
    line
}

fn push_escaped(line: &mut String, text: &str) {
    for character in text.chars() {
        match character {
            '\n' => line.push_str("\\n"),
            '\r' => line.push_str("\\r"),
            character => line.push(character),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::format_line;

    #[test]
    fn formats_present_fields_and_escapes_line_breaks() {
        assert_eq!(
            format_line(Some("Open\rRead"), Some("入力\n.txt"), "開けません\r\n詳細"),
            "Open\\rRead 入力\\n.txt: 開けません\\r\\n詳細",
        );
        assert_eq!(format_line(Some("Write"), None, "失敗"), "Write: 失敗");
        assert_eq!(
            format_line(None, Some("入力.txt"), "失敗"),
            "I/O 入力.txt: 失敗"
        );
        assert_eq!(format_line(None, None, "失敗"), "I/O: 失敗");
    }
}
