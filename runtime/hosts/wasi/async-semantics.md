# WASI 0.3 の非同期処理と公開条件

WASI 0.3（Preview 3）の導入に向け、Reml が WIT の `future<T>` と `stream<T>` に対応付ける値の意味と、ターゲットの公開条件を定める。現在利用できる Wasm の成果物は[WebAssembly ターゲット](../../../compiler/backend/wasm/reference.md)を参照する。

<a name="1-status"></a>

## 現在の提供状況

`wasm32-wasip3`は、現在のRemlの正準targetとして公開しない。

[公開に必要な検証](#5-promotion-gate)の条件を満たしていない間は、`execution.target.wasi_p3_not_ready`で明示的に拒否する。

p2 Component、native async、browser loaderへ暗黙に切り替えてはならない。

<a name="2-future"></a>

## Future の状態と取消し

RemlがWIT `future<T>`へ対応付ける値について、状態と操作の契約を次のように定める。

| 操作・条件 | 状態と結果 |
| --- | --- |
| 値を確定する（resolve） | `pending`から`ready(T)`へ、高々一度だけ遷移する |
| 取消しを要求する（cancellation） | `pending`から`cancelled`への協調的な要求とする。完了済みのFutureを巻き戻さない |
| handleを破棄する（drop） | 保持値とhost resourceを解放し、`dropped`へ遷移する |
| cancel / dropの後でresolveする | 拒否する |

Remlのtask・代数的効果へ接続するときは、処理を中断する位置（suspension point）をMIRへ明示する。

再開操作（resume）は、同じcontinuationを高々一度だけ消費する。

panic、型付きerror、cancellationは、それぞれ別の終了理由として保持する。

### 準備用モデルと実装上の課題

現行の共有Rust契約は、Futureの状態と保持値を扱う準備用モデルである。

その単体検証を、WIT handle・host resourceの解放やMIRからのp3実行の証拠にはしない。

取消し要求と通常完了が競合する場合、解放完了の時点、hostの通知とRemlの状態を対応付ける詳細は課題 F170へ引き継ぐ。

<a name="3-stream-and-backpressure"></a>

## Stream の容量と終了

RemlがWIT `stream<T>`へ対応付ける値は、順序を保持し、bufferに上限を持つchannelとして扱う。

送信側（producer）と受信側（consumer）は次の契約に従う。

| 対象 | 契約 |
| --- | --- |
| 送信量の上限 | producerはconsumer credit（受信側が許す量）/ buffer capacity（bufferの容量）の範囲を超えてpushしてはならない |
| 上限を超えるpush | `wasi.async.stream.backpressured`とする |
| 代替として禁止する処理 | busy loop、上限のないhost allocation、通知しないデータ破棄（silent drop） |

### 取消し・解放と終端

cancellation / dropでは、buffer内の値と関連resourceを解放し、以後のpushを拒否する。

終端errorはdata itemへ混入させず、stream完了の型付き結果として伝える。

### 準備用モデルと実装上の課題

現行の共有Rustモデルは、buffer容量、値の順序、cancel / dropによる保持値の解放を扱う。

型付き終端結果との接続は課題 F171、consumer creditとbuffer容量の関係・更新は課題 F172で照合する。

空のbufferを観測することだけで、正常完了やerror終了を判断したとは扱わない。

本節のstream全体の取消し・破棄と、hostで進行中の一回のreadを取り消す操作との対応は、課題 F170で扱う。

hostのread取消しの仕様を、そのまま本節のstream全体の終了規則へ置き換えない。

<a name="4-compatibility-boundary"></a>

## WASI 0.2 との互換性

p3は、feature gateを設けた別profileとして導入する。

p2を上書きしてはならない。

p3導入後も、p2のartifact、capability manifest、host runnerは同じ意味を保つ。

p3 Componentからp2 interfaceへdowngradeするadapterは、Future / Streamをblocking callへ暗黙に変換してはならない。

<a name="5-promotion-gate"></a>

## 公開に必要な検証

次の5条件を**すべて**満たした場合だけ、Experimental target profileを追加できる。

| 条件 | 満たす必要があること |
| --- | --- |
| compiler・runtimeの接続 | Future / Stream / cancellation / drop / backpressureのcompiler・runtime E2Eが通る |
| 実用host | 通常releaseでsecurity fixを受け取れる互換hostが二つ以上ある |
| ABIとinterfaceの固定 | Component async ABIとWASI interface versionを厳密に固定できる |
| p2との互換 | p2の回帰が0件である |
| 監査 | capability、timeout、memory、buffer creditがartifact / execution auditに残る |

単体テストは準備用モデルを検証する。公開の判定には、実際のホストと Reml のコンパイラ・ランタイムをつないで得た証拠も必要である。

## 過去の判定と再評価

2026年8月4日の初期判定では、次の固定バージョンを調べ、必要な互換ホストが二つ揃わなかったため導入を延期した。 初期判定の記録

| 当時の対象 | 当時の判定 |
| --- | --- |
| Wasmtime 47.0.3 | p3は実験段階で、不安定・未完成。p3限定のsecurity fixはpatch releaseの対象外 |
| jco 1.17.9 | async modeはWASI 0.2 interfaceのJSPI / Asyncify変換を扱い、p3互換hostとしては数えない |

この表は当時の調査記録であり、現在の全hostの対応一覧ではない。

再評価では、version、ABI・interfaceの適合、通常releaseでのsecurity fix、Remlのcompiler・runtime E2Eを改めて確認する。

現行Remlの固定host matrixとCLIの拒否案内を最新の判断根拠へ接続する追補は課題 F169で追跡する。

初期G7の記録は、当時の意味論・単体テスト・p2回帰の確認と、host要件の未達による延期を記録している。

過去の確認を、現在の全入力やp3 compiler・runtime E2Eの完了へ広げない。

再評価では F169 の判断根拠と、WP-11の実装・検証で残る対応を確認する。
