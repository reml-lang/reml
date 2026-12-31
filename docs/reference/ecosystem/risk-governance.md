# リスクとガバナンス

<a name="risk--governance"></a>
<a name="0-仕様メタデータ"></a>

組織の役割と意思決定、リスクの識別と対応、監査とレビューの運営案を示す。実際の成果物と検査記録をローカルで照合する手順は[公開前のリリース検証](#7-local-release-verificationとunknown-governance)にある。

本文はドラフトである。指標の集計と報告は[ロードマップと評価指標](roadmap-metrics.md)、参加や運営の案内は[コミュニティとコンテンツ](community-content.md)を参照する。旧分析メモとの対応は F648 で追跡する。 実行台帳

<a name="3-ガバナンスモデル"></a>

## 運営体制と意思決定

<a name="31-組織構造"></a>

### 組織と役割

各組織の構成・担当領域と、役割・記録を次に示す。

| 組織 | 構成・担当領域 | 役割・記録 |
| --- | --- | --- |
| Steering Committee（SC） | コア開発者3名、コミュニティ代表2名、スポンサー代表1名で構成する | 言語仕様とロードマップの最終決定権を持つ |
| Technical Working Groups（TWG） | CLI、レジストリ、ツールチェーンなど領域別に設置する | 実務を担当する。各TWGは議事録を公開し、決定事項を `ADR` として残す |
| Community Council | イベント・コンテンツ施策 | 施策を統括し、CoC遵守を監督する |

これらの役割と、[コミュニティ運営ハンドブック（Draft）](community-handbook.md)や[Community章の運営原則](community-content.md#31-運営原則)との対応は実行台帳F654に残す。最終決定権、領域別の実務、施策の統括・監督をそれぞれ照合する。

<a name="32-意思決定プロセス"></a>

### 通常の変更と緊急時の判断

通常の仕様変更と、緊急対応の手順・期限を分けて示す。

| 対象 | 順序・期限 |
| --- | --- |
| 仕様変更 | `RFC -> 2 週間レビュー -> SC 承認 -> 実装` の順で進める |
| 緊急対応（セキュリティ等） | `Fast Track` として72時間以内に判定する |

決定事項は `ADR` として記録し、バージョン管理下の `adrs/` ディレクトリに保存する。採択/棄却の履歴を明確にする。

この手順・記録と、[設計判断の基準](../project/project-purpose.md#2-設計で迷った時の考え方)、[技術リスクへの対応](#21-技術リスク軽減)、[公開前のリリース検証](#7-local-release-verificationとunknown-governance)との対応は実行台帳F655に残す。レビューと判定の対象・起算、承認、ADRの保存先と履歴をそれぞれ照合する。

<a name="33-コミュニケーション"></a>

### 進捗の共有と変更の告知

進捗の共有と、重大な仕様変更の告知を分けて行う。

| 対象 | 共有・告知する内容 | 公開先・条件 |
| --- | --- | --- |
| 月次の公開ミーティング | 進捗と課題を共有する | 録画・議事録をコミュニティへ公開する |
| 重大な仕様変更 | ニュースレターとフォーラムで事前告知する | フィードバック期間を設ける |

この共有・告知と、[Community章のコミュニケーション](community-content.md#32-コミュニケーション)、[ロードマップ章のレビュー](roadmap-metrics.md#51-レビューサイクル)、[コミュニティ運営ハンドブック（Draft）](community-handbook.md)との対応は実行台帳F656に残す。開催・公開の対象と周期、事前告知とフィードバックの条件をそれぞれ照合する。

<a name="1-リスク分類"></a>

## リスクの識別

<a name="11-技術リスク"></a>

### 技術リスク

想定する問題と対応方針を、リスクごとに整理する。

| リスク | 想定する問題 | 対応方針 |
| --- | --- | --- |
| 性能回帰 | CLI・ランタイムの線形性能が維持できない場合、ユーザー体験が悪化する | `reml build` ベンチマークと[ロードマップと評価指標のKPI](roadmap-metrics.md)を連携させ、閾値違反時に即時対応する |
| 互換性破綻 | `TargetProfile`、`DslCapabilityProfile` の更新が後方互換性を損なう恐れがある | 互換性ポリシーをRFCで事前審議し、`allow-abi-drift` 等の緩和策を提供する |
| セキュリティ脆弱性 | レジストリ/CLIが攻撃に晒される | 署名・監査ログを義務化し、セキュリティレビューを標準化する |

これらのリスクと、[技術リスクへの対応](#21-技術リスク軽減)、[CLIのビルド・互換性処理](../../../tools/reml/reference/package-manager-cli.md#33-reml-build)、[DSL profileの契約](../../../runtime/reference/diagnostics-audit-capabilities.md#27-stdsystemruntime-dsl-capability-utility)、[レジストリのセキュリティ・監査](../../../tools/reml/reference/registry-distribution.md#6-セキュリティ監査)との対応は実行台帳F649に残す。性能の評価基準、互換性の緩和条件、署名・監査の適用範囲をそれぞれ照合する。

<a name="12-市場リスク"></a>

### 採用と認知のリスク

導入時の負担と、情報発信の不足を分けて確認する。

| リスク | 想定する問題 | 対応方針 |
| --- | --- | --- |
| 採用障壁 | 競合言語やDSLプラットフォームと比較して導入コストが高い場合、コミュニティ成長が停滞する | [学習用テンプレートの整備](community-content.md#22-テンプレート)で学習コストを下げる |
| ブランド認知不足 | 情報発信が不足すると、エコシステムが閑散化する | コミュニティの運営施策としてニュースレターやイベントを計画的に実施する |

学習用テンプレートの提供段階と発信施策は、[Community章のテンプレート](community-content.md#22-テンプレート)と[コミュニケーション](community-content.md#32-コミュニケーション)を読み合わせ、実行台帳F650で照合する。計画している対応と、提供済みの教材・実際の運営記録を分けて確認する。

<a name="13-リソースリスク"></a>

### 開発体制と財務のリスク

開発を担う体制と、運用を支える資金を分けて確認する。

| リスク | 想定する問題 | 対応方針 |
| --- | --- | --- |
| 開発体制の不足 | コアメンバーが限定される場合、メンテナンス負荷が集中する | ワーキンググループ制度でメンテナンスを分担し、バス係数を向上させる |
| 財務リスク | スポンサー離脱や資金不足でインフラ運用が困難になる | 多様なスポンサーシップと利用状況の透明化で信頼を維持する |

分担の仕組みは[組織と役割](#31-組織構造)、スポンサーシップと公開情報は[Community章のパートナーシップ](community-content.md#42-パートナーシップ)と[リソース配分](community-content.md#43-リソース配分)を読み合わせる。役割分担、資金・報告の対象と運営記録との対応は実行台帳F651に残す。

<a name="2-軽減戦略"></a>

## 対応を始める条件と期限

<a name="21-技術リスク軽減"></a>

### 技術リスクへの対応

リスクごとの軽減策、対応のトリガー、期限を次に示す。

| リスク | 軽減策 | トリガー | 対応期限 |
| --- | --- | --- | --- |
| 性能回帰 | ベンチマーク CI と `reml release performance REQUEST.json --fail-on-performance` | 基準版に対する中央値の悪化率の95%信頼区間の下限が5%以上 | 回帰を確認した日から2週間以内 |
| 互換性破綻 | `RFC + Implementation Plan` の二段階承認 | 破壊的変更提案 | リリース前にレビュー完了 |
| 脆弱性 | セキュリティレビュー、責任開示制度 | CVE 報告、内部検知 | 90 日以内に修正公開 |

比較結果には、確定した回帰の確認時刻と14日後の対応期限をUnix秒で記録する。報告には基準版のID、対象のキャッシュ条件、信頼区間を添える。 [性能比較の契約](roadmap-metrics.md#22-品質性能指標)

上の閾値・期限と、[技術リスク](#11-技術リスク)、[CLIの性能診断](../../../tools/reml/reference/package-manager-cli.md#42-フラグと環境変数)、[性能基準の整備予定](../../../tools/reml/reference/package-manager-cli.md#6-今後の作業)、[レジストリの脆弱性通報](../../../tools/reml/reference/registry-distribution.md#62-脆弱性通報)との対応は実行台帳F652に残す。トリガーの判定、承認とレビュー、対応期限の起算をそれぞれ照合する。

<a name="22-市場リソース軽減"></a>

### 学習支援・発信・財務の対応

軽減策に加え、フィードバック収集、年間計画への組込み、スポンサー報告の条件を示す。

| 対象 | 軽減策 | 実施・収集の条件 |
| --- | --- | --- |
| 採用障壁 | チュートリアル・サンプル追加、成功事例の共有で緩和する | 四半期ごとのフィードバックを収集する |
| ブランド認知 | SNS / ブログの定期更新、イベント登壇 | 年間計画に組み込む |
| 財務リスク | 6ヶ月の運営費用を常に確保する | 四半期ごとにスポンサー報告を実施する |

学習と四半期のフィードバックは、[Community章の学習パス](community-content.md#21-学習パス)と[フィードバック収集](community-content.md#23-フィードバック収集)を読み合わせる。財務上の対象は、[Community章のリソース配分](community-content.md#43-リソース配分)と[本章の財務リスク](#13-リソースリスク)も参照する。各施策の対象、実施・収集の条件、運営記録との対応は実行台帳F653に残す。

<a name="7-local-release-verificationとunknown-governance"></a>

## 公開前のリリース検証

`reml release verify REQUEST.json` は手元にある成果物と検査記録を読み取り、公開条件への適合を判定する。外部への送信は[公開コマンド](../../../tools/reml/reference/package-manager-cli.md#36-reml-publish)が担当する。 [公開 CLI ガイド](../../guides/tooling/reml-cli-current.md)

検査内容と出力は、入力するrequestの版によって次のように異なる。

| 版 | 検査内容 | 出力の契約 |
| --- | --- | --- |
| v1 | artifact/profile/evidenceのdigest、必須gate（required gate）、`not_applicable` の理由、waiverのscopeとexpiry | v1のSchemaと出力bytesを保持する |
| v2 | v1の検査に、未解消の証拠を管理するunknown governanceを加える | `governance_checked=true` を返す |
| v3 | 信頼済み公開ポリシー、実際の成果物ハッシュ、Ed25519署名、検査結果と署名付き例外承認を照合する | `pass`・`pass_with_exceptions`・`hold`・`fail` と元の検査結果を返す |

requestとdecisionの形式は、[v1 request Schema](../../../dev/release/schemas/promotion-request.schema.json)、[v1 decision Schema](../../../dev/release/schemas/promotion-decision.schema.json)、[v2 request Schema](../../../dev/release/schemas/promotion-request-v2.schema.json)、[v2 decision Schema](../../../dev/release/schemas/promotion-decision-v2.schema.json)を参照する。

### v2 の未確認事項と免除

`reml.promotion-request/2` では、statusが `unknown` のevidenceに、次の6項目をすべて持つ `unknown` オブジェクトを付ける。

| 管理する情報 | JSON field |
| --- | --- |
| 未解消の主張（claim） | `claim` |
| 影響（impact） | `impact` |
| 責任者（owner） | `owner` |
| 再確認の方法（recheck method） | `recheck_method` |
| 有効期限（expiry） | `expires_at_epoch_seconds` |
| 安全な代替手段（safe fallback） | `safe_fallback` |

fieldの欠落、空文字、期限切れはfail closedとし、検証を通過させない。十分に管理されていても、未解消ならdecisionは `unknown` であり、`pass` へ昇格しない。

waiverはowner、reason、artifact scope、expiryを持つ。v2のJSON fieldは、それぞれ `owner`、`reason`、`scope_artifact_sha256`、`expires_at_epoch_seconds` である。waiverをunknownの代用品にしない。

### v3 の公開ポリシーと例外承認

v3 の入口は `reml release verify REQUEST.json --policy POLICY.json --artifact ARTIFACT` である。公開方針として事前に合意したポリシーファイルを指定する。ポリシーは成果物の署名鍵、例外承認者の鍵、各項目の必須・任意、責任者、再確認方法と期限を定義する。 [v3要求](../../../dev/release/schemas/promotion-request-v3.schema.json) [v3判定](../../../dev/release/schemas/promotion-decision-v3.schema.json) [公開ポリシー](../../../dev/release/schemas/release-policy.schema.json)

必須項目が未確認の場合は `hold` を返し、項目、責任者、再確認方法、期限を記録する。任意項目の未確認も結果に記録する。必須項目が条件を満たせば `pass` とし、確定した不合格に有効な例外承認を使った場合は `pass_with_exceptions` とする。例外を適用した項目の元の結果は `fail` のまま記録する。

例外は、ポリシーでその項目に割り当てられた承認者の署名、対象項目、成果物と検査記録のSHA-256、理由、期限を照合する。成果物のハッシュと必須署名は常に実物に対して検証する。ポリシーファイルの実際のバイト列のSHA-256を署名対象へ含める。署名対象は、表の要素を記載順に並べたUTF-8のJSON配列で、区切りの空白を省く。

| 署名 | 署名対象 |
| --- | --- |
| 成果物 | `["reml.release-artifact/1", policy_sha256, artifact_sha256]` |
| 例外承認 | `["reml.release-exception/1", policy_sha256, gate, artifact_sha256, evidence_sha256, approver, reason, expires_at_epoch_seconds]` |

`reml publish --release-policy POLICY.json --release-evidence REQUEST.json` は、送信前に公開する成果物へ同じv3判定を適用する。`--audit-log PATH` を指定すると `publish.release_verify` に元の検査結果と公開判断を記録する。

### 結果と終了コード

主 CLI と互換バイナリ `reml_promotion_verify` は、同じdocument verifierを用いる。終了コードは、判定結果と入力・使用法のエラーを次のように区別する。

| 終了コード | 意味 |
| --- | --- |
| `0` | 判定が `pass` または `pass_with_exceptions` |
| `1` | 判定が `unknown`・`hold`・`fail` |
| `2` | 入力または使用法のエラー（input/usage error） |

fail closedと、decisionの `fail` は区別する。必須fieldの欠落などでrequestを読み取れない場合は入力エラーであり、decisionの判定に進んだ場合とは終了コードが異なる。必須gateに含まれないunknownやSchemaと実装の検査範囲など、照合が残る点は実行台帳F663に残す。共有verifier、版ごとの出力互換性、時刻条件と実行証拠の対応は実行台帳F664で確認する。ローカルな判定と、[通常の変更と緊急時の判断](#32-意思決定プロセス)・外部公開は、それぞれの対象と記録を読み合わせる。
<a name="4-監査--コンプライアンス"></a>

## 監査とデータの扱い

<a name="41-監査フレームワーク"></a>

### 操作ログとプラグイン監査

操作ログの保持と、プラグイン監査の方針・責任者を次のように定める。

| 項目 | 規則 |
| --- | --- |
| 操作ログ | [監査の記録](../../../runtime/reference/diagnostics-audit-capabilities.md)を使い、CLI/レジストリ/ツールチェーンの操作ログを保持する |
| 保持期間 | 180日 |
| 延長が必要な場合 | リクエストを受け付ける |
| プラグイン監査 | 拡張プラグインの監査契約を参照し、Capability ごとに責任者を割り当てる方針とする |

旧参照先 `../notes/dsl/dsl-plugin-roadmap.md` に相当する運営手順と、責任者の割り当ては実行台帳F657に残す。

[監査policyの契約](../../../runtime/reference/diagnostics-audit-capabilities.md#8-stdsystemaudit-auditerror-と-auditpolicy)、[CLIの監査ログ](../../../tools/reml/reference/package-manager-cli.md#52-監査ログ)、[レジストリの監査イベント](../../../tools/reml/reference/registry-distribution.md#61-監査イベント)、[拡張プラグインの監査](../../../libraries/plugins/extension-plugin-runtime.md#5-監査診断失敗分類)も読み合わせる。記録内容、保持・延長の適用、プラグインごとの方針と責任者をそれぞれ照合する。

<a name="42-データプライバシー"></a>

### 個人情報と保持期間

監査ログの処理と、イベント参加登録データの廃棄・共有を分けて確認する。

| 対象 | 条件・扱い |
| --- | --- |
| 監査ログ | 個人情報を含まないよう匿名化する |
| IP アドレスなど | 記録が必要な範囲と匿名化の方法を決める。ハッシュ化の適用範囲や、暗号化を採用する場合の鍵へのアクセスは検討事項とする。 |
| コミュニティイベントの参加登録データ | 12ヶ月で廃棄する。スポンサーへの共有は参加者の明示同意を条件とする |

保持期間の適用先は次のとおり。起算点は各規則の現行記述では未指定である。

| データ | 期間・適用先 |
| --- | --- |
| CLI・レジストリ・ツールチェーンの操作ログ | [操作ログとプラグイン監査](#41-監査フレームワーク)の180日。延長リクエストを受け付ける。 |
| チュートリアル完了後の匿名メトリクス | [コミュニティのフィードバック収集](community-content.md#23-フィードバック収集)の90日。提出コマンドは計画中。 |
| コミュニティイベントの参加登録データ | 本節の12ヶ月。 |
| リージョンごとのレジストリデータ | [レジストリの `retention_policy`](../../../tools/reml/reference/registry-distribution.md#43-ライセンスと法令遵守)で示す。 |

匿名化、ハッシュ化、暗号化それぞれの適用条件と、[監査の匿名化・秘匿化](../../../runtime/reference/diagnostics-audit-capabilities.md#13-stdsystemaudit-プライバシー保護とセキュリティ)、[digest等の適用範囲](../../../libraries/std/crypto-identity/reference.md#1-適用範囲)、[Community章のフィードバック収集](community-content.md#23-フィードバック収集)との対応は実行台帳F658に残す。匿名化とハッシュ化・鍵の関係、廃棄の対象・起算、共有の同意をそれぞれ照合する。

<a name="43-コンプライアンス報告"></a>

### 監査結果と対応計画の報告

年次の報告と、法規制が変更された場合の対応計画を分けて示す。

| 対象・契機 | 提示・公開する内容 | 周期・期限 |
| --- | --- | --- |
| コンプライアンス報告書 | 監査結果、改善策、個人情報取り扱いの状況をまとめて公開する | 年次 |
| 法規制の変更（GDPR, CCPA 等）が発生した場合 | 対応計画を提示する | 30日以内 |

この報告・計画と、[レジストリの法令遵守・保持ポリシー](../../../tools/reml/reference/registry-distribution.md#43-ライセンスと法令遵守)、[通常の変更と緊急時の判断](#32-意思決定プロセス)との対応は実行台帳F659に残す。報告する情報の対象と公開条件、規制変更の検知・対応計画の提示と期限の起算をそれぞれ照合する。

<a name="5-継続的改善"></a>

## レビューと改善

<a name="51-レビューサイクル"></a>

### 点検の周期

リスク評価とガバナンスモデルを、次の周期で点検する。

| 周期 | 開催・点検 | 更新・調整する内容 |
| --- | --- | --- |
| 四半期ごと | `Risk Review` を開催する | 既存リスク評価を更新する |
| 半年ごと | ガバナンスモデルを点検する | TWG編成や委任内容を調整する |

この周期・対象と、[ロードマップ章のレビュー](roadmap-metrics.md#51-レビューサイクル)、[組織と役割](#31-組織構造)との対応は実行台帳F660に残す。開催、評価の更新、編成・委任の調整と記録をそれぞれ照合する。

<a name="52-kpi-連動"></a>

### KPI 未達とインシデントへの対応

KPIの継続的な未達と、重大インシデントの発生に応じて、次の対応を行う。

| 対象・契機 | 対応 |
| --- | --- |
| 目標未達が続く領域 | [ロードマップと評価指標のKPI](roadmap-metrics.md)と連動させ、リスクレベルを自動的に引き上げる |
| 重大インシデント発生後 | `Postmortem` を公開し、原因と対策を共有する |

KPI集計は、直近の連続した期間で確定した未達だけを `consecutive_missed_periods` に数える。あらかじめ決めた `risk_after_missed_periods` に達したら `raise_level` を返す。判定保留・算出不可・達成や期間の空白があれば連続件数を区切る。 [分子・分母と欠測を含む判定](roadmap-metrics.md#kpi-の入力と集計)

この連動・共有と、[ロードマップ章のリスク評価](roadmap-metrics.md#41-リスクマトリクス)、[進捗の共有と変更の告知](#33-コミュニケーション)との対応は実行台帳F661に残す。継続未達の判定、リスクレベルの更新、インシデント後の公開をそれぞれ照合する。

<a name="6-今後の作業"></a>

## 今後整備する管理資料

今後整備する資料・手順と、調査・提案を分けて示す。

| 整備・調査する対象 | 行うこと |
| --- | --- |
| リスク管理の資料 | `risk-register.csv` と `mitigation-tracker.yml` のテンプレートを用意し、リスク情報の一貫した管理を実現する |
| セキュリティ通報フロー | 連絡先、暗号鍵、SLAを含む詳細手順を `../guides/security-response.md`（追加予定）にまとめる |
| コミュニティ代表の選出 | 選出プロセス（投票/推薦）の詳細を調査し、次回レビューまでに提案する |

これらの整備・提案と、[レジストリの脆弱性通報](../../../tools/reml/reference/registry-distribution.md#62-脆弱性通報)、[組織と役割](#31-組織構造)、[通常の変更と緊急時の判断](#32-意思決定プロセス)、[Community章の整備計画](community-content.md#7-今後の作業)との対応は実行台帳F662に残す。資料の提供段階、通報手順の対象、代表選出の調査・提案と期限をそれぞれ照合する。
