//! 画像が終端までそろっているかを、画素を展開せずに調べる。

/// PNG の終わりの位置。ブロックの長さか検査値が合わなければ `None`。
pub(super) fn png_end(input: &[u8]) -> Option<usize> {
    let mut start = 8;
    loop {
        let length = read_u32(input, start)? as usize;
        let body = start + 4;
        let checksum = body.checked_add(4)?.checked_add(length)?;
        if crc32(input.get(body..checksum)?) != read_u32(input, checksum)? {
            return None;
        }
        start = checksum + 4;
        if input[body..].starts_with(b"IEND") {
            return Some(start);
        }
    }
}

/// JPEG の終わりの位置。終端の印まで区切りをたどれなければ `None`。
pub(super) fn jpeg_end(input: &[u8]) -> Option<usize> {
    let mut position = 2;
    loop {
        // 画素のデータの中の 0xff は、0x00 か再開の印を伴う。ほかの値なら次の区切りになる。
        let marker = loop {
            position += input.get(position..)?.iter().position(|&b| b == 0xff)?;
            match *input.get(position + 1)? {
                0xff => position += 1,
                0x00 | 0x01 | 0xd0..=0xd7 => position += 2,
                marker => break marker,
            }
        };
        position += 2;
        if marker == 0xd9 {
            return Some(position);
        }
        let length = input.get(position..position + 2)?;
        position += usize::from(u16::from_be_bytes([length[0], length[1]])).max(2);
    }
}

fn read_u32(input: &[u8], start: usize) -> Option<u32> {
    let bytes = input.get(start..start.checked_add(4)?)?;
    Some(u32::from_be_bytes(bytes.try_into().ok()?))
}

/// PNG が使う CRC-32。
fn crc32(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut index = 0;
        while index < 256 {
            let mut value = index as u32;
            let mut bit = 0;
            while bit < 8 {
                value = (value >> 1) ^ if value & 1 == 1 { 0xedb8_8320 } else { 0 };
                bit += 1;
            }
            table[index] = value;
            index += 1;
        }
        table
    };
    !bytes.iter().fold(!0, |crc, &byte| {
        (crc >> 8) ^ TABLE[usize::from(crc as u8 ^ byte)]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_checksum_matches_the_published_value() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    }

    #[test]
    fn jpeg_markers_inside_segments_and_pixels_do_not_end_the_image() {
        let image = [
            &b"\xff\xd8"[..],
            // 縮小画像を含む区切り。中の終端の印は読み飛ばす。
            b"\xff\xe1\x00\x06\xff\xd8\xff\xd9",
            b"\xff\xda\x00\x02\x12\xff\x00\xff\xd0\x34\xff\xff\xd9",
        ]
        .concat();
        assert_eq!(jpeg_end(&image), Some(image.len()));
        assert_eq!(
            jpeg_end(&[&image[..], b"\xff\xd9"].concat()),
            Some(image.len())
        );
        for length in 2..image.len() {
            assert_eq!(jpeg_end(&image[..length]), None, "{length}");
        }
    }

    #[test]
    fn oversized_lengths_are_rejected() {
        for length in [u32::MAX, 1 << 31, 5] {
            let input = [&[0; 8][..], &length.to_be_bytes(), b"IDATabcd"].concat();
            assert_eq!(png_end(&input), None);
        }
    }
}
