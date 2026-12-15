use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fmt;

pub const EMBEDDING_MAP_SCHEMA_VERSION: &str = "reml.embedding-map/1";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ByteSpan {
    pub start: usize,
    pub end: usize,
}

impl ByteSpan {
    fn contains(self, byte: usize) -> bool {
        self.start <= byte && byte < self.end
    }

    fn contains_span(self, other: Self) -> bool {
        self.start <= other.start && other.end <= self.end
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Utf16Position {
    pub line: u32,
    pub character: u32,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Utf16Range {
    pub start: Utf16Position,
    pub end: Utf16Position,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct EmbeddingTransformSegmentV1 {
    pub host: ByteSpan,
    pub local: ByteSpan,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct EmbeddingSegmentV1 {
    pub id: String,
    pub dsl_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    pub depth: u32,
    pub host: ByteSpan,
    pub local_length: usize,
    pub transform: Vec<EmbeddingTransformSegmentV1>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct EmbeddingMapV1 {
    pub schema_version: String,
    pub document_uri: String,
    pub generation: u64,
    pub segments: Vec<EmbeddingSegmentV1>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EmbeddingMapError {
    pub code: &'static str,
    pub message: String,
}

impl EmbeddingMapError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for EmbeddingMapError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for EmbeddingMapError {}

impl EmbeddingMapV1 {
    pub fn validate(&self, host_text: &str) -> Result<(), EmbeddingMapError> {
        if self.schema_version != EMBEDDING_MAP_SCHEMA_VERSION {
            return Err(EmbeddingMapError::new(
                "embedding.map.schema_unsupported",
                format!("unsupported schema: {}", self.schema_version),
            ));
        }
        if self.generation == 0 {
            return Err(EmbeddingMapError::new(
                "embedding.map.generation_invalid",
                "generation must be greater than zero",
            ));
        }
        let mut ids = HashSet::new();
        let by_id = self
            .segments
            .iter()
            .map(|segment| (segment.id.as_str(), segment))
            .collect::<HashMap<_, _>>();
        for segment in &self.segments {
            if segment.id.is_empty() || !ids.insert(segment.id.as_str()) {
                return Err(EmbeddingMapError::new(
                    "embedding.map.segment_duplicate",
                    format!("duplicate or empty segment id: {}", segment.id),
                ));
            }
            validate_byte_span(host_text, segment.host)?;
            if segment.host.start == segment.host.end || segment.transform.is_empty() {
                return Err(EmbeddingMapError::new(
                    "embedding.map.segment_invalid",
                    format!("segment `{}` is empty or has no transform", segment.id),
                ));
            }
            let mut previous_host_end = segment.host.start;
            let mut previous_local_end = 0;
            for mapping in &segment.transform {
                if !segment.host.contains_span(mapping.host)
                    || mapping.host.start < previous_host_end
                    || mapping.local.start != previous_local_end
                    || mapping.local.end > segment.local_length
                    || mapping.host.end.saturating_sub(mapping.host.start)
                        != mapping.local.end.saturating_sub(mapping.local.start)
                {
                    return Err(EmbeddingMapError::new(
                        "embedding.map.transform_invalid",
                        format!("segment `{}` has a non-bijective transform", segment.id),
                    ));
                }
                validate_byte_span(host_text, mapping.host)?;
                previous_host_end = mapping.host.end;
                previous_local_end = mapping.local.end;
            }
            if previous_local_end != segment.local_length {
                return Err(EmbeddingMapError::new(
                    "embedding.map.transform_invalid",
                    format!("segment `{}` does not cover local text", segment.id),
                ));
            }
            match &segment.parent_id {
                Some(parent_id) => {
                    let parent = by_id.get(parent_id.as_str()).ok_or_else(|| {
                        EmbeddingMapError::new(
                            "embedding.map.parent_unresolved",
                            format!("segment `{}` parent is unresolved", segment.id),
                        )
                    })?;
                    if !parent.host.contains_span(segment.host)
                        || segment.depth != parent.depth.saturating_add(1)
                    {
                        return Err(EmbeddingMapError::new(
                            "embedding.map.parent_invalid",
                            format!("segment `{}` parent/depth is inconsistent", segment.id),
                        ));
                    }
                }
                None if segment.depth != 0 => {
                    return Err(EmbeddingMapError::new(
                        "embedding.map.parent_invalid",
                        format!("root segment `{}` has non-zero depth", segment.id),
                    ));
                }
                None => {}
            }
        }
        for (index, left) in self.segments.iter().enumerate() {
            for right in self.segments.iter().skip(index + 1) {
                let overlaps = left.host.start < right.host.end && right.host.start < left.host.end;
                if overlaps
                    && !left.host.contains_span(right.host)
                    && !right.host.contains_span(left.host)
                {
                    return Err(EmbeddingMapError::new(
                        "embedding.map.overlap_invalid",
                        format!("segments `{}` and `{}` cross", left.id, right.id),
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn deepest_segment_at_host_byte(
        &self,
        generation: u64,
        byte: usize,
    ) -> Result<&EmbeddingSegmentV1, EmbeddingMapError> {
        self.require_generation(generation)?;
        let candidates = self
            .segments
            .iter()
            .filter(|segment| segment.host.contains(byte))
            .collect::<Vec<_>>();
        let depth = candidates
            .iter()
            .map(|segment| segment.depth)
            .max()
            .ok_or_else(|| {
                EmbeddingMapError::new(
                    "embedding.map.route_missing",
                    format!("no embedding contains host byte {byte}"),
                )
            })?;
        let deepest = candidates
            .into_iter()
            .filter(|segment| segment.depth == depth)
            .collect::<Vec<_>>();
        if deepest.len() != 1 {
            return Err(EmbeddingMapError::new(
                "embedding.map.ambiguous",
                format!("host byte {byte} has multiple deepest routes"),
            ));
        }
        Ok(deepest[0])
    }

    pub fn host_to_local(
        &self,
        host_text: &str,
        local_text: &str,
        generation: u64,
        position: Utf16Position,
    ) -> Result<(&EmbeddingSegmentV1, Utf16Position), EmbeddingMapError> {
        self.validate(host_text)?;
        let host_byte = utf16_position_to_byte(host_text, position)?;
        let segment = self.deepest_segment_at_host_byte(generation, host_byte)?;
        let local_byte = project_byte(&segment.transform, host_byte, true)?;
        if local_byte > segment.local_length || local_text.len() != segment.local_length {
            return Err(EmbeddingMapError::new(
                "embedding.map.local_text_mismatch",
                format!("segment `{}` local text length changed", segment.id),
            ));
        }
        Ok((segment, byte_to_utf16_position(local_text, local_byte)?))
    }

    pub fn local_to_host(
        &self,
        segment_id: &str,
        host_text: &str,
        local_text: &str,
        generation: u64,
        position: Utf16Position,
    ) -> Result<Utf16Position, EmbeddingMapError> {
        self.validate(host_text)?;
        self.require_generation(generation)?;
        let segment = self
            .segments
            .iter()
            .find(|segment| segment.id == segment_id)
            .ok_or_else(|| {
                EmbeddingMapError::new(
                    "embedding.map.segment_unresolved",
                    format!("unknown segment: {segment_id}"),
                )
            })?;
        if local_text.len() != segment.local_length {
            return Err(EmbeddingMapError::new(
                "embedding.map.local_text_mismatch",
                format!("segment `{segment_id}` local text length changed"),
            ));
        }
        let local_byte = utf16_position_to_byte(local_text, position)?;
        let host_byte = project_byte(&segment.transform, local_byte, false)?;
        byte_to_utf16_position(host_text, host_byte)
    }

    /// Projects a host diagnostic range into the UTF-16 range of the deepest embedded document.
    pub fn host_range_to_local(
        &self,
        host_text: &str,
        local_text: &str,
        generation: u64,
        range: Utf16Range,
    ) -> Result<(&EmbeddingSegmentV1, Utf16Range), EmbeddingMapError> {
        self.validate(host_text)?;
        let start = utf16_position_to_byte(host_text, range.start)?;
        let end = utf16_position_to_byte(host_text, range.end)?;
        if start > end {
            return Err(EmbeddingMapError::new(
                "embedding.map.range_invalid",
                "diagnostic range start is after end",
            ));
        }
        let segment = self.deepest_segment_at_host_byte(generation, start)?;
        if end > segment.host.end {
            return Err(EmbeddingMapError::new(
                "embedding.map.escape",
                "diagnostic range escapes the selected embedding",
            ));
        }
        let local_start = project_byte(&segment.transform, start, true)?;
        let local_end = project_byte(&segment.transform, end, true)?;
        if local_text.len() != segment.local_length {
            return Err(EmbeddingMapError::new(
                "embedding.map.local_text_mismatch",
                format!("segment `{}` local text length changed", segment.id),
            ));
        }
        Ok((
            segment,
            Utf16Range {
                start: byte_to_utf16_position(local_text, local_start)?,
                end: byte_to_utf16_position(local_text, local_end)?,
            },
        ))
    }

    /// Projects an embedded diagnostic or edit range into the host document's UTF-16 range.
    pub fn local_range_to_host(
        &self,
        segment_id: &str,
        host_text: &str,
        local_text: &str,
        generation: u64,
        range: Utf16Range,
    ) -> Result<Utf16Range, EmbeddingMapError> {
        let start =
            self.local_to_host(segment_id, host_text, local_text, generation, range.start)?;
        let end = self.local_to_host(segment_id, host_text, local_text, generation, range.end)?;
        let start_byte = utf16_position_to_byte(host_text, start)?;
        let end_byte = utf16_position_to_byte(host_text, end)?;
        if start_byte > end_byte {
            return Err(EmbeddingMapError::new(
                "embedding.map.range_invalid",
                "projected edit range start is after end",
            ));
        }
        Ok(Utf16Range { start, end })
    }

    fn require_generation(&self, generation: u64) -> Result<(), EmbeddingMapError> {
        if generation != self.generation {
            return Err(EmbeddingMapError::new(
                "embedding.map.stale_generation",
                format!("requested {generation}, current {}", self.generation),
            ));
        }
        Ok(())
    }
}

fn project_byte(
    mappings: &[EmbeddingTransformSegmentV1],
    byte: usize,
    host_to_local: bool,
) -> Result<usize, EmbeddingMapError> {
    for mapping in mappings {
        let (source, target) = if host_to_local {
            (mapping.host, mapping.local)
        } else {
            (mapping.local, mapping.host)
        };
        if source.start <= byte && byte <= source.end {
            return Ok(target.start + byte.saturating_sub(source.start));
        }
    }
    Err(EmbeddingMapError::new(
        "embedding.map.escape",
        "position falls in removed indentation or outside a mapped segment",
    ))
}

fn validate_byte_span(text: &str, span: ByteSpan) -> Result<(), EmbeddingMapError> {
    if span.start > span.end
        || span.end > text.len()
        || !text.is_char_boundary(span.start)
        || !text.is_char_boundary(span.end)
    {
        return Err(EmbeddingMapError::new(
            "embedding.map.utf8_boundary",
            format!("invalid UTF-8 byte span {}..{}", span.start, span.end),
        ));
    }
    Ok(())
}

pub fn utf16_position_to_byte(
    text: &str,
    position: Utf16Position,
) -> Result<usize, EmbeddingMapError> {
    let line_start = if position.line == 0 {
        0
    } else {
        text.char_indices()
            .filter(|(_, character)| *character == '\n')
            .nth(position.line.saturating_sub(1) as usize)
            .map(|(byte, character)| byte + character.len_utf8())
            .ok_or_else(|| {
                EmbeddingMapError::new("embedding.map.position_invalid", "line is out of range")
            })?
    };
    let line_end = text[line_start..]
        .find('\n')
        .map(|offset| line_start + offset)
        .unwrap_or(text.len());
    let line = &text[line_start..line_end];
    let mut units = 0_u32;
    for (byte, character) in line.char_indices() {
        if units == position.character {
            return Ok(line_start + byte);
        }
        units = units
            .checked_add(character.len_utf16() as u32)
            .ok_or_else(|| {
                EmbeddingMapError::new("embedding.map.position_invalid", "UTF-16 column overflow")
            })?;
        if units > position.character {
            return Err(EmbeddingMapError::new(
                "embedding.map.position_invalid",
                "position splits a UTF-16 surrogate pair",
            ));
        }
    }
    if units == position.character {
        Ok(line_end)
    } else {
        Err(EmbeddingMapError::new(
            "embedding.map.position_invalid",
            "UTF-16 column is out of range",
        ))
    }
}

pub fn byte_to_utf16_position(text: &str, byte: usize) -> Result<Utf16Position, EmbeddingMapError> {
    if byte > text.len() || !text.is_char_boundary(byte) {
        return Err(EmbeddingMapError::new(
            "embedding.map.utf8_boundary",
            format!("invalid UTF-8 byte offset {byte}"),
        ));
    }
    let prefix = &text[..byte];
    let line = prefix.bytes().filter(|byte| *byte == b'\n').count() as u32;
    let line_start = prefix.rfind('\n').map(|index| index + 1).unwrap_or(0);
    let character = text[line_start..byte].encode_utf16().count() as u32;
    Ok(Utf16Position { line, character })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nested_map() -> (String, EmbeddingMapV1) {
        let host = "head\n  α😀\n    sql\ntail".to_string();
        let outer_start = host.find("α").unwrap();
        let outer_second = host.find("sql").unwrap();
        let inner_end = outer_second + 3;
        let map = EmbeddingMapV1 {
            schema_version: EMBEDDING_MAP_SCHEMA_VERSION.into(),
            document_uri: "file:///fixture.md".into(),
            generation: 7,
            segments: vec![
                EmbeddingSegmentV1 {
                    id: "outer".into(),
                    dsl_id: "reml".into(),
                    parent_id: None,
                    depth: 0,
                    host: ByteSpan {
                        start: outer_start,
                        end: inner_end,
                    },
                    local_length: "α😀\nsql".len(),
                    transform: vec![
                        EmbeddingTransformSegmentV1 {
                            host: ByteSpan {
                                start: outer_start,
                                end: outer_start + "α😀\n".len(),
                            },
                            local: ByteSpan {
                                start: 0,
                                end: "α😀\n".len(),
                            },
                        },
                        EmbeddingTransformSegmentV1 {
                            host: ByteSpan {
                                start: outer_second,
                                end: inner_end,
                            },
                            local: ByteSpan {
                                start: "α😀\n".len(),
                                end: "α😀\nsql".len(),
                            },
                        },
                    ],
                },
                EmbeddingSegmentV1 {
                    id: "inner".into(),
                    dsl_id: "sql".into(),
                    parent_id: Some("outer".into()),
                    depth: 1,
                    host: ByteSpan {
                        start: outer_second,
                        end: inner_end,
                    },
                    local_length: 3,
                    transform: vec![EmbeddingTransformSegmentV1 {
                        host: ByteSpan {
                            start: outer_second,
                            end: inner_end,
                        },
                        local: ByteSpan { start: 0, end: 3 },
                    }],
                },
            ],
        };
        (host, map)
    }

    #[test]
    fn nested_spans_select_deepest_region_and_roundtrip_utf16() {
        let (host, map) = nested_map();
        map.validate(&host).unwrap();
        let inner_byte = host.find("sql").unwrap();
        assert_eq!(
            map.deepest_segment_at_host_byte(7, inner_byte).unwrap().id,
            "inner"
        );
        let emoji = Utf16Position {
            line: 1,
            character: 3,
        };
        let (segment, local) = map.host_to_local(&host, "α😀\nsql", 7, emoji).unwrap();
        assert_eq!(segment.id, "outer");
        assert_eq!(
            local,
            Utf16Position {
                line: 0,
                character: 1
            }
        );
        assert_eq!(
            map.local_to_host("outer", &host, "α😀\nsql", 7, local)
                .unwrap(),
            emoji
        );
        let diagnostic = Utf16Range {
            start: Utf16Position {
                line: 0,
                character: 1,
            },
            end: Utf16Position {
                line: 0,
                character: 3,
            },
        };
        assert_eq!(
            map.local_range_to_host("outer", &host, "α😀\nsql", 7, diagnostic)
                .unwrap(),
            Utf16Range {
                start: Utf16Position {
                    line: 1,
                    character: 3,
                },
                end: Utf16Position {
                    line: 1,
                    character: 5,
                },
            }
        );
    }

    #[test]
    fn rejects_stale_escaping_surrogate_and_ambiguous_positions() {
        let (host, mut map) = nested_map();
        assert_eq!(
            map.deepest_segment_at_host_byte(6, host.find("sql").unwrap())
                .unwrap_err()
                .code,
            "embedding.map.stale_generation"
        );
        let indent = Utf16Position {
            line: 2,
            character: 1,
        };
        assert_eq!(
            map.host_to_local(&host, "α😀\nsql", 7, indent)
                .unwrap_err()
                .code,
            "embedding.map.escape"
        );
        assert_eq!(
            utf16_position_to_byte(
                "😀",
                Utf16Position {
                    line: 0,
                    character: 1
                }
            )
            .unwrap_err()
            .code,
            "embedding.map.position_invalid"
        );
        let mut duplicate = map.segments[1].clone();
        duplicate.id = "inner-2".into();
        map.segments.push(duplicate);
        assert_eq!(
            map.deepest_segment_at_host_byte(7, host.find("sql").unwrap())
                .unwrap_err()
                .code,
            "embedding.map.ambiguous"
        );
    }
}
