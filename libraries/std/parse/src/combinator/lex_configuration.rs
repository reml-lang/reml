//! Lex configuration and the shared process-wide registry of typed whitespace parsers.
use super::{
    lex_uses_ascii_compat, whitespace_parser, HashMap, Lazy, Map, Mutex, Parser, ParserId,
    RunConfig, Value,
};

pub(super) static TYPED_LEX_SPACES: Lazy<Mutex<HashMap<u32, Parser<()>>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

/// Drop the previous Parser returned by insert in the same statement, before releasing the lock guard.
#[inline(always)]
pub(super) fn register(parser: Parser<()>) -> ParserId {
    let id = parser.id();
    TYPED_LEX_SPACES
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .insert(id.as_u32(), parser);
    id
}

#[inline(always)]
pub(super) fn ascii_profile(lex: Option<&Map<String, Value>>) -> bool {
    lex.and_then(|lex| lex.get("profile").or_else(|| lex.get("identifier_profile")))
        .and_then(Value::as_str)
        .map(|label| label == "ascii-compat")
        .unwrap_or(false)
}

/// Keep the Mutex guard from the if-let condition alive through the branch, including after lookup.
#[inline(always)]
pub(super) fn decode_space(run_config: &RunConfig) -> Option<Parser<()>> {
    let lex = run_config.extensions.get("lex")?;
    let ascii_only = lex_uses_ascii_compat(run_config);
    let parser_id = choose_id(lex);
    if let Some(parser) = TYPED_LEX_SPACES
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .get(&parser_id.as_u32())
        .cloned()
    {
        return Some(parser);
    }
    let space = configured_parser(parser_id, ascii_only);
    Some(space)
}

#[inline(always)]
fn choose_id(lex: &Map<String, Value>) -> ParserId {
    lex.get("space_id")
        .and_then(Value::as_u64)
        .map(|raw| ParserId::from_raw(raw as u32))
        .unwrap_or_else(ParserId::fresh)
}

#[inline(always)]
fn configured_parser(parser_id: ParserId, ascii_only: bool) -> Parser<()> {
    Parser::with_id(parser_id, move |state| {
        whitespace_parser::optional(state, ascii_only)
    })
}

#[cfg(test)]
mod tests;
