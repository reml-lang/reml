# Reml browser deployment profile

`wasm32-unknown-unknown` Core moduleを、browser向けpackageとして配置するExperimental profileです。targetそのものを`browser`へ改名せず、import-free artifactにloader、source map、manifestを添えます。

```bash
node tools/wasm-browser/package-browser.mjs \
  tests/examples/wasm/core_control.reml /tmp/reml-browser-package
```

loaderはambient Web API importを一切受け付けません。DOM、fetch、timer、consoleへのguest importはinitial profileでは未対応です。module size上限、missing export、trapは安定したdiagnostic codeへ正規化します。配信時は`.wasm`を`application/wasm`で返し、CSPの`script-src`へ`'wasm-unsafe-eval'`を許可してください。`'unsafe-eval'`は不要です。shared memoryを将来有効にする場合に限りCOOP / COEPが追加要件になります。

権限属性を含むプログラムを配布する場合は、パッケージ生成時に `--capability ID` を指定します。実行時はホストが `launchCapabilityGrants` に付与を指定します。

```js
const module = await instantiateRemlCore("/module.wasm", {
  launchCapabilityGrants: { "example.render": "stable" },
});
module.invoke();
```

IDが付与されていない場合、`invoke()` は `execution.capability.denied` を持つ `RemlBrowserDiagnostic` を送出します。同じIDのStageが不足する場合の診断コードは `execution.capability.stage_insufficient` です。

E2EはPlaywright 1.59.1をexact pinし、ChromiumとWebKitで同じloader contract、error contract、source mappingを検証します。
