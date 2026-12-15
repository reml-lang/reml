# 0-1 型付き実行計画の設計契約

現在の対応範囲は仕様・API 参照資料を優先します。

## 1. 固定する原則

本計画は conductor の専用構文を廃止する。公開するのは通常の値・関数・型であり、`|>` は通常の第一引数挿入、`:` は通常の型注釈のままにする。専用のキーワード、特殊な関数名照合、暗黙の DSL 公開を後継機構へ持ち込まない。

既存の `ExecutionPlan` は strategy / error / scheduling / backpressure の設定値である。グラフ本体とは役割が異なるため、それをグラフ型として再解釈しない。

公開 API の配置候補は `std.concurrency` の高度な計画構築領域とする。P1 で既存の namespace / manifest と照合し、一つの正準配置を確定する。`std.parse` は parser・DSL 記述子・埋め込みを担い、計画 API へ接続する adapter を持てる。Capability と資源は既存 owner を再利用する。

## 2. 利用段階

### 2.1 通常の関数合成

観測付きのグラフや計画検証が不要なら、既存の構文で十分である。

```reml
fn source() -> Int = 40
fn sink(value: Int) -> Int = value + 2
fn pipeline() -> Int = source() |> sink
```

conductor の機械的な移行先を常にこの形にするわけではない。計画・権限集約・観測を必要とするコードは次の API へ移行する。

### 2.2 計画の合成

以下は **P1 で具体化する未実装 API の模式例**。`flow` / `then` / `run` / `options` は現行 API の存在を意味しない。

```reml
let pipeline = flow(source) |> then(sink)
let outcome = run(pipeline, options)
```

`flow(source)` は関数を登録し、`source()` をその場で実行しない。`then` は前段の出力型と後段の入力型を照合する。`run` までノード本体の効果は発生しない。名前解決は通常のシンボル解決に従い、同名のユーザー関数を compiler intrinsic と誤認しない。

### 2.3 グラフの構築

分岐・明示的な順序依存には、通常の builder API を用いる。API の役割は node の登録、port の取得、接続、順序 edge の追加、公開入出力の確定である。node を通常の `let` で束縛し、任意の識別子を暗黙に node ID と解釈しない。

P1 では二段の flow と三ノード以上のグラフを同じ基盤で表し、複数のグラフ間で node handle を取り違えないことを検証する。builder の借用・可変性は既存の Reml の型と所有権で表す。新しい借用体系や汎用計算式構文の導入を前提にしない。

## 3. データモデル

以下は意味上必要な型であり、正式な識別子・ジェネリック構文は P1 で確定する。

| 要素 | 必要な情報・不変条件 |
| --- | --- |
| 構築中グラフ | scope identity、node/edge、構築エラー。実行 API は受け取れない |
| 検証済み計画 | 明示的な入力型・出力型、潜在効果、要求 Capability、検証済み graph identity |
| ノード | 解決済み callable、入力・出力型、環境の保持方式、source span |
| port | 所属 graph/node、方向、型、port identity。自由文字列で偽造できない |
| data edge | 型の一致する出力 port と入力 port、有限 capacity |
| order edge | 値を配送しない前後関係。data edge と合わせて DAG である |
| 実行設定 | 既存 ExecutionPlan、資源上限、観測設定。設定が強制される owner が明確 |
| 実行結果 | 成功出力または構造化失敗、必要な診断・実行観測。最後の終端値に依存しない |

外部入力は型付きで明示し、単一の値をどの root が偶然先に消費するかという規則を使わない。初期実装は公開出力を一つに限定してよい。複数出力は明示的な tuple / record 集約へ拡張し、未指定の終端を暗黙に選ばない。

fan-out は値の複製・共有・移動規則を明示する。unique resource を暗黙に clone しない。初期実装で複数入力や fan-in を扱わない場合、検証段階で拒否する。将来の合流は port ごとの入力や結合関数を明示する。

## 4. 静的検証と動的構築

通常 API 化によって全ての構築を compile-time に実行できるとは仮定しない。

| 層 | 保証 |
| --- | --- |
| 通常の型検査 | callable の引数・戻り値、port 方向、型の一致、潜在効果、構築 API の正しい使用 |
| 静的な計画抽出 | 固定ノード・固定接続・定数設定を持つ宣言的な API 呼出しを認識し、未知接続、循環、値域違反をソース位置付きで早期診断 |
| 動的構築の確定 | 通常コードが組み立てたグラフを同じ validator で検証し、失敗は `Result`。未検証計画を実行できない |
| 読込み・実行開始 | wire の改変、型・callable・capability・engine・資源設定を再検証し、外部データを信頼しない |

静的抽出は解決済み API identity に基づき、綴りの文字列比較で実現しない。別名 import、module 境界、generic 関数、通常の user wrapper の扱いを P1 の対応表で示す。静的抽出の範囲外でも動的検証は省略されない。

固定的な通常 API で書いた旧 conductor 相当の最小グラフは、静的検証できることを必須とする。「ライブラリ化したので実行開始まで全て分からない」は受け入れない。一方、動的な topology の循環は構築確定時検証として明示する。

型表現に文字列ラベルだけを使わない。source annotation は実型に課す制約であり、node の実型を annotation で上書きしない。opaque handle が型境界を越えて偽造される経路も検査する。

## 5. 効果・Capability・公開

### 5.1 効果

計画は未実行の処理を持つ値である。潜在効果は plan の型付け情報、関数引数・戻り値、module interface を越えて維持し、`run` の効果へ反映する。generic 化や opaque 化で効果を消去し、純粋な関数から effectful plan を実行できてはならない。

P1 の必須検討事項は、既存の効果行・callable 型・契約 carrier でこの情報を表せるかである。必要な compiler 内部表現の拡張は許すが、conductor 専用 effect syntax を作らない。実現できる型表現と負例がない状態で P2 へ進まない。

### 5.2 要求と許可

計画は必要 Capability と Stage 下限を集約する。実行時のホスト許可とは分け、計画値を作ることや requirement を追加することで権限が増えないようにする。明示的な制約は推論された要求を狭める上限または検査条件として扱う。

設定値を保持するだけでは enforcement 完了ではない。resource limit、monitoring、error policy ごとに「検証主体」「実行主体」「違反時の診断」を登録する。対応していない設定は実行前に拒否する。

### 5.3 公開と DSL

通常の private 既定と `pub` を用いる。計画を定義しただけで DSL entry にしない。DSL として公開する場合だけ既存の `@dsl_export` 系契約へ接続し、manifest が参照する公開関数・値を明示する。

現行の DSL 関数は Parser を返す等の制約を持つため、全 Graph 値を無条件に `@dsl_export` へ許可しない。P1 で「parser / DSL 記述子として公開する adapter」と「一般の実行 entry」を分け、必要なら descriptor を版更新する。公開関数の種類は通常の Function / Value で表し、Conductor kind の代用品を追加しない。

埋め込み DSL の文書・位置・診断投影は `std.parse` と既存 embedding 契約へ移す。包含グラフを実行依存グラフへ混ぜない。

## 6. 実行・寿命・失敗

- 初期経路は有限の決定的逐次 DAG。data/order edge の和を検証し、一つのスケジュールを作る。
- 同順位の順序は決定的にするが、公開入力・出力や正しさを宣言順の偶然に依存させない。
- 完了、ノード失敗、cancel、budget 超過の全経路で、取得済み資源と子 task を既存 scope の終了契約へ接続する。開始イベントだけでなく資源取得の実体を追う。
- `Result<T,E>` を値として配送する操作と、`Err` を計画失敗へ伝播する操作を区別する。P1 で一つの既定規則と明示的な変換 API を選定する。
- cleanup 自体の失敗は元の失敗と共に報告する。終了イベントを出しただけで解放成功とみなさない。
- 同じ計画の再実行と並行実行を区別する。plan の記述と実行インスタンスの状態を分け、captured resource を再利用できない場合は型または検証で制限する。
- 最初の実装から任意 closure の永続化を要求しない。実行中の計画値と保存可能な wire を区別し、保存できない capture を含む計画の serialize を拒否する。

## 7. MIR と engine

新しい plan 契約は conductor 非依存の型・node/port identity・edge kind・source map・公開入出力を持つ。旧 `reml.conductor-plan/1` の名前や意味を黙って変更せず、新 schema を導入する。新 writer は新 schema のみを出力する。

通常 API の generic / callable lowering を旧 `ConductorDecl` へ変換して実現してはならない。計画を動的に構築する場合も、同じ validator と executor へ到達させる。通常の実行入口から新 plan を動かす source-level oracle を持つ。

MIR の成功を他 engine の成功へ外挿しない。compiler / provider の不在は効果発生前に拒否する。単純な関数合成の backend 経路は、計画 API の有無によって悪化させない。

## 8. P1 で確定する設計判断

| ID | 決める内容 | 必要な証拠 |
| --- | --- | --- |
| RCTP-D001 | 正準 namespace、型・関数名、全署名 | 既存 manifest と衝突せず、通常の呼出しとして解決できる |
| RCTP-D002 | plan の潜在効果、generic / module 境界 | 純粋境界からの不正実行を拒否する型検査試作 |
| RCTP-D003 | builder / port の所有権、公開入出力、fan-out | foreign graph、stale handle、unique value の誤共有を拒否 |
| RCTP-D004 | 静的抽出の範囲、共通 validator | 固定グラフの compile-time 拒否と動的グラフの実行前拒否 |
| RCTP-D005 | Result、cancel、cleanup、再実行 | 各終了経路での状態遷移表と資源収支 |
| RCTP-D006 | DSL export、manifest、wire / ABI の版 | 旧 consumer への移行表、未知版拒否、通常 entry の実行 |
| RCTP-D007 | 警告・edition 限定・最終削除の版境界 | 既存プロファイルへの登録、各互換面の撤去版が全件指定 |

これらは実装に必要な詳細判断であり、conductor 廃止の是非を再審議する項目ではない。
