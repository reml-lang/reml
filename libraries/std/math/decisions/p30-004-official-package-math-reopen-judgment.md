# P30-004 official math compatibility forwarder separate reopen judgment

現在の対応範囲は仕様・API 参照資料を優先します。

## 結論

`std.math.mean`（`IAPI-44C7D4401A0F`）と`std.math.variance`（`IAPI-06781E31155B`）は、それぞれ`official.math.array.mean`（`IAPI-24DE2F811A7D`）と`official.math.array.variance`（`IAPI-7A462A5661A2`）へのcompatibility forwarderとして扱う。

targetは`reml-official-math` / `PKG-OFFICIAL-MATH`が所有するが、現時点ではlogical candidateであり、package配布artifact、frontend projection、実行routeを持たない。したがって本sliceでは、既存`std.math`のtyped surfaceとdirect-native providerをboundary-compatibility実体として保持する。core compilerへ`official.math`をbuiltin注入しない。

## 変更統制

- sourceとtargetは別API IDであり、同一ID relocationとして扱わない。
- source削除は未承認である。target配布面の先行追加、利用観測、deprecation、exact fix-it、移行期間が揃うまで維持する。
- target 2 APIの本実装はP50 function driftと公式package配布laneへ残す。本sliceでtargetを実装済みに昇格しない。
- source 2 APIのsignature、ABI、numeric provider意味論は変更しない。

## exit条件

1. source IDからtarget IDへの2本のboundary-forwarder対応が一意である。
2. `std.math.mean` / `variance`がtarget IDの`boundary-compatibility`物理edgeとして残る。
3. core compilerが`official.math`をbuiltinとして受理せず、既存`std.math`を受理する。
4. 既存numeric provider回帰がPASSし、target package未実装をunsupportedに維持する。
5. closure evidence v2とformal G0〜G11をPASSする。
