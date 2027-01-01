# 標準ライブラリの保守

標準ライブラリの宣言は[契約データ](README.ja.md#宣言と生成物)だけに書く。公開 API の[索引](../../docs/reference/stdlib-api/README.md)、型検査とランタイムの対応表、C のシンボルの一覧は契約から生成する。

## 変更するとき

1. [選定基準](stdlib-selection-and-layering.md)で標準ライブラリに置くか、公式パッケージに分けるかを決める。
2. [層の規則](layers.md)に合う層を[層の割り当て](../layers.toml)に書く。後の層の型や効果を使わせない。例外は今ある参照を直すための一覧で、新しい API のために増やさない。
3. 契約、実装、参照資料、適合例を1つの変更で揃える。使わない名前は別名を残さずに消し、移動した名前は[移動の表](../../compiler/contracts/src/stdlib_api.rs)で新しい名前を案内する。
4. 中身を公開しない型を足すときは、[値の寿命](../../compiler/contracts/data/stdlib_runtime_type_lifecycle_authoring.json)に載せる。載っていない型は、AOT で取り出したときに参照数が増えず、使う前に解放される。契約の試験が載せ忘れを見つける。
5. 次の検査を通す。

| 検査 | 確かめること |
| --- | --- |
| `cargo xtask stdlib-contract generate` の後に `cargo xtask stdlib-contract check` | 契約、生成物、索引の一致 |
| `cargo xtask structure-check` | 層、効果、外部のライブラリとクレート |
| `cargo xtask structure-check executables`（macOS） | AOT の実行ファイルが読み込む共有ライブラリ |
| 変更したモジュールの試験と適合例 | MIR と AOT での結果、所有権、失敗 |

索引に載っていることは、すべての環境で動くことを示さない。環境ごとの対応は、契約の実行経路と各モジュールの参照資料で確かめる。

## 標準ライブラリに置かないもの

次の機能は2026年12月に公開 API から外した。必要になったら、元の形に戻さず、使う例から設計し直す。

| 機能 | 理由と代わり |
| --- | --- |
| 監査の記録、権限と実行環境の問い合わせ | 起動時の権限の強制は `reml` とランタイムが行う。プログラムからは操作の失敗（`PermissionDenied` など）として見える |
| 設定の読み込みと互換 | `std.encode.json` などで自分の型に読む |
| アクター、資源の制限 | `std.concurrency` のタスクと channel を使う。実行全体の上限は `reml` の引数で決める |
| `std.db.migration`、スキーマ、マニフェスト | `official.db` か、使うプログラムの中に書く |
| 構文木の部品、LSP、スナップショット、テーブルとファズの試験 | 開発ツールに属する。スナップショットと性質の試験は `official.testing` にある |

これらと、以前の台帳（`libraries/std/api`、`dev/stdlib_api`）を最後に含むコミットは `70370386` である。

## 固定した実行条件の根拠

[ネットワークとデータ交換の経路表](../../compiler/driver/routes/data/execution_availability.csv)では、TCP の5操作と UDP の4操作のネイティブ実行を、表中の入力と権限の範囲に限定する。MIR とネイティブは個別に判定する。
