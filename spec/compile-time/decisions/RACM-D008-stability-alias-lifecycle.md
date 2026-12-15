# RACM-D008: stabilityとalias lifecycle

現在の対応範囲は仕様・API 参照資料を優先します。

- 状態: `Approved`
- 決定日時: `2026-09-02 08:13 JST`

## stability

| 状態 | 最低成熟度 | 利用条件 | 互換性 |
| --- | --- | --- | --- |
| `Stable` | M4 | opt-in不要 | edition内でsource / wire契約を維持 |
| `Experimental` | M3 | featureまたはexperimental acknowledgementを要求 | schema versionとmigration noteを必須化 |
| `Deprecated` | 元状態と同等 | warning + canonical replacement | 最低1 editionの移行期間 |
| `Internal` | M2 | public sourceでは拒否 | 外部互換性なし |
| `Unsupported` | fail-close | 常にerror | 成功artifactを生成しない |

registryのstability enumへ `Internal` を追加し、LSPは全状態を明示する。Experimental属性のopt-in方式が未接続の間は、使用可能shapeを仕様で明示し、silent downgradeしない。

## alias lifecycle

1. aliasはcanonical entryのfieldとしてのみ定義する。
2. parser境界で一度だけcanonicalizeする。
3. LSP hover/completion、診断suggestion、artifactはcanonical nameをprimaryにする。
4. deprecation開始にはreplacement、warning code、開始edition、撤去可能edition、利用件数baselineを記録する。
5. 撤去後も旧artifactを新意味へ暗黙変換しない。

## 完了条件

- 全aliasにcanonical ownerと状態がある。
- stale alias、alias衝突、artifactへのalias漏出をCIで検出する。
- unsupported属性を受理して無視する経路が0件。
