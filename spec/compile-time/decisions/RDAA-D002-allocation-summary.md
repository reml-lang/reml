# RDAA-D002: allocation summary

現在の対応範囲は仕様・API 参照資料を優先します。

- 状態: `Approved`
- 決定日時: `2026-09-02 16:32 JST`

関数summaryは `NoAlloc < MayAlloc < Unknown` の保守的latticeとする。`MayAlloc`は確保sourceが既知、`Unknown`は保証不能、`NoAlloc`だけが`@no_alloc`を満たす。calleeの`MayAlloc`または`Unknown`をcallerへ伝播し、再帰SCCを固定点まで評価する。

dynamic dispatch、higher-order call、未解決generic、契約なしexternはUnknownである。import artifactは `reml.allocation-summary/1` とproducer/body identityを要求し、欠落・未知versionをNoAllocへ推測しない。
