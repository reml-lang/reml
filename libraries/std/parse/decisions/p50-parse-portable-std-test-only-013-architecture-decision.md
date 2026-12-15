# P50 parse test-only 013 architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

## 結論

8 APIは既存の3 direct-native routeと5 custom LLVM routeを維持し、完全署名と所有権をauthoring contractへ昇格する。`parse_i64`は無suffix正準symbolをradix必須の2引数ABIへ更新し、同一ABIのv2 aliasとdecimal-onlyの明示v1互換providerを残す。`padded`のspace型、precedence config schema、非有限float、ParseLimitsの負値と未検証Arc復元を正準境界から除去する。

## 所有権と失敗境界

- 生成parserは入力parserを共有保持し、caller ownerを消費しない。`opt`のpayload、`or` / `or_with`の結果、`padded`の本体値、数値変換の`Result` graphは実行ごとのowned値である。
- `PrecedenceBuilder`はimmutable snapshotとして新しいlevel/build結果を返す。live-handle registryを通過したhandleだけをArcへ復元し、foreign/released handleはnullまたはno-opへ閉じる。
- precedence configはrecord tagと`operand_label` / `space`のsource schemaを照合する。単一`operand_label`をparser pointerとして扱う位置依存解釈は禁止する。
- `parse_i64`は明示radix 2〜36と全byte消費を要求し、embedded NUL、invalid digit、overflowを`Err(StringError)`へ閉じる。`parse_f64`は有限値だけを成功とする。
- `ParseLimits.new`は5軸すべての非負値を要求する。負値と`usize`変換不能値はnull failureとし、unboundedは`RunConfig.default`の未指定軸だけで表す。handleはlive registryでretain/releaseする。
- `padded`は`SkipLeft(space, body)`と`SkipRight(..., space)`を正準planへ保存し、AOT経路でも前後spaceを消費して本体値だけを返す。

## C2出口

runtimeのsuccess/failure/lifecycle、contract/frontend/backend全回帰、8 API同一fixtureのfresh Darwin arm64 AOT、Wasm fail-close、151 projection一致を実行証拠へ固定する。
