import { expect, test } from "@playwright/test";
import { readFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { resolve } from "node:path";

const root = resolve(process.env.REML_LOADER_TEST_RUN_ROOT ?? ".", "fixtures");
let sizes;
test.beforeAll(() => {
  // 出自不足を skip や成功へ変換しない。identity は生成元の記録から供給する。
  const identity = JSON.parse(readFileSync(resolve(root, "identity.json"), "utf8"));
  expect(identity.compiler.revision).toMatch(/^[a-f0-9]{40}$/);
  expect(identity.compiler.source_snapshot_sha256).toMatch(/^[a-f0-9]{64}$/);
  expect(identity.compiler.binary_sha256).toMatch(/^[a-f0-9]{64}$/);
  expect(Object.keys(identity.compiler.dependencies).length).toBeGreaterThan(0);
  for (const value of Object.values(identity.compiler.dependencies)) expect(value).toMatch(/^[a-f0-9]{64}$/);
  expect(Object.keys(identity.toolchain).length).toBeGreaterThan(0);
  sizes = {};
  for (const name of ["control", "trap"]) {
    const entry = identity.artifacts[name];
    expect(entry.generation.argv.length).toBeGreaterThan(0);
    expect(entry.generation.target).toBe("wasm32-unknown-unknown");
    expect(entry.generation.entry).toBe("reactor");
    for (const file of ["source.reml", "module.wasm", "module.reml-source-map.json", "package.json"]) {
      const bytes = readFileSync(resolve(root, name, file));
      expect(createHash("sha256").update(bytes).digest("hex")).toBe(entry.sha256[file]);
      if (file === "module.wasm") {
        sizes[name] = bytes.length;
        expect(WebAssembly.Module.imports(new WebAssembly.Module(bytes))).toEqual([]);
      }
    }
  }
});

async function invoke(page, name, options = {}) {
  return page.evaluate(async ({ name, options }) => {
    const { instantiateRemlCore } = await import("/loader.mjs");
    const sourceMap = await fetch(`/fixtures/${name}/module.reml-source-map.json`).then((response) => response.json());
    try {
      const loaded = await instantiateRemlCore(`/fixtures/${name}/module.wasm`, {
        sourceMap, maxModuleBytes: options.limit,
      });
      return { ok: true, schema: loaded.schema, keys: Object.keys(loaded),
        result: loaded.invoke(options.exportName), exports: Object.keys(loaded.exports) };
    } catch (error) {
      return { ok: false, code: error.code, details: error.details };
    }
  }, { name, options });
}

test("固定 compiler control: 正常・公開形・上限ちょうど", async ({ page, browser }) => {
  await page.goto("/");
  console.log(`ブラウザ版: ${browser.version()}`);
  expect(await invoke(page, "control", { limit: sizes.control })).toMatchObject({
    ok: true, schema: "reml.browser-loader/1", keys: ["schema", "exports", "invoke"], result: 0,
  });
  expect(await invoke(page, "control")).toMatchObject({ ok: true, result: 0 });
});

test("固定 compiler control: missing export・1 byte 超過", async ({ page }) => {
  await page.goto("/");
  expect(await invoke(page, "control", { exportName: "missing_export" })).toMatchObject({
    ok: false, code: "execution.browser.export_unavailable", details: { export: "missing_export" },
  });
  expect(await invoke(page, "control", { limit: sizes.control - 1 })).toMatchObject({
    ok: false, code: "execution.wasm.resource_limit",
    details: { resource: "module_bytes", actual: sizes.control, limit: sizes.control - 1 },
  });
});

test("固定 compiler trap: source map unknown を維持", async ({ page }) => {
  await page.goto("/");
  expect(await invoke(page, "trap", { limit: sizes.trap })).toMatchObject({
    ok: false, code: "execution.wasm.trap", details: { export: "reml_core_entry_v1",
      source: null, source_mapping: "unknown", cause: "RuntimeError" },
  });
});
