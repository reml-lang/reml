//! Builds batch results and takes ownership of diagnostics, CST, and profile fields directly.
use super::{
    write_profile_report, CstBuilder, CstNode, CstOutput, Input, MemoTable, ParseError,
    ParseObserver, ParseResult, ParserProfile, PathBuf, Reply, RunConfig, Span,
};

pub(super) fn from_reply<T>(
    reply: Reply<T>,
    input: &mut Input,
    cfg: &RunConfig,
    debug: bool,
) -> ParseResult<T> {
    match reply {
        Reply::Ok {
            value, span, rest, ..
        } => accepted(value, span, rest, input, cfg, debug),
        Reply::Err { error, .. } => ParseResult::from_error(error, cfg.legacy_result),
    }
}

fn accepted<T>(
    value: T,
    span: Span,
    rest: Input,
    input: &mut Input,
    cfg: &RunConfig,
    debug: bool,
) -> ParseResult<T> {
    if debug {
        eprintln!("[combinator::run_with_state] callback returned ok");
    }
    *input = rest;
    if cfg.require_eof && !input.is_empty() {
        let error = ParseError::new("未消費の入力が残っています", input.position());
        ParseResult::from_error(error, cfg.legacy_result)
    } else {
        if debug {
            eprintln!("[combinator::run_with_state] before from_value");
        }
        ParseResult::from_value(value, span)
    }
}

pub(super) fn from_cst_reply<T>(
    reply: Reply<T>,
    input: &mut Input,
    builder: &mut Option<CstBuilder>,
    cfg: &RunConfig,
    debug: bool,
) -> ParseResult<CstOutput<T>> {
    match reply {
        Reply::Ok {
            value, span, rest, ..
        } => accepted_cst(value, span, rest, input, builder, cfg, debug),
        Reply::Err { error, .. } => ParseResult::from_error(error, cfg.legacy_result),
    }
}

fn accepted_cst<T>(
    value: T,
    span: Span,
    rest: Input,
    input: &mut Input,
    builder: &mut Option<CstBuilder>,
    cfg: &RunConfig,
    debug: bool,
) -> ParseResult<CstOutput<T>> {
    if debug {
        eprintln!("[combinator::run_with_state_cst] callback returned ok");
    }
    *input = rest;
    if cfg.require_eof && !input.is_empty() {
        let error = ParseError::new("未消費の入力が残っています", input.position());
        ParseResult::from_error(error, cfg.legacy_result)
    } else {
        cst_value(value, span, input, builder, debug)
    }
}

fn cst_value<T>(
    value: T,
    span: Span,
    input: &Input,
    builder: &mut Option<CstBuilder>,
    debug: bool,
) -> ParseResult<CstOutput<T>> {
    if debug {
        eprintln!("[combinator::run_with_state_cst] before take_cst");
    }
    let cst = take_cst(builder, input).unwrap_or_else(CstNode::empty);
    if debug {
        eprintln!("[combinator::run_with_state_cst] after take_cst");
        eprintln!("[combinator::run_with_state_cst] before from_value");
    }
    ParseResult::from_value(CstOutput { ast: value, cst }, span)
}

pub(super) fn take_cst(builder: &mut Option<CstBuilder>, input: &Input) -> Option<CstNode> {
    let end = input.position();
    builder.take().map(|builder| builder.finish(end))
}

pub(super) fn finish<T>(
    result: &mut ParseResult<T>,
    pending: &mut Vec<ParseError>,
    recovered: &bool,
    observer: &mut Option<ParseObserver>,
    memo: &MemoTable,
) {
    let diagnostics = std::mem::take(pending);
    if !diagnostics.is_empty() {
        result.extend_diagnostics(diagnostics);
    }
    result.recovered |= *recovered;
    attach_profile(result, observer, memo);
}

fn attach_profile<T>(
    result: &mut ParseResult<T>,
    observer: &mut Option<ParseObserver>,
    memo: &MemoTable,
) {
    if let Some((profile, output)) = take_profile(observer, memo) {
        if let Some(path) = output {
            if let Err(err) = write_profile_report(&profile, &path) {
                eprintln!("parse profile 出力に失敗しました: {err}");
            }
        }
        result.profile = Some(profile);
    }
}

pub(super) fn take_profile(
    observer: &mut Option<ParseObserver>,
    memo: &MemoTable,
) -> Option<(ParserProfile, Option<PathBuf>)> {
    let memo_entries = memo.len();
    observer
        .take()
        .and_then(|observer| observer.finalize(memo_entries))
}

#[cfg(test)]
mod tests;
