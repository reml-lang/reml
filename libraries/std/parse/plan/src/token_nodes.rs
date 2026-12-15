//! Token selection and conversion to owned views. Borrows source and tokens without updating the host or evaluation counters.

use crate::execution_input::position_value;
use crate::{
    lexer, CallbackError, CallbackHost, CallbackRef, Evaluator, PlanValue, Reply, ValueKind,
};
use std::borrow::Cow;
use std::collections::BTreeMap;

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_token_any(&self, start: usize) -> Reply {
        self.input
            .token(start)
            .map(|token| Reply::success(token_value(self.input.source(), token), start, start + 1))
            .unwrap_or_else(|| Reply::failure(self.diagnostic("token", start), start, start))
    }

    pub(super) fn eval_token_kind(&self, kind: u32, start: usize) -> Reply {
        self.input
            .token(start)
            .filter(|token| token.token_kind() == Some(kind))
            .map(|token| Reply::success(token_value(self.input.source(), token), start, start + 1))
            .unwrap_or_else(|| {
                Reply::failure(
                    self.diagnostic(format!("token kind {kind}"), start),
                    start,
                    start,
                )
            })
    }

    pub(super) fn eval_token_lexeme(&self, text: &str, start: usize) -> Reply {
        self.input
            .token(start)
            .filter(|token| {
                self.input
                    .source()
                    .get(token.lexeme_span().start..token.lexeme_span().end)
                    == Some(text)
            })
            .map(|token| Reply::success(token_value(self.input.source(), token), start, start + 1))
            .unwrap_or_else(|| {
                Reply::failure(
                    self.diagnostic(Cow::Owned(text.to_owned()), start),
                    start,
                    start,
                )
            })
    }

    pub(super) fn eval_token_view_any(&self, start: usize) -> Reply {
        self.input
            .token(start)
            .map(|token| {
                Reply::success(
                    token_view_value(self.input.source(), token),
                    start,
                    start + 1,
                )
            })
            .unwrap_or_else(|| Reply::failure(self.diagnostic("token", start), start, start))
    }

    pub(super) fn eval_token_view_kind(&self, kind: u32, start: usize) -> Reply {
        self.input
            .token(start)
            .filter(|token| token.token_kind() == Some(kind))
            .map(|token| {
                Reply::success(
                    token_view_value(self.input.source(), token),
                    start,
                    start + 1,
                )
            })
            .unwrap_or_else(|| {
                Reply::failure(
                    self.diagnostic(format!("token kind {kind}"), start),
                    start,
                    start,
                )
            })
    }

    pub(super) fn eval_token_view_lexeme(&self, text: &str, start: usize) -> Reply {
        self.input
            .token(start)
            .filter(|token| {
                self.input
                    .source()
                    .get(token.lexeme_span().start..token.lexeme_span().end)
                    == Some(text)
            })
            .map(|token| {
                Reply::success(
                    token_view_value(self.input.source(), token),
                    start,
                    start + 1,
                )
            })
            .unwrap_or_else(|| {
                Reply::failure(
                    self.diagnostic(Cow::Owned(text.to_owned()), start),
                    start,
                    start,
                )
            })
    }

    pub(super) fn eval_token_decode(
        &mut self,
        child: crate::NodeId,
        callback: &crate::CallbackRef,
        start: usize,
        depth: usize,
    ) -> Reply {
        let mut reply = self.eval(child, start, depth + 1);
        if let Some(token) = reply.value.take() {
            self.metrics.callback_count = self.metrics.callback_count.saturating_add(1);
            let expected = match callback {
                CallbackRef::Named { output, .. } | CallbackRef::OpaqueClosure { output, .. } => {
                    *output
                }
            };
            let (value, diagnostic) =
                decode_callback_result(self.host.invoke(callback, token.clone()), expected);
            reply.value = Some(PlanValue::Record(BTreeMap::from([
                ("diagnostic".into(), diagnostic),
                ("token".into(), token),
                ("value".into(), value),
            ])));
        }
        reply
    }

    pub(super) fn eval_token_position(&self, start: usize) -> Reply {
        let Some(token) = self.input.token(start) else {
            return Reply::failure(self.diagnostic("token position", start), start, start);
        };

        Reply::success(
            PlanValue::Record(BTreeMap::from([
                ("end".into(), position_value(token.source_span().end)),
                ("start".into(), position_value(token.source_span().start)),
            ])),
            start,
            start,
        )
    }
}

fn token_value(source: &str, token: &lexer::LexToken) -> PlanValue {
    let lexeme = source
        .get(token.lexeme_span().start..token.lexeme_span().end)
        .unwrap_or_default();
    PlanValue::Text(lexeme.into())
}

fn token_view_value(source: &str, token: &lexer::LexToken) -> PlanValue {
    let lexeme = source
        .get(token.lexeme_span().start..token.lexeme_span().end)
        .unwrap_or_default();

    let span = token.source_span();
    let kind = token.token_kind().map_or_else(
        || PlanValue::Variant {
            tag: "None".into(),
            values: Vec::new(),
        },
        |kind| PlanValue::Variant {
            tag: "Some".into(),
            values: vec![PlanValue::Int(i64::from(kind))],
        },
    );
    let channel = match token.channel() {
        lexer::TokenChannel::Main => PlanValue::Text("main".into()),
        lexer::TokenChannel::Trivia => PlanValue::Text("trivia".into()),
        lexer::TokenChannel::Hidden => PlanValue::Text("hidden".into()),
        lexer::TokenChannel::Named(name) => PlanValue::Text(format!("named:{name}").into()),
    };
    PlanValue::Record(BTreeMap::from([
        ("channel".into(), channel),
        ("kind".into(), kind),
        ("lexeme".into(), PlanValue::Text(lexeme.into())),
        (
            "span".into(),
            PlanValue::Record(BTreeMap::from([
                ("end".into(), position_value(span.end)),
                ("start".into(), position_value(span.start)),
            ])),
        ),
    ]))
}

fn decode_callback_result(
    result: Result<PlanValue, CallbackError>,
    expected: ValueKind,
) -> (PlanValue, PlanValue) {
    match result {
        Ok(value) if expected == ValueKind::Any || expected == value.kind() => decoded_value(value),
        Ok(value) => mismatched_decoded_value(value),
        Err(error) => failed_decoded_value(error),
    }
}

fn decoded_value(value: PlanValue) -> (PlanValue, PlanValue) {
    (
        PlanValue::Variant {
            tag: "Some".into(),
            values: vec![value],
        },
        PlanValue::Variant {
            tag: "None".into(),
            values: Vec::new(),
        },
    )
}

fn mismatched_decoded_value(value: PlanValue) -> (PlanValue, PlanValue) {
    (
        PlanValue::Variant {
            tag: "None".into(),
            values: Vec::new(),
        },
        PlanValue::Variant {
            tag: "Some".into(),
            values: vec![PlanValue::Record(BTreeMap::from([
                (
                    "code".into(),
                    PlanValue::Text("parse.token.decode_output_type_mismatch".into()),
                ),
                (
                    "message".into(),
                    PlanValue::Text(format!("actual:{:?}", value.kind()).into()),
                ),
            ]))],
        },
    )
}

fn failed_decoded_value(error: CallbackError) -> (PlanValue, PlanValue) {
    (
        PlanValue::Variant {
            tag: "None".into(),
            values: Vec::new(),
        },
        PlanValue::Variant {
            tag: "Some".into(),
            values: vec![PlanValue::Record(BTreeMap::from([
                ("code".into(), PlanValue::Text(error.code.into())),
                ("message".into(), PlanValue::Text(error.message.into())),
            ]))],
        },
    )
}

#[cfg(test)]
#[path = "token_nodes_tests.rs"]
mod tests;
