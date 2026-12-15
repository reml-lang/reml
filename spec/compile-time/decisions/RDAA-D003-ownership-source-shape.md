# RDAA-D003: ownership source shape

現在の対応範囲は仕様・API 参照資料を優先します。

- 状態: `Approved`
- 決定日時: `2026-09-02 16:32 JST`

ownership v1はextern function上の反復属性とし、subjectをnamed fieldで一意にする。

```reml
@ownership(parameter = "buffer", mode = "borrowed", lifetime = "call")
@ownership(parameter = "state", mode = "transferred", allocator = "lib", destructor = "lib_free")
@ownership(result = true, mode = "owned", allocator = "lib", destructor = "lib_free")
extern "C" { fn transform(buffer: Ptr<U8>, state: Ptr<State>) -> Ptr<U8> }
```

- `parameter`と`result=true`はexactly-one。
- modeはparameterで`borrowed|transferred`、resultで`owned`。
- 初版lifetimeはborrowed parameterの`call`だけ。
- transferred/ownedは非空allocator domainとdestructor symbolを必須とする。
- pointer/reference型以外、subject重複、未知parameterを拒否する。
- Typed以降はparameter名をindexへ解決し、nameとindexを照合用に保持する。

旧 `@ownership("...")` はsubjectを推測できないため自動変換せずmigration errorとする。
