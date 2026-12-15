//! 公開例をそのままビルドし、権限拒否を確認する。入力と終了判定は試験時だけ挿入する。
use super::{assert_system_profile_aot, build_system_profile_aot, launch::assert_launch};

const TICKETS: &str = include_str!("../../../../tests/examples/gui/tickets.reml");
const TIMING: &str = include_str!("../../../../tests/examples/gui/timing.reml");

fn replace_once(source: &mut String, anchor: &str, replacement: &str) {
    assert_eq!(source.matches(anchor).count(), 1, "試験の挿入位置 {anchor}");
    *source = source.replacen(anchor, replacement, 1);
}

fn with_status(source: &str) -> String {
    let mut copy = source.to_owned();
    replace_once(
        &mut copy,
        "events: EventStream<GuiEvent>) -> Result<(), GuiError>",
        "events: EventStream<GuiEvent>) -> Result<int, GuiError>",
    );
    replace_once(
        &mut copy,
        "fn start() -> Result<(), GuiError>",
        "fn start() -> Result<int, GuiError>",
    );
    replace_once(&mut copy, "| Ok(_) -> 0", "| Ok(status) -> status");
    copy
}

fn tickets() -> String {
    let mut source = with_status(TICKETS);
    replace_once(&mut source, "  var n = 1", "  var steps = 0\n  var n = 1");
    replace_once(
        &mut source,
        "  loop {",
        r#"  if !screen(n, 800) || (try Gui.activate(win, 2)) then return Ok(10)
  if !(try Gui.activate(win, 3)) then return Ok(11)
  loop {"#,
    );
    replace_once(
        &mut source,
        "      try Gui.controls(win, view(n))",
        r#"      try Gui.controls(win, view(n))
      steps += 1
      if steps == 1 && (n != 2 || !screen(n, 1600)) then return Ok(12)
      if steps == 2 && (n != 3 || !screen(n, 2400)) then return Ok(13)
      if steps < 3 {
        if !(try Gui.activate(win, 3)) then return Ok(14)
      } else if steps == 3 {
        if n != 4 || !screen(n, 2800) then return Ok(15)
        for i in 0..3 { let _ = try Gui.redraw(win) }
        if try Gui.activate(win, 3) then return Ok(16)
        if !(try Gui.activate(win, 2)) then return Ok(17)
      } else if steps == 4 {
        if n != 3 || !screen(n, 2400) then return Ok(18)
        try Gui.request_close(win)
      } else { return Ok(19) }"#,
    );
    replace_once(
        &mut source,
        "if event.kind == GuiMessageKind.Closed || event.kind == GuiMessageKind.End then return Ok(())",
        "if event.kind == GuiMessageKind.Closed then return Ok(if steps == 4 then 0 else 20)\n    if event.kind == GuiMessageKind.End then return Ok(21)",
    );
    source.push_str(
        r#"
fn screen(n: int, price: int) -> bool {
  let items = view(n)
  var row = 0
  for item in items {
    row += 1
    if item.key != row then return false
    if item.button != (row == 2 || row == 3) then return false
    if row == 1 && item.label != "星の劇場　{n}枚　合計 {price} 円" then return false
    if row == 2 && (item.label != "減らす" || item.enabled != (n > 1)) then return false
    if row == 3 && (item.label != "増やす" || item.enabled != (n < 4)) then return false
    if row == 4 && item.label != "4枚目は半額です" then return false
  }
  total(n) == price && row == (if n == 4 then 4 else 3)
}
"#,
    );
    source
}

fn timing(live: bool) -> String {
    let mut source = with_status(TIMING);
    replace_once(
        &mut source,
        "  var x = 0",
        r#"  if hit(135) || !hit(136) || !hit(172) || hit(173) then return Ok(31)
  if advance(306, 1) != 0 || advance(0, 0) != 0 then return Ok(32)
  if !hit(171) || hit(advance(171, 1)) then return Ok(33)
  if hit(135) || !hit(advance(135, 1)) then return Ok(34)
  var x = 0"#,
    );
    // 空白キーの代わりに、実際に提示を要求した位置で一度だけ決定する。
    replace_once(
        &mut source,
        "event.kind == GuiMessageKind.KeyDown && !event.repeat",
        "score == 0 && hit(shown)",
    );
    replace_once(
        &mut source,
        "event.characters == \" \" && hit(shown)",
        "hit(shown)",
    );
    replace_once(
        &mut source,
        "      shown = x",
        "      shown = x\n      if score == 1 { try Gui.request_close(win) }",
    );
    replace_once(
        &mut source,
        "      return Ok(())",
        "      return Ok(if score == 1 then 0 else 35)",
    );
    replace_once(&mut source, "then return Ok(())", "then return Ok(36)");
    if !live {
        // 実窓の初回通知と閉鎖だけを待ち、更新数と入力を固定する。
        replace_once(
            &mut source,
            "  loop {\n    let frame = try Gui.game_frame(win, events, false)",
            r#"  var step = 0
  var frame = try Gui.game_frame(win, events, false)
  loop {
    if step >= 7 { frame = try Gui.game_frame(win, events, false) }"#,
        );
        replace_once(
            &mut source,
            "if frame.running && score == 0 && hit(shown)",
            "if step == 2 || step == 4 || step == 5",
        );
        replace_once(
            &mut source,
            "    x = advance(x, frame.updates)\n    if frame.draw {",
            r#"    if step == 2 && (shown != 135 || x != 138 || score != 0) then return Ok(37)
    if step == 4 && (shown != -1 || x != 0 || score != 1) then return Ok(38)
    if step == 5 && score != 1 then return Ok(39)
    let updates = match step with
      | 0 -> 45
      | 1 -> 1
      | 2 -> 11
      | 3 -> 1
      | _ -> 0
    x = advance(x, updates)
    if step == 0 || step == 2 || step == 6 {"#,
        );
        replace_once(
            &mut source,
            "      if score == 1 { try Gui.request_close(win) }\n    }",
            r#"      if step == 6 { try Gui.request_close(win) }
    }
    if step == 3 && (shown != 171 || x != 174) then return Ok(40)
    step += 1"#,
        );
        replace_once(
            &mut source,
            "if score == 1 then 0",
            "if score == 1 && step >= 7 then 0",
        );
    }
    source
}

#[test]
fn inputs_match_public_sources() {
    for (original, automated) in [
        (TICKETS, tickets()),
        (TIMING, timing(false)),
        (TIMING, timing(true)),
    ] {
        let (helpers, _) = original.split_once("fn run(").unwrap();
        assert!(automated.starts_with(helpers));
    }
}

fn baseline(source: &str, automated: &str) {
    let temp = tempfile::tempdir().unwrap();
    let program = build_system_profile_aot(&temp, "reml-profile-gui", "GuiProfile", "gui", source);
    assert_launch(&program, "reml-profile-gui", &[("", 43)]);
    assert_system_profile_aot("reml-profile-gui", "GuiProfile", "gui", automated);
}

#[test]
#[ignore = "実窓と共通部品を組み込んだランタイムが必要"]
fn tickets_baseline() {
    baseline(TICKETS, &tickets());
}

#[test]
#[ignore = "実窓と表示更新通知を組み込んだランタイムが必要"]
fn timing_baseline() {
    baseline(TIMING, &timing(false));
}

#[test]
#[ignore = "試験窓がフォーカスを取得する対話セッションが必要"]
fn timing_live_clock() {
    assert_system_profile_aot("reml-profile-gui", "GuiProfile", "gui", &timing(true));
}
