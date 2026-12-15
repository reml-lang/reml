pub(super) fn scan_identifier_words(line: &str) -> Vec<(usize, &str)> {
    let bytes = line.as_bytes();
    let mut words = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if is_ident_byte(bytes[index]) {
            let start = index;
            while index < bytes.len() && is_ident_byte(bytes[index]) {
                index += 1;
            }
            words.push((start, &line[start..index]));
        } else {
            index += 1;
        }
    }
    words
}

pub(super) fn byte_column_to_utf16_column(line: &str, byte_column: usize) -> usize {
    line[..byte_column.min(line.len())]
        .chars()
        .map(char::len_utf16)
        .sum()
}

pub(super) fn is_ident_byte(byte: u8) -> bool {
    byte == b'_' || byte.is_ascii_alphanumeric()
}
