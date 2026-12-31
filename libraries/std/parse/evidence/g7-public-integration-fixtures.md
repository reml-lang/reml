# RPPETH-G7 公開統合fixture evidence

判定日時: `2026-08-25 21:59 JST`

## V12-E004 List変更とnested settings

`docs/books/programming/examples/V12/runnable/sprout_list_service.reml`を`V12-E004`として教材manifestへ登録した。`Settings { ports, enabled }`を持つnamed record `Service { name, settings }`を定義し、`service()`の公開型を`Parser<Service>`とした。tuple payloadからrecordを作るcallbackはnamed function `make_service`として渡す。

fixtureは`std.parse.sep_by`で整数文字列表現を読み、次を`main`の値oracleで検査する。

- 成功: 空、1要素、複数要素、空白・コメントtrivia、Service統合。
- 失敗: 閉じ忘れ、comma欠落、末尾comma、異種要素、誤った入れ子。
- payload: name、portsの順序と値、nested enabled値。

公開CLI結果はcheck exit 0、test exit 0、run exit 0、`main_executed=true`、`stdout="V12 sprout-list-service=ok\n"`である。test reportの`operation_count=262`、`termination=exited`も固定した。

## 新たに観測したlowering境界

返却型がmethod chainの外側からだけ決まる無注釈lambdaへ複雑なrecord bodyを直接書くと、frontendはcallback bodyを`kind=unknown`のMIRへ落とし、interpreter prelinkは`execution.mir.variant_unsupported`でfail closedした。一方、縮小した単純record lambdaはlowerでき、named function callbackは`MapFunction`として実行できる。

E004はnamed function callbackとnested tuple accessのinline評価を接続することで、named record `Parser<Service>`を公開MIRで完走した。無注釈lambda expected-signature推論の残る境界は`RPPETH-F015`としてG9で分類する。
