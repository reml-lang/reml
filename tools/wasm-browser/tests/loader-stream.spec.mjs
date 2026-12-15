import { expect, test } from "@playwright/test";

test("実 Response の境界・停止・読み取り失敗・lock 解放", async ({ page, browser }) => {
  await page.goto("/");
  const results = await page.evaluate(async () => {
    const { instantiateRemlCore } = await import("/loader.mjs");
    const { coreModule } = await import("/tests/support/wasm-fixtures.mjs");
    const bytes = coreModule();
    const original = globalThis.fetch;
    const results = [];
    try {
      for (const mode of ["exact", "oversize", "read-error", "invalid", "http"]) {
        let pulled = 0;
        let cancelled = 0;
        let init;
        const stream = new ReadableStream({
          pull(controller) {
            pulled++;
            if (mode === "read-error" && pulled === 2) controller.error(new TypeError("途中失敗"));
            else if (pulled === 1) controller.enqueue(mode === "invalid" ? new Uint8Array([1]) : bytes);
            else controller.close();
          },
          cancel() { cancelled++; },
        }, { highWaterMark: 0 });
        globalThis.fetch = async (source, options) => {
          init = options;
          return new Response(stream, { status: mode === "http" ? 500 : 200,
            headers: { "Content-Length": "1" } });
        };
        let outcome;
        try {
          const loaded = await instantiateRemlCore("/ignored.wasm", {
            maxModuleBytes: mode === "oversize" ? bytes.length - 1 : bytes.length,
          });
          outcome = { schema: loaded.schema, result: loaded.invoke() };
        } catch (error) {
          outcome = { code: error.code ?? error.name, details: error.details };
        }
        results.push({ mode, pulled, cancelled, locked: stream.locked,
          aborted: init.signal.aborted, credentials: init.credentials, outcome });
      }
    } finally { globalThis.fetch = original; }
    return results;
  });
  console.log(`ブラウザ版: ${browser.version()}`);
  expect(results.map((value) => value.locked)).toEqual([false, false, false, false, false]);
  expect(results.map((value) => value.pulled)).toEqual([2, 1, 2, 2, 0]);
  expect(results.map((value) => value.cancelled)).toEqual([0, 1, 0, 0, 1]);
  expect(results.map((value) => value.aborted)).toEqual([false, true, true, false, true]);
  expect(results.map((value) => value.credentials)).toEqual(Array(5).fill("omit"));
  expect(results[0].outcome).toEqual({ schema: "reml.browser-loader/1", result: 0 });
  expect(results[1].outcome).toMatchObject({ code: "execution.wasm.resource_limit" });
  expect(results[2].outcome).toMatchObject({ code: "execution.browser.artifact_unavailable",
    details: { phase: "read", cause: "TypeError" } });
  expect(results[3].outcome).toEqual({ code: "CompileError", details: undefined });
  expect(results[4].outcome).toMatchObject({ code: "execution.browser.artifact_unavailable",
    details: { phase: "http", status: 500 } });
});
