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

## 実行領域を保持する条件 {#run-retention}

実行中の作業、未確認の結果、唯一の再現用入力、比較に使う実行ファイルが含まれる間は保存する。コミット、変更点、ツールと依存の版、入力のハッシュ、コマンド、判定結果を記録する。公開するログでは端末固有の絶対パスを相対化する。追跡されていないファイルは Git から復元できない。

ビルド後は `cargo xtask clean-artifacts --dry-run` で対象を確認し、必要なものを保存してから `cargo xtask clean-artifacts` で整理する。ログは `reports/build-artifacts/` に保存される。大きな作業の前後には実際のファイルシステムの空きも確認する。

## 保管先からの再開 {#restore-archived-run}

再現に必要な入力と結果を別の保存先へ複製し、ファイル一覧、ハッシュ、実行権限を比較する。新しい作業領域へ復元し、参照先を設定し直して代表例を再実行する。結果を照合して保管場所を記録した後に、不要になった複製だけを整理する。第三者が試験を実行するために必要な入力は本体か公開された取得手順で提供する。
