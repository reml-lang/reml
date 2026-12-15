import { expect, test } from "@playwright/test";

async function invokePackage(page, directory, exportName = "reml_core_entry_v1", maxModuleBytes) {
  return page.evaluate(
    async ({ directory, exportName, maxModuleBytes }) => {
      const { instantiateRemlCore } = await import(`/${directory}/loader.mjs`);
      const sourceMap = await fetch(`/${directory}/module.reml-source-map.json`).then((value) =>
        value.json(),
      );
      try {
        const loaded = await instantiateRemlCore(`/${directory}/module.wasm`, {
          sourceMap,
          maxModuleBytes,
        });
        return { ok: true, result: loaded.invoke(exportName), schema: loaded.schema };
      } catch (error) {
        return {
          ok: false,
          code: error.code,
          details: error.details,
          errorName: error.name,
          message: error.message,
        };
      }
    },
    { directory, exportName, maxModuleBytes },
  );
}

test("import-free Core package loads and invokes", async ({ page }) => {
  await page.goto("/");
  await expect(invokePackage(page, ".tmp/control")).resolves.toEqual({
    ok: true,
    result: 0,
    schema: "reml.browser-loader/1",
  });
});

test("missing exports and module budget use stable diagnostics", async ({ page }) => {
  await page.goto("/");
  expect(await invokePackage(page, ".tmp/control", "missing_export")).toMatchObject({
    ok: false,
    code: "execution.browser.export_unavailable",
  });
  expect(await invokePackage(page, ".tmp/control", "reml_core_entry_v1", 1)).toMatchObject({
    ok: false,
    code: "execution.wasm.resource_limit",
    details: { resource: "module_bytes", limit: 1 },
  });
});

test("panic diagnostic maps back to the Reml source", async ({ page }) => {
  await page.goto("/");
  const result = await invokePackage(page, ".tmp/trap");
  expect(result).toMatchObject({
    ok: false,
    code: "execution.wasm.trap",
    details: {
      export: "reml_core_entry_v1",
      source: null,
      source_mapping: "unknown",
    },
  });
});
