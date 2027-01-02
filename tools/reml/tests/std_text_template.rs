//! `std.text.template` の7操作を AOT で動かし、描画した文字列、失敗の診断、使い終わった値の解放を確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::path::Path;
use std::process::Command;

const EXPECTED: &str = r#"hello &lt;Reml&gt;
hello <Reml>
-9223372036854775807 18446744073709551615 0.5 null true [a&, 2] {k: -1}
<a&><2>
[&lt;Reml&gt;] [[&lt;Reml&gt;:-9223372036854775807]]
err template.filter.unknown: フィルター `missing` は登録されていません。 登録済みの候補: brackets、refuse。 テンプレートのUTF-8バイト範囲は 10..17 です。 at source
err template.filter.failure: フィルター `refuse` の適用に失敗しました。 テンプレート構文が閉じていません。 テンプレートのUTF-8バイト範囲は 0..2 です。 テンプレートのUTF-8バイト範囲は 10..16 です。 at source
err template.value.missing: missing template value: absent テンプレートのUTF-8バイト範囲は 0..12 です。 at source
err template.control.type: 制御ブロックの `name` には TemplateValue.Bool が必要です。 テンプレートのUTF-8バイト範囲は 0..13 です。 at source
err template.parse: テンプレート構文が閉じていません。 テンプレートのUTF-8バイト範囲は 0..7 です。 at source
err template.output.limit: render output exceeds max_output_bytes
err template.html.unsupported_context: HTMLのタグや属性の内部にテンプレートの構文を置けません。 テンプレートのUTF-8バイト範囲は 9..19 です。 at source
err template.filter.invalid: フィルター名には識別子を指定してください。
(one )(&lt;)(Reml)(&gt;) ok
err template.sink.failure: テンプレートの出力先で書き込みに失敗しました。 対応する開始記号がない埋め込みの終了記号です。 テンプレートのUTF-8バイト範囲は 0..2 です。
"#;
/// フィクスチャが同じ内容を繰り返す回数。
const ROUNDS: usize = 200;
/// 1回に1個でも残れば超える数。何も残らなければ、回数によらず約380個になる。
const LIVE_ALLOCATIONS: usize = 480;

#[test]
fn templates_render_and_release_their_values() {
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/std_text_template.reml");
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    for optimization in ["0", "2"] {
        let artifacts = directory.path().join(optimization);
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["build", "--optimization", optimization, "--keep-artifacts"])
            .arg(&artifacts)
            .arg(&fixture)
            .output()
            .expect("Reml のプログラムをビルドする");
        assert!(output.status.success(), "{output:?}");
        let output = Command::new("leaks")
            .args(["--atExit", "--"])
            .arg(artifacts.join("program"))
            // 解放した領域を塗りつぶし、早すぎる解放を出力の違いとして見つける。
            .env("MallocScribble", "1")
            .output()
            .expect("leaks を実行する");
        let report = String::from_utf8_lossy(&output.stdout);
        assert!(report.contains(&EXPECTED.repeat(ROUNDS)), "{report}");
        // ランタイムの登録表から届く値は漏れに数えられないので、残った確保の数で調べる。
        let live = report
            .lines()
            .find_map(|line| line.split_once(" nodes malloced")?.0.rsplit(' ').next())
            .and_then(|count| count.parse::<usize>().ok())
            .expect("残った確保の数");
        assert!(live < LIVE_ALLOCATIONS, "{optimization}: {live}");
    }
}
