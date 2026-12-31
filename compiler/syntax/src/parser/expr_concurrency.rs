//! `scope` 式と `race` 式を読む。どの `scope` と `race` が式の始まりかは、構文解析の前にトークンの並びから決める。

use super::ast::{
    Decl, DeclKind, Expr, ExprKind, HandlerEntry, ImplItem, InterpolatedStringSegment, LiteralKind,
    Module, RaceArm, Stmt, StmtKind, TraitItemKind,
};
use super::{range_to_span, token_driver::has_line_break, Ident, Pattern, TokenKind};
use crate::diagnostic::{DiagnosticDomain, DiagnosticSeverity, FrontendDiagnostic};
use crate::error::Recoverability;
use crate::parser::parse_error::Simple;
use crate::span::Span;
use chumsky::{prelude::*, Parser as ChumskyParser};
use std::ops::Range;

/// 構文解析の前に決めた、読み分けの結果。どれもソース上の位置で、昇順に並ぶ。
#[derive(Default)]
pub(super) struct ConcurrencySyntax {
    /// 行頭のトークンと、`race` の枝を区切る `|`。ここにある `|` はビット演算子ではない。
    pub(super) bar_boundaries: Vec<usize>,
    /// `race` の枝に、波括弧も丸括弧も付けずに書いた `match … with`。
    bare_matches: Vec<usize>,
    /// `match` か `race` の枝に、波括弧も丸括弧も付けずに書いた `race with`。
    bare_races: Vec<usize>,
    /// 廃止した `async` と `await`。
    retired: Vec<(TokenKind, Range<usize>)>,
}

/// 本体の `{` が続く構文の見出し。見出しの中の `scope {` は、名前と本体に分けて読む。
struct Header {
    keyword: TokenKind,
    start: usize,
    body_closed: bool,
}

/// `match … with` か `race with` の、波括弧のない枝の並び。
struct Arms {
    race: bool,
    /// 今の枝で、まだ `else` と組になっていない `if` の数。
    open_ifs: usize,
}

/// 括弧1組の中の状態。
#[derive(Default)]
struct Frame {
    headers: Vec<Header>,
    /// 波括弧のない枝の並び。後ろほど内側。
    arms: Vec<Arms>,
    race: bool,
    match_arms: bool,
    brace: bool,
}

impl Frame {
    fn in_race(&self) -> bool {
        self.race || self.arms.iter().any(|arms| arms.race)
    }

    fn in_arms(&self) -> bool {
        self.race || self.match_arms || !self.arms.is_empty()
    }

    /// `else` と組になる `if` が枝の中になければ、枝の並びはその前で終わる。
    fn close_arms_at_else(&mut self) {
        while let Some(arms) = self.arms.last_mut() {
            if arms.open_ifs > 0 {
                arms.open_ifs -= 1;
                return;
            }
            self.arms.pop();
        }
    }
}

/// 改行をまたいで、前の行の式が続くか。続かなければ新しい文が始まる。
fn continues_line(previous: TokenKind, token: TokenKind) -> bool {
    use TokenKind::*;
    let ends_expression = matches!(
        previous,
        Identifier
            | UpperIdentifier
            | IntLiteral
            | FloatLiteral
            | CharLiteral
            | StringLiteral
            | KeywordSelf
            | KeywordTrue
            | KeywordFalse
            | KeywordReturn
            | KeywordBreak
            | KeywordContinue
            | RParen
            | RBracket
            | RBrace
            | Semicolon
    );
    !ends_expression
        || matches!(
            token,
            Bar | PipeForward
                | Dot
                | Arrow
                | KeywordThen
                | KeywordElse
                | KeywordDo
                | KeywordWith
                | KeywordWhen
        )
}

/// 見出しの途中で閉じた `{ … }` の後に、同じ行で見出しの式が続くか。
fn continues_header(token: TokenKind) -> bool {
    use TokenKind::*;
    matches!(
        token,
        LBrace
            | LParen
            | LBracket
            | Dot
            | Plus
            | Minus
            | Star
            | Slash
            | Percent
            | Power
            | EqEq
            | NotEqual
            | Lt
            | Le
            | Gt
            | Ge
            | LogicalAnd
            | LogicalOr
            | PipeForward
            | DotDot
            | Ampersand
            | Caret
            | KeywordAs
            | KeywordThen
            | KeywordWith
            | KeywordDo
    )
}

/// 直後の語が式ではなく名前になるトークンか。
fn names_declaration(token: TokenKind) -> bool {
    use TokenKind::*;
    matches!(
        token,
        Dot | ColonColon
            | KeywordModule
            | KeywordEffect
            | KeywordHandler
            | KeywordType
            | KeywordStruct
            | KeywordEnum
            | KeywordTrait
            | KeywordImpl
            | KeywordWith
    )
}

/// 廃止した `async` と `await` の後に、その対象が続くか。続かなければ普通の名前として読む。
fn starts_retired_operand(token: TokenKind, spaced: bool) -> bool {
    use TokenKind::*;
    match token {
        LParen | LBracket => spaced,
        LBrace | Identifier | UpperIdentifier | IntLiteral | StringLiteral | KeywordFn
        | KeywordMove | KeywordUnsafe | KeywordAsync | KeywordAwait | KeywordJoin
        | KeywordSpawn | KeywordTry | KeywordIf | KeywordMatch | KeywordPerform => true,
        _ => false,
    }
}

impl ConcurrencySyntax {
    /// トークンの並びを一度だけ走査する。名前として使う `async` と `await` は識別子に直す。
    pub(super) fn classify(
        tokens: &mut [(TokenKind, Range<usize>)],
        source: &str,
        line_starts: &[usize],
    ) -> Self {
        let mut found = Self {
            bar_boundaries: line_starts.to_vec(),
            ..Self::default()
        };
        let mut frames = vec![Frame::default()];
        let mut opens_race = None;
        let mut opens_bare_race = None;
        for index in 0..tokens.len() {
            let (token, span) = tokens[index].clone();
            let same_line = |left: usize| {
                let (_, before) = tokens.get(left)?;
                let (kind, after) = tokens.get(left + 1)?;
                (!has_line_break(source, before.end, after.start))
                    .then_some((*kind, after.start > before.end))
            };
            let next = same_line(index);
            let previous = index.checked_sub(1).map(|i| tokens[i].0);
            let member = matches!(previous, Some(TokenKind::Dot | TokenKind::ColonColon));
            if matches!(token, TokenKind::KeywordAsync | TokenKind::KeywordAwait) {
                if member || !next.is_some_and(|(kind, gap)| starts_retired_operand(kind, gap)) {
                    tokens[index].0 = TokenKind::Identifier;
                } else {
                    found.retired.push((token, span));
                }
                continue;
            }
            match token {
                TokenKind::LBrace | TokenKind::LParen | TokenKind::LBracket => {
                    frames.push(Frame {
                        race: opens_race == Some(index),
                        match_arms: opens_race != Some(index)
                            && token == TokenKind::LBrace
                            && tokens
                                .get(index + 1)
                                .is_some_and(|(kind, _)| *kind == TokenKind::Bar),
                        brace: token == TokenKind::LBrace,
                        ..Frame::default()
                    });
                    continue;
                }
                TokenKind::RBrace | TokenKind::RParen | TokenKind::RBracket => {
                    let brace = frames.len() > 1 && frames.pop().is_some_and(|frame| frame.brace);
                    let frame = frames.last_mut().expect("最も外側の枠は取り除かない");
                    if brace && !frame.headers.is_empty() {
                        if next.is_some_and(|(kind, _)| continues_header(kind)) {
                            for header in &mut frame.headers {
                                header.body_closed = true;
                            }
                        } else {
                            frame.headers.pop();
                        }
                    }
                    continue;
                }
                _ => {}
            }
            let frame = frames.last_mut().expect("最も外側の枠は取り除かない");
            if line_starts.binary_search(&span.start).is_ok() {
                frame.headers.retain(|header| !header.body_closed);
                if frame.headers.is_empty()
                    && !previous.is_some_and(|previous| continues_line(previous, token))
                {
                    frame.arms.clear();
                }
            }
            match token {
                TokenKind::KeywordIf
                | TokenKind::KeywordWhile
                | TokenKind::KeywordFor
                | TokenKind::KeywordMatch
                    if !member =>
                {
                    frame.headers.push(Header {
                        keyword: token,
                        start: span.start,
                        body_closed: false,
                    });
                    if token == TokenKind::KeywordIf {
                        if let Some(arms) = frame.arms.last_mut() {
                            arms.open_ifs += 1;
                        }
                    }
                }
                TokenKind::KeywordThen | TokenKind::KeywordDo => {
                    frame.headers.pop();
                }
                // 生成節の `for … ->` では、`->` の後が要素の式になる。
                TokenKind::Arrow => {
                    if frame
                        .headers
                        .last()
                        .is_some_and(|header| header.keyword == TokenKind::KeywordFor)
                    {
                        frame.headers.pop();
                    }
                }
                TokenKind::KeywordWith => {
                    if opens_bare_race == Some(index) {
                        frame.arms.push(Arms {
                            race: true,
                            open_ifs: 0,
                        });
                    } else if frame
                        .headers
                        .last()
                        .is_some_and(|header| header.keyword == TokenKind::KeywordMatch)
                    {
                        let header = frame.headers.pop().expect("直前に確かめた");
                        if frame.in_race() {
                            found.bare_matches.push(header.start);
                        }
                        frame.arms.push(Arms {
                            race: false,
                            open_ifs: 0,
                        });
                    }
                }
                TokenKind::KeywordElse => frame.close_arms_at_else(),
                TokenKind::Semicolon | TokenKind::Comma => {
                    frame.headers.clear();
                    frame.arms.clear();
                }
                TokenKind::Bar => {
                    if frame.in_race() {
                        found.bar_boundaries.push(span.start);
                    }
                    if let Some(arms) = frame.arms.last_mut() {
                        arms.open_ifs = 0;
                    }
                }
                TokenKind::Identifier
                    if frame.headers.is_empty() && !previous.is_some_and(names_declaration) =>
                {
                    let brace_after =
                        |left| same_line(left).is_some_and(|(kind, _)| kind == TokenKind::LBrace);
                    let body_after = |left| {
                        same_line(left).is_some_and(|(kind, _)| {
                            matches!(kind, TokenKind::LBrace | TokenKind::KeywordDo)
                        })
                    };
                    let keyword = match &source[span.clone()] {
                        "scope"
                            if body_after(index)
                                || (next
                                    .is_some_and(|(kind, _)| kind == TokenKind::Identifier)
                                    && body_after(index + 1)) =>
                        {
                            TokenKind::KeywordScope
                        }
                        "race" if brace_after(index) => {
                            opens_race = Some(index + 1);
                            TokenKind::KeywordRace
                        }
                        // `handle race with handler …` の `race` は名前なので、最初の `|` まで見る。
                        "race"
                            if next.is_some_and(|(kind, _)| kind == TokenKind::KeywordWith)
                                && tokens
                                    .get(index + 2)
                                    .is_some_and(|(kind, _)| *kind == TokenKind::Bar) =>
                        {
                            if frame.in_arms() {
                                found.bare_races.push(span.start);
                            }
                            opens_bare_race = Some(index + 1);
                            TokenKind::KeywordRace
                        }
                        _ => continue,
                    };
                    tokens[index].0 = keyword;
                }
                _ => {}
            }
        }
        found.bar_boundaries.sort_unstable();
        found.bare_matches.sort_unstable();
        found.bare_races.sort_unstable();
        found
    }

    /// 廃止した書き方を、1つずつ専用の診断にする。
    pub(super) fn retired_diagnostics(&self) -> impl Iterator<Item = FrontendDiagnostic> + '_ {
        self.retired.iter().map(|(token, span)| {
            let (code, message) = if *token == TokenKind::KeywordAsync {
                (
                    "language.async.retired",
                    "`async` は廃止されました。関数は `fn`、起動は `spawn 式`、後で動かす計算は `() => 式` と書いてください",
                )
            } else {
                (
                    "language.await.retired",
                    "`await` は廃止されました。普通の呼び出しが完了まで待つので、`await` を消してください",
                )
            };
            syntax_error(code, message, range_to_span(span.clone()))
        })
    }
}

/// `scope [名前] { … }` と `scope [名前] do 式`。`do 式` は `{ 式 }` と同じ構文木にする。
pub(super) fn build_scope<'src, I, B, E>(
    lower_ident: I,
    block: &B,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let single = just(TokenKind::KeywordDo)
        .ignore_then(expr.clone())
        .map(|expr| {
            if matches!(expr.kind, ExprKind::Block { .. }) {
                return expr;
            }
            let span = expr.span;
            let statement = Stmt {
                terminated_with_semicolon: false,
                kind: StmtKind::Expr {
                    expr: Box::new(expr),
                },
                span,
            };
            Expr::block(vec![statement], span)
        });
    just(TokenKind::KeywordScope)
        .ignore_then(lower_ident.or_not())
        .then(single.or(block.clone()))
        .map_with_span(|(name, body), span: Range<usize>| Expr {
            span: range_to_span(span),
            kind: ExprKind::Scope {
                name,
                body: Box::new(body),
            },
        })
}

/// `race { | [let パターン =] 式 [-> 式] … }` と、同じ枝を並べる `race with | …`。
pub(super) fn build_race<'src, P, E>(
    syntax: &'src ConcurrencySyntax,
    pattern: &P,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let binding = just(TokenKind::KeywordLet)
        .ignore_then(pattern.clone())
        .then_ignore(just(TokenKind::Assign));
    let arm = just(TokenKind::Bar)
        .ignore_then(binding.or_not())
        .then(expr.clone())
        .then(just(TokenKind::Arrow).ignore_then(expr.clone()).or_not())
        .validate(|((pattern, work), body), span: Range<usize>, emit| {
            if pattern.is_some() && body.is_none() {
                emit(Simple::custom(
                    work.span.end as usize..work.span.end as usize,
                    "`race` の枝で `let` を書いたときは、`-> 式` で枝の値を書いてください",
                ));
            }
            RaceArm {
                pattern,
                work,
                body,
                span: range_to_span(span),
            }
        });
    let arms = arm.repeated().at_least(1);
    let braced = arms
        .clone()
        .delimited_by(just(TokenKind::LBrace), just(TokenKind::RBrace));
    just(TokenKind::KeywordRace)
        .ignore_then(
            just(TokenKind::KeywordWith)
                .ignore_then(arms)
                .or(braced)
                .boxed(),
        )
        .validate(move |arms, span: Range<usize>, emit| {
            if syntax.bare_races.binary_search(&span.start).is_ok() {
                emit(Simple::custom(
                    span.start..span.start + "race".len(),
                    "`match` と `race` の枝では `race { | … }` のように波括弧で書くか、`race` 全体を丸括弧で囲んでください",
                ));
            }
            for arm in &arms {
                let from = syntax
                    .bare_matches
                    .partition_point(|&start| start < arm.span.start as usize);
                for &start in syntax.bare_matches[from..]
                    .iter()
                    .take_while(|&&start| start < arm.span.end as usize)
                    // 内側の `race` の枝は、その `race` が知らせる。
                    .filter(|&&start| !inside_nested_race(arm, start))
                {
                    emit(Simple::custom(
                        start..start + "match".len(),
                        "`race` の枝では `match 値 { | … }` のように波括弧で書くか、`match` 全体を丸括弧で囲んでください",
                    ));
                }
            }
            Expr {
                span: range_to_span(span),
                kind: ExprKind::Race { arms },
            }
        })
}

fn inside_nested_race(arm: &RaceArm, start: usize) -> bool {
    let mut found = false;
    for expr in arm.expressions() {
        walk(expr, false, &mut |expr, _| {
            if matches!(expr.kind, ExprKind::Race { .. }) {
                found |= (expr.span.start as usize..expr.span.end as usize).contains(&start);
            }
        });
    }
    found
}

fn syntax_error(code: &'static str, message: &str, span: Span) -> FrontendDiagnostic {
    FrontendDiagnostic::new(message)
        .with_severity(DiagnosticSeverity::Error)
        .with_domain(DiagnosticDomain::Parser)
        .with_code(code)
        .with_recoverability(Recoverability::Recoverable)
        .with_span(span)
}

/// `spawn` を、同じ関数かラムダの `scope` または `race` の外に書いた場所を知らせる。
pub(super) fn collect_spawn_scope_diagnostics(
    module: &Module,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    let mut report = |expr: &Expr, in_scope: bool| {
        if matches!(expr.kind, ExprKind::Spawn { .. }) && !in_scope {
            diagnostics.push(
                syntax_error(
                    "language.spawn.outside_scope",
                    "`spawn` は、同じ関数かラムダの `scope { … }` または `race { … }` の中に書いてください",
                    expr.span,
                ),
            );
        }
    };
    let report: &mut dyn FnMut(&Expr, bool) = &mut report;
    for function in &module.functions {
        // 補間の式は外側の式と一緒に調べる。
        if function.name.name != "__reml_interpolation__" {
            walk(&function.body, false, report);
        }
    }
    for active in &module.active_patterns {
        walk(&active.body, false, report);
    }
    for decl in &module.decls {
        walk_decl(decl, false, report);
    }
    for expr in &module.exprs {
        walk(expr, false, report);
    }
}

type Visit<'a> = &'a mut dyn FnMut(&Expr, bool);

fn walk_decl(decl: &Decl, scoped: bool, visit: Visit<'_>) {
    match &decl.kind {
        DeclKind::Let { value, .. }
        | DeclKind::Var { value, .. }
        | DeclKind::Const { value, .. } => walk(value, scoped, visit),
        DeclKind::Test(test) => walk(&test.body, false, visit),
        DeclKind::Handler(handler) => walk_entries(&handler.entries, visit),
        DeclKind::Module(module) => {
            for function in &module.body.functions {
                walk(&function.body, false, visit);
            }
            for active in &module.body.active_patterns {
                walk(&active.body, false, visit);
            }
            for decl in &module.body.decls {
                walk_decl(decl, false, visit);
            }
            for expr in &module.body.exprs {
                walk(expr, false, visit);
            }
        }
        DeclKind::Impl(item) => {
            for item in &item.items {
                match item {
                    ImplItem::Function(function) => walk(&function.body, false, visit),
                    ImplItem::Decl(decl) => walk_decl(decl, false, visit),
                }
            }
        }
        DeclKind::Trait(item) => {
            for item in &item.items {
                if let TraitItemKind::Function {
                    default_body: Some(body),
                    ..
                } = &item.kind
                {
                    walk(body, false, visit);
                }
            }
        }
        _ => {}
    }
}

fn walk_entries(entries: &[HandlerEntry], visit: Visit<'_>) {
    for entry in entries {
        match entry {
            HandlerEntry::Operation { body, .. } | HandlerEntry::Return { body, .. } => {
                walk(body, false, visit)
            }
        }
    }
}

fn walk_stmt(stmt: &Stmt, scoped: bool, visit: Visit<'_>) {
    match &stmt.kind {
        StmtKind::Decl { decl } => walk_decl(decl, scoped, visit),
        StmtKind::Expr { expr } => walk(expr, scoped, visit),
        // `defer` は `scope` のタスクが終わった後に動くので、起動したタスクの持ち主がない。
        StmtKind::Defer { expr } => walk(expr, false, visit),
        StmtKind::Expect { condition } | StmtKind::Require { condition } => {
            walk(condition, scoped, visit)
        }
        StmtKind::Assign { target, value } => {
            walk(target, scoped, visit);
            walk(value, scoped, visit);
        }
    }
}

fn walk(expr: &Expr, scoped: bool, visit: Visit<'_>) {
    visit(expr, scoped);
    match &expr.kind {
        ExprKind::Scope { body, .. } => walk(body, true, visit),
        ExprKind::Race { arms } => {
            for arm in arms {
                walk(&arm.work, true, visit);
                // `->` の右側は `race` が終わった後に動く。
                if let Some(body) = &arm.body {
                    walk(body, scoped, visit);
                }
            }
        }
        ExprKind::Lambda { body, .. } | ExprKind::Defer { body } => walk(body, false, visit),
        ExprKind::Handle { handle } => {
            walk(&handle.target, scoped, visit);
            walk_entries(&handle.handler.entries, visit);
        }
        ExprKind::Literal(literal) => match &literal.value {
            LiteralKind::Tuple { elements }
            | LiteralKind::Array { elements }
            | LiteralKind::Buffer { elements }
            | LiteralKind::Set { elements } => {
                for element in elements {
                    walk(element, scoped, visit);
                }
            }
            LiteralKind::Repeat { value, .. } => walk(value, scoped, visit),
            LiteralKind::Record { fields, .. } => {
                for field in fields {
                    walk(&field.value, scoped, visit);
                }
            }
            _ => {}
        },
        ExprKind::InterpolatedString { segments, .. } => {
            for segment in segments {
                if let InterpolatedStringSegment::Expr { expr } = segment {
                    walk(expr, scoped, visit);
                }
            }
        }
        ExprKind::Call { callee, args } => {
            walk(callee, scoped, visit);
            for arg in args {
                walk(arg, scoped, visit);
            }
        }
        ExprKind::PerformCall { call } => walk(&call.argument, scoped, visit),
        ExprKind::Asm(asm) => {
            for operand in &asm.operands {
                walk(&operand.value, scoped, visit);
            }
        }
        ExprKind::LlvmIr(ir) => {
            for input in &ir.inputs {
                walk(input, scoped, visit);
            }
        }
        ExprKind::Pipe { left, right, .. } | ExprKind::Binary { left, right, .. } => {
            walk(left, scoped, visit);
            walk(right, scoped, visit);
        }
        ExprKind::Index { target, index } => {
            walk(target, scoped, visit);
            walk(index, scoped, visit);
        }
        ExprKind::Assign { target, value } => {
            walk(target, scoped, visit);
            walk(value, scoped, visit);
        }
        ExprKind::RecordUpdate { target, fields } => {
            walk(target, scoped, visit);
            for field in fields {
                walk(&field.value, scoped, visit);
            }
        }
        ExprKind::AsCast { expr, .. }
        | ExprKind::Unary { expr, .. }
        | ExprKind::Propagate { expr, .. }
        | ExprKind::Rec { expr }
        | ExprKind::Spawn { expr }
        | ExprKind::Join { expr }
        | ExprKind::Yield { expr } => walk(expr, scoped, visit),
        ExprKind::Resume { value }
        | ExprKind::Return { value: Some(value) }
        | ExprKind::Break { value: Some(value) } => walk(value, scoped, visit),
        ExprKind::FieldAccess { target, .. } | ExprKind::TupleAccess { target, .. } => {
            walk(target, scoped, visit)
        }
        ExprKind::IfElse {
            condition,
            then_branch,
            else_branch,
        } => {
            walk(condition, scoped, visit);
            walk(then_branch, scoped, visit);
            if let Some(branch) = else_branch {
                walk(branch, scoped, visit);
            }
        }
        ExprKind::Match { target, arms } => {
            walk(target, scoped, visit);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    walk(guard, scoped, visit);
                }
                walk(&arm.body, scoped, visit);
            }
        }
        ExprKind::While {
            condition, body, ..
        } => {
            walk(condition, scoped, visit);
            walk(body, scoped, visit);
        }
        ExprKind::For { start, end, .. } => {
            walk(start, scoped, visit);
            walk(end, scoped, visit);
        }
        ExprKind::Loop { body }
        | ExprKind::Unsafe { body }
        | ExprKind::EffectBlock { body, .. } => walk(body, scoped, visit),
        // `defers` は `statements` にある `defer` の写しなので、重ねて調べない。
        ExprKind::Block { statements, .. } => {
            for stmt in statements {
                walk_stmt(stmt, scoped, visit);
            }
        }
        ExprKind::Break { value: None }
        | ExprKind::Return { value: None }
        | ExprKind::Continue
        | ExprKind::FixityLiteral(_)
        | ExprKind::Identifier(_)
        | ExprKind::ModulePath(_)
        | ExprKind::TypeSelection { .. }
        | ExprKind::WitnessSelection { .. } => {}
    }
}

#[cfg(test)]
#[path = "expr_concurrency_tests.rs"]
mod tests;
