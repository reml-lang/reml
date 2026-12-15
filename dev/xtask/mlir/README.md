# 直接 LLVM AOT と MLIR の比較試験・計測手順

[開発コマンド](../README.md)

[Rust 比較器](../src/mlir_compare.rs)と[計測処理](../src/mlir_compare/measure.rs)を使う。期待値はソースと[分岐・反復・早期脱出](../../../spec/values/expressions.md#分岐反復早期脱出)、[失敗と後始末](../../../spec/control/failure-and-cleanup.md)、[AOT の実行契約](../../../compiler/execution/reference/execution-modes.md#4-aot基準レーン)に照らして[既存例](examples.json)と[補助例](checks.json)に登録する。

## 実行方法

リポジトリのルートで、[macOS のツールとランタイム](../../../docs/guides/tooling/macos-development-setup.md)を準備する。通常の各クレートの `target/debug` 以外を使う場合、ビルド済みの実行ファイルを `REML_CLI`、`REML_FRONTEND`、`REML_BACKEND` に絶対パスで指定する。必要なら `REML_RUNTIME_PATH` と `REML_RUST_RUNTIME_PATH` で C と Rust のランタイムを指定する。MLIR ツールは `REML_MLIR_OPT`、`REML_MLIR_TRANSLATE` で変更できる。比較器自身が実験フラグと追加パスを渡す。

```sh
export REML_WORK_ROOT="${REML_WORK_ROOT:-$PWD/build/work}"
mkdir -p "$REML_WORK_ROOT/runs" "$REML_WORK_ROOT/targets"
df -h "$REML_WORK_ROOT"
eval "$(dev/toolchains/setup-macos-toolchain.sh --env)"
run=$(mktemp -d "$REML_WORK_ROOT/runs/mlir-compare.XXXXXXXX")
export CARGO_TARGET_DIR="$REML_WORK_ROOT/targets/${run##*/}"
export CARGO_BUILD_BUILD_DIR="$CARGO_TARGET_DIR"
cargo metadata --offline --no-deps --format-version 1 --manifest-path dev/xtask/Cargo.toml \
  | jq '{target_directory, build_directory}'
cargo test --offline --locked --manifest-path dev/xtask/Cargo.toml mlir_compare
cargo xtask mlir-compare smoke "$run/smoke"
cargo xtask mlir-compare replay "$run/smoke"
cargo xtask mlir-compare all "$run/all"
cargo xtask mlir-compare bench "$run/bench"
cargo xtask mlir-compare cancellation "$run/cancellation"
cargo xtask mlir-compare poll "$run/poll"
cargo xtask mlir-compare ssa "$run/ssa"
cargo xtask mlir-compare reuse-checks "$run/reuse-checks"
cargo xtask mlir-compare reuse "$run/reuse"
cargo xtask mlir-compare public-smoke "$run/public-smoke"
cargo xtask mlir-compare public "$run/public"
cargo xtask mlir-compare routes "$run/routes"
cargo xtask mlir-compare abi "$run/abi"
cargo xtask mlir-compare general "$run/general"
cargo xtask mlir-compare extended "$run/extended"
cargo xtask mlir-compare reject "$run/reject"
cargo xtask mlir-compare public-bench "$run/public-bench"
```

出力先は新規ディレクトリを指定する。`examples` は既存例、`checks` は補助例、`bounds` は添字、`unit` は単位型の戻り値に絞る。`branch_call` のような個別名も使える。失敗した場合は `failures.txt`、入力ごとの `input.reml`、経路ごとの `command.txt`、`outcome.json`、`stdout`、`stderr`、`exit`、`artifacts/` を確認する。`replay` は保存した `expected.json` と各経路の結果を再照合する。ビルド済みの `xtask` を直接起動すればリポジトリ外でも `xtask mlir-compare replay <保存先>` として実行できる。再リンクや `program` の再実行は行わない。現行の公開 CLI での再計測には新しい出力先で `public-bench` を使う。従来の `bench` はバックエンドを直接差し替えた過去の比較用に残す。

### 対応範囲を広げた後の確認

[一般例](general.json)を `general`、数値と文字列の追加例を `values`、[複数モジュール・C・クロージャ・タスク・ハンドラ](../src/mlir_compare/abi.rs)を `extended` で確認する。`values` と `public-smoke` は `public` の内数。`abi` は従来の境界6本。`reject` ではフロントエンドの拒否を三条件、[MLIR の未対応入力](../src/mlir_compare/reject.rs)を両 MLIR 条件で確認する。CLI の終了値、outcome、診断の段階と理由、後続段階と成果物の有無を照合する。各組の結果は `replay` に渡せる。キャッシュを試す `routes` はその場で判定する。

大きな比較を分ける場合は `public` のみ `REML_COMPARE_SHARD=1/3`、`2/3`、`3/3` のように指定し、出力は別ディレクトリにする。各組で `expected.json` に選択した入力を残す。容量に制限がある環境では `REML_COMPARE_COMPACT=1` で公開 CLI 比較に成功した例の実行ファイルだけを省ける。計測には適用しない。エミュレータでコンパイルが長い場合は `REML_COMPARE_STAGE_TIMEOUT_MS` で段階ごとの上限を設定できる。Linux では `REML_COMPARE_LLD=1` で三条件とも `--linker lld` を選べる。通常の実行に戻す際はこれらの変数を解除する。

実験経路が対象外の入力や環境を診断する試験は `cargo test --offline --locked --manifest-path compiler/backend/llvm/Cargo.toml --test backend_cli mlir_`。LLVM 側の IR 生成試験は同じマニフェストで `--lib integration::tests` を指定する。

### 配布配置と GNU/Linux x86-64

macOS arm64 と Ubuntu 24.04 x86-64 では、それぞれの環境で以下の比較を行う。Ubuntu では LLVM 19 を含むツールを用意する。次の例では `bin/reml`、`bin/reml_frontend`、`bin/reml_backend`、`lib/libreml_runtime_native.a`、`lib/libreml_runtime_rust.a` を同じ配布ディレクトリに置く。Rust と C のランタイムは同一のソース版からビルドする。

```sh
sudo apt-get install clang-19 llvm-19-dev mlir-19-tools lld-19 libpcre2-dev
export PATH="/usr/lib/llvm-19/bin:$PATH"
export LLVM_CONFIG=llvm-config-19 CXX=clang++-19
mlir-opt --version
mlir-translate --version
export REML_CLI=/absolute/path/to/bundle/bin/reml
unset REML_FRONTEND REML_BACKEND REML_RUNTIME_PATH REML_RUST_RUNTIME_PATH
run=$(mktemp -d)
cargo xtask mlir-compare routes "$run/routes"
cargo xtask mlir-compare public-smoke "$run/smoke"
cargo xtask mlir-compare replay "$run/smoke"
cargo xtask mlir-compare abi "$run/abi"
cargo xtask mlir-compare replay "$run/abi"
```

通常の PR では上記の比較に一般例、数値と文字列、拡張した境界、拒否例を加える。手動起動では全登録入力と直接 LLVM のタスク試験も行う。計測値は合否に使わない。既存の直接 LLVM 用の試験には MLIR の準備を追加しない。

### 公開 CLI と要因別の試験

- `public-smoke` と `public` は公開 CLI で代表5本と全登録入力をそれぞれ直接、MLIR 変換のみ、MLIR パス追加で実行する。MLIR はどちらも取消し確認あり。経路の監査、保存された MLIR とパス列も検査する。配布物を試す場合、`REML_CLI` だけを配布物の `bin/reml` に設定し、`REML_BACKEND`、`REML_FRONTEND`、`REML_RUNTIME_PATH`、`REML_RUST_RUNTIME_PATH` を解除する。
- `abi` は[専用の6入力](abi/)で公開関数、複数モジュール、C 呼び出し、効果ハンドラ、タスクの成功と取消しを三条件で照合する。Rust で開始確認用のオブジェクトを作成し、タスクの試験には3ワーカーを指定する。LLVM IR の公開名、呼び出し、DWARF の検証と行番号表の照合も行う。
- `routes` は経路省略と明示、キャッシュの切替、ツール欠落・版不一致・同じ版の別ツール、組み合わせの拒否、ビルドした成果物の起動を検査する。個々のコマンドと結果を保存する。再実行は新しい出力先を指定する。
- 過去との比較用の `bench`、`smoke`、`all` などはバックエンドの実験フラグを直接渡す。MLIR は取消し確認なし。`cancellation` は実タスクからの直接 LLVM 限定試験。`poll` は直接 LLVM、MLIR 変換のみ、同じ変換に取消し確認を追加した3条件。
- [スカラー昇格の実験](../src/mlir_compare/ssa.rs) `ssa` は直接 LLVM の配置変更と `mem2reg` の有無4条件、取消し確認ありの MLIR の `mem2reg` 有無2条件。バックエンドで検証した `original.ll` から配置調整後の `prepared.ll` を作り、`opt -S` の出力を `artifacts/module.ll` として `llc` に渡す。配置だけの条件は `verify`、昇格は `mem2reg,verify`。通常の検証用 `opt` は出力をオブジェクト生成に使わない。
- `reuse` は借用スライスに対して変換のみ、パス追加、パス追加と読み書きの検査共有を比較。`reuse-checks` は直接 LLVM も加えた4条件の境界試験。`poll`、`ssa`、`reuse` の時間比較は実行12回で、コンパイルの反復計測を省く。

<a id="first-five"></a>

## 最初の5本

代表例を直接 LLVM と MLIR 変換のみで実行する。正常例は終了コード42、標準エラーと診断は空。一般例では `success_exit` によって正常終了値を指定する。表の要点に加え、期待する標準出力は全行を順番通りに保存する。

| 入力 | 観測する値と順序 |
| --- | --- |
| [分岐と呼び出し](../../../tests/examples/execution/mlir_branch_call.reml) | `then`、`else` の2行。ツール・リンク・実行が一通り動くことを最初に確かめる。 |
| [入れ子の panic](../../../tests/examples/execution/mlir_loop_panic_defer.reml) | 標準出力10行。2周目は呼び出し先、内側の後登録、先登録、外側、main の順。主診断 `execution.program.panic` は「ループ本体の失敗」、`cleanup_failures` は「後始末の失敗」1件。終了コード1。 |
| [ADT と List](../../../tests/examples/execution/mlir_loop_match_list_adt.reml) | 空、先頭と残り、一要素の順に分岐。残りの `[2]` を後始末内でも照合し、計42。全12行の順序を検査する。 |
| [借用スライス](../../../tests/examples/execution/mlir_borrowed_slice_transform.reml) | 借用元の更新を読み戻し、重み付き合計 `1929664`。 |
| [実行時除数](../../../tests/examples/execution/mlir_dynamic_division_remainder.reml) | 商の合計 `273600255`、剰余の合計 `41399981` の2行。 |

### 比較の手順

1. 同じソース、フロントエンド、ターゲット、ランタイム、リンカでキャッシュを切る。各経路で生成した型付き MIR のバイト列を照合し、差があれば最初にフロントエンドと入力条件を調べる。MLIR を通った証拠として変換前 MLIR と実行したツール・パス列を保存する。
2. 標準出力、標準エラー、outcome の診断、終了状態を期待値と比較し、その後に経路同士で比較する。panic の標準エラーから除くのはランタイムが出す時刻と PID の行だけ。生データは残す。シグナル終了、タイムアウト、コンパイル失敗をプログラムの終了値1と区別する。
3. 同じ誤出力を両経路に与えても期待値検査が失敗すること、後始末の順序違いと主診断の差も検出することを、比較器自体の Rust テストで示す。失敗時には入力、経路、最初に異なる段階、期待値、実測値、再実行方法を報告する。
4. 実行と比較を分離し、保存結果から再判定できるようにする。外部ツールなしで動く比較器・IR 生成の試験と、指定ツールを揃えて実行する macOS arm64 と GNU/Linux x86-64 の試験を分ける。後者で必要なツールが欠けたら成功扱いにしない。

## 全例と補助試験

計画作成時の [`tests/examples/execution/`](../../../tests/examples/execution/) にある `mlir_*.reml` 25本を対象とし、未登録の追加例も検出する。補助試験は既存の回帰入力を優先して再利用する。過去の実行領域だけにあるものは最小の Reml 入力と期待値をリポジトリに収める。

| 領域 | 加える例と判定 |
| --- | --- |
| 反復と退出 | `while`、`while let`、値付き `loop`、整数範囲・配列・List・Iter・Buffer・借用スライスの `for`。入れ子、空、1件、`continue`、`break`、早期 `return`、`try` の `None` と `Err`。閉区間 `..=` は同じ端点、逆順、整数最大値を終端にした場合も確認する。 |
| 所有権とパターン | 空の List を含む Iter、`defer` 内の入れ子の List 照合、同一バリアントのガードなしの空・非空、総称 ADT、レコード・タプル・配列。走査途中の panic 後に外側の後始末から Buffer を更新できることも検査する。 |
| 整数 | 符号・幅ごとに加減乗除と剰余、定数・実行時除数、上下限、ゼロ除数を確認。符号付き最小値の `/ -1` はオーバーフロー、`% -1` は0。診断、失敗後に評価されなかった式、後始末の順序も確認する。 |
| M2 の添字 | 固定長配列・借用スライスで空、先頭、末尾、長さと同値、負の動的添字を試す。範囲外は `array index is out of range`、終了1。添字の副作用は一度だけ。添字式が先に panic したときはその原因を保つ。失敗前の書き込みを `defer` から読み戻す。 |
| 未対応と環境 | 未対応の型・公開 ABI・外部宣言・非同期関数・ターゲット、MLIR ツール不足・版不一致を分ける。診断段階と理由、後続段階の未実行を確認する。MLIR 未導入でも直接 LLVM が動くことを確かめる。 |

<a id="measurement"></a>

## 性能計測

`public-bench` は公開 CLI の三条件を用い、直接 LLVM と MLIR の両経路でループの取消し確認を有効にする。上の借用スライス、実行時除数に[固定長配列の集計](../../../tests/examples/execution/mlir_fixed_array_reduction.reml)（合計 `158400000`、終了42）を加える。三題材とも32要素を30万回走査する。固定長配列は過去に経路差が小さかった対照として残す。

| 条件 | 差を読み取る対象 |
| --- | --- |
| A　直接 LLVM AOT | 直接 LLVM の変更前後。B との比較ではランタイム呼び出しの違いも明記する。 |
| B　MLIR 変換のみ | 標準の変換パイプライン。C と変換前の MLIR が同一であることを検査する。 |
| C　MLIR パス追加 | B の前に `canonicalize,sroa,mem2reg,canonicalize,cse,sccp,loop-invariant-code-motion,canonicalize,cse` を実行する。C と B の差がこのパス列の寄与。 |

- 最初は macOS arm64、LLVM／MLIR 19.1.7、`--profile debug --optimization 2` を使う。ツールや環境が変われば三条件すべてを同じ環境で取り直す。M2 以後も変更前後を同一環境で比べる。
- 正しさを確認した後、ウォームアップを除き各条件でコンパイル6回、実行12回。三条件の順序全6通りを均等に使う。コンパイルはキャッシュ無効の `frontend`、`backend`、`llvm_object`、`link` の各時間と試行ごとの合計、実行は保存した実行ファイルの起動から出力取得まで。中央値、最小・最大、生の試行値、オブジェクトのコードサイズを残す。
- `opt` で検証した IR と `llc` に渡った IR を区別する。後者とオブジェクトの逆アセンブリで正常反復を追い、範囲比較、panic 世代取得、キャンセル確認、スタックと要素の読み書き、除算命令を数える。内側と呼び出し元を別に記録する。
- 要因を調べる追加実験は A〜C を残して一項目ずつ変える。同じ条件の試行を対にし、順序を入れ替えた再計測でも傾向が続くかを確かめる。短縮幅を足し合わせない。結果が揺れるときは判断を保留し、CI では正しさの失敗と時間の変動を分ける。

## 保存する記録

Git の版と作業差分、各入力・ツール・ランタイムの識別情報、引数、パス列、outcome、型付き MIR、MLIR、LLVM IR、オブジェクト、逆アセンブリ、実測 CSV を実行単位で紐付ける。[成果物の保管手順](../../storage/README.md)に従い、保存先、照合結果、再開方法を実行記録に残す。
