# 作業領域と成果物の管理

リポジトリのルートから作業する。標準のビルドには追加のディスクや個人用の設定は不要。Cargo はワークスペースまたは独立クレートの `target` を使う。ネイティブの Make ビルドは `runtime/native/build`、検証ログは `reports`、サイトの出力は `docs/site/generator/dist` に置かれる。

## 作業領域の選択

通常の手順は[開発コマンド](../README.md)を参照する。計測や複数構成の比較で出力を分ける場合は、次の例を専用のシェルで実行する。`REML_WORK_ROOT` には、ほかの作業コピーと共有しない書き込み可能な絶対パスを指定できる。

```sh
export REML_WORK_ROOT="${REML_WORK_ROOT:-$PWD/build/work}"
mkdir -p "$REML_WORK_ROOT"/runs "$REML_WORK_ROOT"/targets "$REML_WORK_ROOT"/tmp
df -h "$REML_WORK_ROOT"
export TMPDIR="$REML_WORK_ROOT/tmp"
export CARGO_TARGET_DIR="$REML_WORK_ROOT/targets/workspace"
cargo metadata --locked --no-deps --format-version 1
```

ビルド、試験中の一時ファイル、比較対象の複製を合わせた容量を見積もる。独立クレートは `--manifest-path` を追加して確認する。`target_directory` と、表示される場合は `build_directory` を確認し、シンボリックリンクや `CARGO_BUILD_BUILD_DIR` も考慮する。必要な実行ファイルの場所が変わる場合は[実行環境の指定](../guide/reorganization/reproduce.md)に従う。

CMake は構成ごとに `-B` で新しいディレクトリを指定する。絶対パスを含むキャッシュは移設時に再生成する。Make の `OBJ_DIR`、サイトの `.astro` と `dist`、検証レポートは Cargo と別に出力先を確認する。外部の領域へリンクする場合、使用前にリンク先とマウントを確かめる。ディレクトリをリンクで置き換える前に既存の成果物を保全する。

## Rust のビルド容量を抑える

デバッガを使わない開発では、作業シェルで `export CARGO_PROFILE_DEV_DEBUG=0` を設定すると、開発ビルドと既定のテストでデバッグ情報の生成を省ける。デバッグ用の検査は有効なまま。行番号が必要なら `line-tables-only`、変数や型を調べるときは `2` を使う。設定を切り替えると再コンパイルが発生し、以前の出力が残ることがある。

一度だけ使う比較用コピーでは `export CARGO_INCREMENTAL=0` も指定する。繰り返し編集する作業コピーでは増分キャッシュを再利用する。比較後は記録と再現用入力を確保してから、実行ごとに作った専用の出力を整理する。

`cargo xtask clean-artifacts --dry-run` はリンク先の `target` や、`CARGO_TARGET_DIR`、`CARGO_BUILD_TARGET_DIR`、`CARGO_BUILD_BUILD_DIR` で指定した出力を計測だけに留める。Unix ではハードリンクを重複計上しない。表示値はファイルの論理サイズの合計で、実際に空く容量とは異なる。別の実行で作った専用ディレクトリや仮想ディスクの使用量は個別に確認する。

## 出力先ごとの増減を調べる {#artifact-status}

リポジトリのルートで実行する。計測結果には端末のパスやエラーの詳細が含まれる。計測範囲と Git の追跡対象から外れた場所に保存する。

```sh
snapshots=$(mktemp -d) || exit 1
cargo xtask artifacts status > "$snapshots/before.json"
# 同じ設定でビルドや試験を実行してから比較する
cargo xtask artifacts status --previous "$snapshots/before.json" > "$snapshots/after.json"
```

既定では Git が追跡する各 `Cargo.toml` に対し、オフラインの `cargo metadata` で最終出力と中間出力を調べる。`--manifest-path <Cargo.toml>` で対象を絞れる。`--root <cargo|run|archive|other> <id> <dir>` は通常出力、実行専用、保管、その他のディレクトリを直接指定する。どちらも繰り返し指定できる。通常の全出力も含める場合は次のようにする。

```sh
cargo xtask artifacts status --all-cargo \
  --root run trial "$run_dir" --root archive evidence "$archive_dir"
```

`run_dir` と `archive_dir` には確認済みの実在するディレクトリを指定する。計測処理は成果物を変更しない。起動時に Cargo が xtask 自体をビルドする場合がある。

- `outputs` は実体ごとの結果で、同じ出力先の指定を `sources` にまとめる。登録した子の分は親から除く。指定したルートのリンクは解決し、内部のリンクはたどらない。
- `logical_bytes` は通常ファイルの論理サイズ、`measured_bytes` は計測できた分の合計。`delta_bytes` は同じ実体パスとデバイスでの前回差で、比較できない場合は `null`。対象範囲を変えると集計の内訳も変わる。
- Unix ではハードリンクを実体パス順で最初の出力先に一度だけ数える。`allocated_bytes` はファイルの割当量で、削除時の回収量を示さない。`available_bytes` は出力先があるディスクの空きなので合算しない。Unix 以外では両方とも `null` で、ハードリンクは個別に数える。
- 未作成の Cargo 出力は `missing`、空のディレクトリは 0 バイト。明示したパスが存在しない場合や走査に失敗した場合は `errors` に記録し、部分結果を出力して異常終了する。成功した記録を次の比較に使う。

## 使い捨ての検証を登録する {#registered-run}

Git の作業コピーで接続と空きを確認し、既存の作業用ディレクトリを指定する。[本体の再現手順](../guide/reorganization/reproduce.md)ではこの方法で検証を開始する。

```sh
work=$(cargo xtask artifacts run --runs "$REML_WORK_ROOT/runs" \
  --input Cargo.lock --input compiler/syntax/Cargo.toml \
  -- cargo test --locked -p reml_syntax --lib) || exit 1
cat "$work/transcript.log"
cargo xtask clean-artifacts --expired --dry-run --ledger "$work/ledger.json"
```

実行ごとに新しい領域を作る。成功時の標準出力はそのパスだけで、開始時には標準エラーにも場所を表示する。コマンドはリポジトリのルートで実行する。子プロセスには実行領域を `REML_RUN_DIR`、その中の `target/` を Cargo の最終出力と中間出力、`tmp/` を `TMPDIR` として渡す。実行を終える前にすべての子処理の終了を待つ。出力先を上書きするコマンドや常駐処理には使わない。

| 記録 | 内容 |
| --- | --- |
| `ledger.json` | 起動前に実行 ID、開始時刻、作業コピー、HEAD、指定入力の SHA-256、コマンド、用途、専用出力の実体、記録先を保存する |
| `transcript.log` | 標準出力と標準エラーをまとめて残す。実行中も確認できる |
| `result.json` | 終了時刻、終了コード、台帳・ログ・指定した保存物の SHA-256 を記録する |

`--input` には必要な入力ファイルを1件以上指定する。入力自体は複製しない。未コミットの差分や唯一の入力は別途保全する。`--require bin/reml` のように、実行領域からの相対パスで保存を確認するファイルを追加できる。空のファイル、リンク、`target/` と `tmp/` の中は指定できない。コマンドの引数やログに秘密情報を含めず、実行記録は端末内に保存する。

正常終了と証跡の保存が揃った場合だけ、終了時刻を完了・最終利用の時刻として登録する。試行時にも台帳と証跡を照合する。未完了、失敗、中断、記録の欠落や不一致は保留する。専用出力を引き続き使う場合は最初から `--keep` を指定する。完了後の再利用は自動検出しない。対象は登録済みの `target/` だけで、親、ログ、入力、`bin/`、`lib/`、同居する他の実行は含めない。

## 保存期限による判定を試す {#retention-preview}

検証用ディレクトリに台帳を置き、登録した出力だけを読み取る。判定結果は標準出力に返す。`--expired` は一括整理や `cargo clean` を呼ばない。以下の手動台帳は試行専用。試行で台帳を省略すると対象は0件になる。

```sh
trial=$(mktemp -d) || exit 1
mkdir "$trial/output"
printf 'example' > "$trial/output/result"
cat > "$trial/ledger.json" <<'JSON'
{
  "schema": "reml.artifacts.ledger/1",
  "entries": [{
    "id": "trial-1",
    "path": "output",
    "purpose": "temporary",
    "state": "idle",
    "last_used": "2026-01-01T11:00:00Z",
    "events": { "temporary": "2026-01-01T10:00:00Z" },
    "evidence": ["completed", "results_saved", "dedicated_output"]
  }]
}
JSON
cargo xtask clean-artifacts --expired --dry-run \
  --ledger "$trial/ledger.json" --as-of 2026-01-02T11:00:00Z
```

上の例は最終利用から24時間ちょうどで、Unix では `candidate` になる。`cargo xtask artifacts status --ledger <file>` でも同じ判定を確認できる。`--as-of` の既定は現在時刻。台帳、出力、規則、判定時刻を固定すると同じ結果になる。判定記録は端末内に保管する。

### 台帳に記録すること

- `id` は実行 ID、`path` は台帳のあるディレクトリからの相対パス。専用のビルド出力や個々のキャッシュを登録する。作業コピー全体、実行の親ディレクトリ、ソースや入力を含む領域は登録しない。
- `purpose` は専用出力の `temporary`、再利用する領域の `reusable`、長期保管の `archive`、明示的な保護の `protected`。後者2つと `"keep": true` は常に保持する。`state` は利用終了を確認した場合にのみ `idle` とする。`active` は保護し、それ以外や不明な場合は保留する。
- `events` には確認した完了・参照終了・設定廃止の時刻を規則ごとに、`last_used` には最終利用時刻を RFC 3339 で記録する。各規則で遅い方から保存時間を数え、最後の期限に到達し、全条件を満たしたときに候補とする。更新日時は期限の根拠にしない。
- 手動台帳の `evidence` には確認済みの事実だけを記録する。参照関係、再生成可能性は自動検出しない。未確認の値は省略する。`artifacts run` の実行台帳は手で編集しない。

| 規則 | 既定の保存時間 | 必要な確認 |
| --- | ---: | --- |
| `temporary` | 24時間 | 正常完了 `completed`、証跡保存済み `results_saved`、専用出力 `dedicated_output`。用途も `temporary` に限る |
| `object` | 24時間 | 完成物あり `final_exists`、参照なし `unreferenced`、デバッグ情報からも参照なし `debug_unreferenced` |
| `incremental` | 3日 | 同じ構成の新しいセッション `newer_session` または構成廃止 `retired` |
| `test_binary` | 7日 | `unreferenced`、同じ入力で再生成可能 `reproducible` |
| `obsolete` | 7日 | `retired`、生成記録と全現行構成の照合済み `configuration_verified`、`unreferenced` |
| `dependency` | 14日 | 他のクレートを含めて `unreferenced`、依存固定 `dependencies_locked`、ソースあり `sources_available` |
| `log` | 30日 | 圧縮・保管の候補に限る。他の規則を併記しても直接削除の候補にはしない |

保存時間は[既定の設定](cleanup.toml)を複製して `--policy <file>` で指定できる。版と規則名を維持し、全7種類を正の整数時間で指定する。

### 判定結果の読み方

`items` の各項目に判定（`outcome`）、理由（`reason`）、算出できた期限、計測できた場合の識別情報とサイズが入る。`candidate` は回収候補、`archive` は保管候補、`protected` は保護、`retain` は期限前、`undetermined` は判定保留を示す。

重複・親子登録、リンク先、領域外と共有するハードリンク、特殊ファイル、証跡不足は回収対象にしない。保護先の実体を確認できない場合は他の候補も保留する。Unix 以外ではファイルの共有を判定できないため回収候補を出さない。

`protected_bytes` は重複や共有のない計測可能な保護項目の論理サイズ。`estimated_reclaim_bytes` は回収候補のファイル割当量の合計で、共有ブロックなどにより実際の空きの増加量と異なる。試行結果を削除命令として使用しない。

## Cargo の構成を世代ごとに比較する {#cache-generation}

同じ親の下に、構成ごとに独立した出力を作る。既存の共有 `target/` を後から登録することはできない。以下は再生成できる試験クレートを使う例。実行ごとに新しい ID が発行される。

```sh
work=$(CARGO_INCREMENTAL=1 cargo xtask artifacts run --cache \
  --runs "$runs" --input "$crate/Cargo.lock" --input "$crate/Cargo.toml" \
  -- cargo build --locked --message-format=json --manifest-path "$crate/Cargo.toml") || exit 1
cat "$work/cargo.jsonl"
```

`runs` は接続を確認した既存の親、`crate` はクレートのルート。増分ビルドは明示的に 0 または 1 に固定する。このモードでは Cargo の標準出力を `cargo.jsonl` に分け、終了時に照合する。対象指定は `--target`、機能は `--features` などの引数で渡す。コンパイラを環境変数で差し替える構成や未知の生成記録は扱わない。

全現行構成と廃止判断を確認してから、出力の外に次の形式の JSON を用意する。日時は実際に廃止を確認した時刻を使う。

```json
{
  "version": 1,
  "complete": true,
  "active": ["reml-check.CURRENT"],
  "retired": {"reml-check.OLD": "2026-01-10T09:00:00Z"},
  "protected": [],
  "binaries": []
}
```

- `active` は同じ親の下に登録した全現行世代の ID、`retired` は廃止確認済みの ID と時刻。全構成を把握できない場合は `complete` を `false` にする。
- `protected` に保持する ID を列挙する。`binaries` に現行世代以外で保持する実行ファイルやデバッグ情報の実体の絶対パスを指定する。記録された現行生成物と指定ファイルから旧出力への絶対パスを検出した場合は保持する。相対参照や圧縮された情報までは検出できない。参照終了を確認できない世代は必ず保持する。
- ツールの版、対象、プロファイル、機能と生成単位を照合する。異なる構成で廃止済みの世代は7日後から対象になる。同じ構成が現役の場合は、新しい世代の存在を確認できた場合だけ、旧世代の増分ディレクトリに3日の規則を適用する。どちらも廃止確認と終了時刻の遅い方から数える。再利用した出力は新たな実行として登録し直す。

## 期限後の実行前照合と記録 {#expired-execution}

現時点では隔離試験に限る。日常の出力には適用しない。まず対象の実行台帳と理由を確認する。通常の使い捨て実行では `--catalog` を省く。

```sh
cargo xtask clean-artifacts --expired --dry-run \
  --ledger "$work/ledger.json" --catalog "$catalog"
```

実行には Unix、`lsof`、完了時の出力記録を持つ実行台帳が必要。外部ディスクは事前にマウント先と永続識別子を照合し、許可した親の実体の絶対パスを `runs`、確認したデバイス番号（`st_dev`）を `device` に設定する。番号だけでディスクを特定しない。実行で `--as-of` は指定できない。

```sh
cargo xtask clean-artifacts --expired --ledger "$work/ledger.json" \
  --catalog "$catalog" --allow-root "$runs" --device "$device"
```

一度に直下の1実行を扱う。試行結果は入力にせず、保存規則、元の台帳、終了記録、入力、出力ツリーの識別情報と更新時刻を読み直す。親と Cargo の排他を確保し、使用中、状態取得失敗、リンク、別デバイス、記録の変更があれば見送る。確認後に同じ実行領域の `pending-*` へ移して再照合する。処理中は新たなビルドを開始しない。

標準出力と実行領域の `cleanup-*.jsonl` に経過を記録する。入れ子の `report` は実行直前の試行。削除成功は `removed` だけで、見送りは `skipped`、処理停止は `stopped`。空きの差には並行処理も影響する。中断して退避先が残った場合は元の台帳、記録の `holding` と実体を照合し、必要なものを保全してから判断する。退避中の実行を自動で再開しない。

## 空き容量に応じた追加整理を試す {#space-pressure}

隔離試験用の `--pressure` は、一つの親の下で明示した実行台帳だけを扱う。親や他のディスクを探索しない。上記の事前照合を済ませ、[保存規則](cleanup.toml)を個人用に複製して以下の例を追記する。単位は GiB。3値は正の整数で、小さい順に指定する。

```toml
[space]
critical_gib = 100
recover_gib = 200
normal_gib = 300
```

```sh
cargo xtask clean-artifacts --expired --pressure --dry-run \
  --allow-root "$runs" --device "$device" --policy "$policy" \
  --ledger "$first/ledger.json" --ledger "$second/ledger.json" \
  --catalog "$catalog" --reserved-bytes 10737418240 --required-bytes 21474836480
```

この例では、並行作業が今後使う10 GiBを実測の空きから引き、次の作業に20 GiB残るかを別に判定する。両方とも省略時は0バイト。予約量は実行中固定なので、予約が変わるときは開始前に再計測する。再利用世代がなければ `--catalog` は省く。台帳なしでは容量だけを判定する。

| 予約を引いた空き（例） | 開始時の動作 |
| --- | --- |
| 300 GiB 以上 | `normal`。追加整理なし。 |
| 200 GiB 以上 300 GiB 未満 | `inspect`。候補を報告して終了。 |
| 100 GiB 以上 200 GiB 未満 | `recover`。期限が来た専用出力、廃止構成、旧世代の増分キャッシュの順に処理。 |
| 100 GiB 未満 | `critical`。警告し、同じ保護条件と順序で処理。 |

試行は JSON の `reports` に判定理由、`order` に処理可能な順序、`reading` に空きと不足量を返す。試行で削除は行わない。実行する場合は隔離した対象を確認し、`--dry-run` を外す。時刻の指定は試行だけで使える。

実行中は親をロックし、親直下の `pressure-*.jsonl` に各処理を記録する。削除直前にも空きを確認し、各処理後に実測の差と見込みとの差を記録する。開始後は300 GiBまで回復するか、最初の候補が尽きた時点で終了する。再照合に失敗したら中止する。共有ブロックや並行処理の影響で空きが増えなくても、期限を短縮したり対象を追加したりしない。

`target_shortfall_bytes` は通常水準までの不足量、`required_shortfall_bytes` は次の作業に足りない量。実行後に後者が残れば対象と不足量を示して失敗終了する。試行では終了コードだけで作業開始を判断せず、後者を確認する。

## 実行領域を保持する条件 {#run-retention}

実行中の作業、未確認の結果、唯一の再現用入力、比較に使う実行ファイルが含まれる間は保存する。コミット、変更点、ツールと依存の版、入力のハッシュ、コマンド、判定結果を記録する。公開するログでは端末固有の絶対パスを相対化する。追跡されていないファイルは Git から復元できない。

ビルド後は `cargo xtask clean-artifacts --dry-run` で対象を確認し、必要なものを保存してから `cargo xtask clean-artifacts` で整理する。ログは `reports/build-artifacts/` に保存される。大きな作業の前後には実際のファイルシステムの空きも確認する。

## 保管先からの再開 {#restore-archived-run}

再現に必要な入力と結果を別の保存先へ複製し、ファイル一覧、ハッシュ、実行権限を比較する。新しい作業領域へ復元し、参照先を設定し直して代表例を再実行する。結果を照合して保管場所を記録した後に、不要になった複製だけを整理する。第三者が試験を実行するために必要な入力は本体か公開された取得手順で提供する。
