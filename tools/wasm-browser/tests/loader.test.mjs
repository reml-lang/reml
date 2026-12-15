import assert from "node:assert/strict";
import { test } from "node:test";
import { instantiateRemlCore, RemlBrowserDiagnostic, REML_BROWSER_LOADER_SCHEMA } from "../loader.mjs";
import { coreModule } from "./support/wasm-fixtures.mjs";

const valid = coreModule();
const budget = (actual, limit) => (error) => {
  assert.ok(error instanceof RemlBrowserDiagnostic);
  assert.equal(error.code, "execution.wasm.resource_limit");
  assert.deepEqual(error.details, { resource: "module_bytes", actual, limit });
  return true;
};
const unavailable = (phase, cause, status) => (error) => {
  assert.ok(error instanceof RemlBrowserDiagnostic);
  assert.equal(error.code, "execution.browser.artifact_unavailable");
  assert.equal(error.details.phase, phase);
  if (cause) assert.equal(error.details.cause, cause);
  if (status) assert.equal(error.details.status, status);
  return true;
};

function mockResponse(chunks = [valid], { status = 200, length, readErrorAt = -1,
  cancelError = false, releaseError = false, readerError = false } = {}) {
  const counts = { read: 0, cancel: 0, release: 0, arrayBuffer: 0, bodyCancel: 0 };
  const failure = new TypeError("読み取り失敗");
  let index = 0;
  const reader = {
    async read() {
      counts.read++;
      if (index === readErrorAt) throw failure;
      if (index === chunks.length) return { done: true };
      return { done: false, value: chunks[index++] };
    },
    async cancel() {
      counts.cancel++;
      if (cancelError) throw new Error("cancel の二次失敗");
    },
    releaseLock() {
      counts.release++;
      if (releaseError) throw new Error("解放の二次失敗");
    },
  };
  return {
    counts,
    ok: status >= 200 && status < 300,
    status,
    headers: new Headers(length === undefined ? {} : { "Content-Length": length }),
    body: {
      getReader() {
        if (readerError) throw failure;
        return reader;
      },
      async cancel() {
        counts.bodyCancel++;
        if (cancelError) throw new Error("body cancel の二次失敗");
      },
    },
    async arrayBuffer() {
      counts.arrayBuffer++;
      const all = new Uint8Array(chunks.reduce((size, chunk) => size + chunk.length, 0));
      let offset = 0;
      for (const chunk of chunks) { all.set(chunk, offset); offset += chunk.length; }
      return all.buffer;
    },
  };
}

async function withFetch(response, fn) {
  const original = globalThis.fetch;
  let init;
  globalThis.fetch = async (source, options) => {
    assert.equal(String(source), "https://example.invalid/module.wasm");
    init = options;
    if (response instanceof Error) throw response;
    return response;
  };
  try { return await fn(() => init); }
  finally { globalThis.fetch = original; }
}
const url = "https://example.invalid/module.wasm";

async function observeWasm(fn) {
  const originals = { compile: WebAssembly.compile, instantiate: WebAssembly.instantiate };
  const counts = { compile: 0, instantiate: 0 };
  for (const key of Object.keys(originals)) {
    WebAssembly[key] = (...args) => { counts[key]++; return originals[key](...args); };
  }
  try { await fn(counts); }
  finally { Object.assign(WebAssembly, originals); }
}

// global fetch / WebAssembly の差し替えは逐次実行し、finally で必ず復元する。
test("公開 API・引数・直接 exports・missing/非関数 export を維持", async () => {
  for (const source of [valid, valid.buffer]) {
    const loaded = await instantiateRemlCore(source);
    assert.equal(REML_BROWSER_LOADER_SCHEMA, "reml.browser-loader/1");
    assert.deepEqual(Object.keys(loaded), ["schema", "exports", "invoke"]);
    assert.equal(loaded.schema, REML_BROWSER_LOADER_SCHEMA);
    assert.equal(loaded.invoke(), 0);
    assert.equal(loaded.invoke("identity", [37]), 37);
    assert.equal(loaded.exports.identity(41), 41);
    for (const name of ["missing", "value"]) {
      assert.throws(() => loaded.invoke(name), { code: "execution.browser.export_unavailable",
        details: { export: name } });
    }
  }
});

test("actual import を検出し instantiate しない", async () => {
  await observeWasm(async (counts) => {
    await assert.rejects(instantiateRemlCore(coreModule({ imported: true })), (error) => {
      assert.equal(error.code, "execution.browser.ambient_import_denied");
      assert.deepEqual(error.details.imports, [{ module: "host", name: "ambient", kind: "function" }]);
      return true;
    });
    assert.deepEqual(counts, { compile: 1, instantiate: 0 });
  });
});

test("実行時報告がない終了値 1 を成功値として返す", async () => {
  const loaded = await instantiateRemlCore(coreModule({ exitStatus: 1 }));
  assert.equal(loaded.invoke(), 1);
});

test("不正な起動時付与を module の取得前に診断する", async () => {
  await withFetch(mockResponse(), async (fetchOptions) => {
    for (const grants of [null, ["test.selected@stable"], { "test.selected": "Stable" },
      { "test.selected\n": "stable" }]) {
      await assert.rejects(instantiateRemlCore(url, { launchCapabilityGrants: grants }), TypeError);
      assert.equal(fetchOptions(), undefined);
    }
  });
});

test("trap の export/default/null mapping と cause を維持", async () => {
  const exact = { path: "sample.reml", line: 7, column: 3 };
  const fallback = { path: "fallback.reml", line: 2, column: 1 };
  for (const [sourceMap, expected] of [
    [undefined, null], [{ exports: {} }, null], [{ default: fallback }, fallback],
    [{ exports: { reml_core_entry_v1: exact }, default: fallback }, exact],
    [{ exports: { reml_core_entry_v1: null }, default: fallback }, fallback],
  ]) {
    const loaded = await instantiateRemlCore(coreModule({ trap: true }), { sourceMap });
    assert.throws(() => loaded.invoke(), (error) => {
      assert.equal(error.code, "execution.wasm.trap");
      assert.deepEqual(error.details, { export: "reml_core_entry_v1", source: expected,
        source_mapping: expected ? "exact" : "unknown", cause: "RuntimeError" });
      return true;
    });
  }
});

test("バッファは L−1/L を受理し L+1 を compile 前に拒否", async () => {
  for (const source of [valid, valid.buffer]) {
    assert.equal((await instantiateRemlCore(source, { maxModuleBytes: valid.length + 1 })).invoke(), 0);
    assert.equal((await instantiateRemlCore(source, { maxModuleBytes: valid.length })).invoke(), 0);
    await observeWasm(async (counts) => {
      await assert.rejects(instantiateRemlCore(source, { maxModuleBytes: valid.length - 1 }),
        budget(valid.length, valid.length - 1));
      assert.deepEqual(counts, { compile: 0, instantiate: 0 });
    });
  }
});

for (const length of [undefined, String(valid.length), "1", "99999999", "NaN"]) {
  for (const split of [false, true]) {
    test(`ヘッダー ${length ?? "欠落"}・${split ? "複数" : "単一"} chunk は実 bytes で判定`, async () => {
      const chunks = split ? [valid.subarray(0, 9), valid.subarray(9)] : [valid];
      for (const limit of [valid.length, valid.length + 1]) {
        const response = mockResponse(chunks, { length });
        await withFetch(response, async (init) => {
          assert.equal((await instantiateRemlCore(url, { maxModuleBytes: limit })).invoke(), 0);
          assert.equal(init().credentials, "omit");
        });
        assert.deepEqual(response.counts, { read: chunks.length + 1, cancel: 0, release: 1,
          arrayBuffer: 0, bodyCancel: 0 });
      }
      const response = mockResponse(chunks, { length });
      await withFetch(response, () => observeWasm(async (counts) => {
        await assert.rejects(instantiateRemlCore(url, { maxModuleBytes: valid.length - 1 }),
          budget(valid.length, valid.length - 1));
        assert.deepEqual(counts, { compile: 0, instantiate: 0 });
      }));
      assert.deepEqual(response.counts, { read: chunks.length, cancel: 1, release: 1,
        arrayBuffer: 0, bodyCancel: 0 });
    });
  }
}

for (const chunks of [
  [new Uint8Array(100), new Uint8Array(1)],
  [new Uint8Array(8), new Uint8Array(4), new Uint8Array(1)],
  [new Uint8Array(10), new Uint8Array(1), new Uint8Array(1)],
]) {
  test(`超過時に後続/EOF を読まない (${chunks.map((chunk) => chunk.length)})`, async () => {
    const response = mockResponse(chunks);
    const expectedReads = chunks[0].length > 10 ? 1 : 2;
    const actual = chunks.slice(0, expectedReads).reduce((n, chunk) => n + chunk.length, 0);
    await withFetch(response, () => observeWasm(async (counts) => {
      await assert.rejects(instantiateRemlCore(url, { maxModuleBytes: 10 }), budget(actual, 10));
      assert.deepEqual(counts, { compile: 0, instantiate: 0 });
    }));
    assert.equal(response.counts.read, expectedReads);
    assert.equal(response.counts.cancel, 1);
    assert.equal(response.counts.release, 1);
    assert.equal(response.counts.arrayBuffer, 0);
  });
}

for (const status of [404, 500]) {
  test(`HTTP ${status} は本文を読まず cancel`, async () => {
    const response = mockResponse([valid], { status, cancelError: true });
    await withFetch(response, () => observeWasm(async (counts) => {
      await assert.rejects(instantiateRemlCore(url), unavailable("http", undefined, status));
      assert.deepEqual(counts, { compile: 0, instantiate: 0 });
    }));
    assert.deepEqual(response.counts, { read: 0, cancel: 0, release: 0, arrayBuffer: 0, bodyCancel: 1 });
  });
}

test("fetch 拒否を取得診断へ正規化", async () => {
  await withFetch(new TypeError("network"), () => observeWasm(async (counts) => {
    await assert.rejects(instantiateRemlCore(url), unavailable("fetch", "TypeError"));
    assert.deepEqual(counts, { compile: 0, instantiate: 0 });
  }));
});

test("途中 read 失敗・二次 cancel/解放失敗でも主 cause を維持", async () => {
  for (const secondary of [false, true]) {
    const response = mockResponse([valid.subarray(0, 9), valid.subarray(9)],
      { readErrorAt: 1, cancelError: secondary, releaseError: secondary });
    await withFetch(response, () => observeWasm(async (counts) => {
      await assert.rejects(instantiateRemlCore(url), unavailable("read", "TypeError"));
      assert.deepEqual(counts, { compile: 0, instantiate: 0 });
    }));
    assert.deepEqual(response.counts, { read: 2, cancel: 1, release: 1, arrayBuffer: 0, bodyCancel: 0 });
  }
});

test("reader 取得失敗は fallback せず body を後始末", async () => {
  const response = mockResponse([valid], { readerError: true, cancelError: true });
  await withFetch(response, () => observeWasm(async (counts) => {
    await assert.rejects(instantiateRemlCore(url), unavailable("read", "TypeError"));
    assert.deepEqual(counts, { compile: 0, instantiate: 0 });
  }));
  assert.equal(response.counts.bodyCancel, 1);
  assert.equal(response.counts.arrayBuffer, 0);
});

test("超過の主診断を二次 cancel/解放失敗で上書きしない", async () => {
  const response = mockResponse([valid], { cancelError: true, releaseError: true });
  await withFetch(response, () => assert.rejects(instantiateRemlCore(url, { maxModuleBytes: 1 }),
    budget(valid.length, 1)));
  assert.equal(response.counts.cancel, 1);
  assert.equal(response.counts.release, 1);
});

for (const bytes of [new Uint8Array(), new Uint8Array([1, 2, 3, 4]), valid.subarray(0, valid.length - 1),
  new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0, 1, 1, 255])]) {
  test(`不正 Wasm ${bytes.length} bytes は CompileError`, async () => {
    await observeWasm(async (counts) => {
      await assert.rejects(instantiateRemlCore(bytes), WebAssembly.CompileError);
      await withFetch(mockResponse([bytes]), () => assert.rejects(instantiateRemlCore(url), WebAssembly.CompileError));
      assert.deepEqual(counts, { compile: 2, instantiate: 0 });
    });
  });
}

test("null body は空 Wasm として拒否", async () => {
  await withFetch({ ok: true, status: 204, body: null }, () =>
    assert.rejects(instantiateRemlCore(url), WebAssembly.CompileError));
});

test("上限の不正値を fetch 前に拒否、0 は有効", async () => {
  for (const [value, errorType] of [["8", TypeError], [{}, TypeError], [false, TypeError],
    [-1, RangeError], [NaN, RangeError], [Infinity, RangeError], [1.5, RangeError],
    [Number.MAX_SAFE_INTEGER + 1, RangeError]]) {
    let calls = 0;
    const original = globalThis.fetch;
    globalThis.fetch = () => { calls++; throw new Error("呼んではいけない"); };
    try { await assert.rejects(instantiateRemlCore(url, { maxModuleBytes: value }), errorType); }
    finally { globalThis.fetch = original; }
    assert.equal(calls, 0);
  }
  await assert.rejects(instantiateRemlCore(valid, { maxModuleBytes: 0 }), budget(valid.length, 0));
  await assert.rejects(instantiateRemlCore(new Uint8Array(), { maxModuleBytes: 0 }), WebAssembly.CompileError);
});

test("既定上限は16 MiB、typed array の view 範囲だけを計数", async () => {
  const backing = new Uint8Array(valid.length + 100);
  backing.set(valid, 50);
  const view = backing.subarray(50, 50 + valid.length);
  assert.equal((await instantiateRemlCore(view, { maxModuleBytes: valid.length })).invoke(), 0);
  const actual = 16 * 1024 * 1024 + 1;
  await observeWasm(async (counts) => {
    await assert.rejects(instantiateRemlCore(new Uint8Array(actual)), budget(actual, actual - 1));
    assert.equal(counts.compile, 0);
  });
});

test("実 Response/ReadableStream の EOF・超過 cancel・lock 解放", async () => {
  for (const overflow of [false, true]) {
    let pulled = 0;
    let cancelled = 0;
    const body = new ReadableStream({
      pull(controller) {
        pulled++;
        if (pulled === 1) controller.enqueue(valid);
        else controller.close();
      },
      cancel() { cancelled++; },
    }, { highWaterMark: 0 });
    const response = new Response(body);
    await withFetch(response, async () => {
      if (overflow) await assert.rejects(instantiateRemlCore(url, { maxModuleBytes: 1 }), budget(valid.length, 1));
      else assert.equal((await instantiateRemlCore(url, { maxModuleBytes: valid.length })).invoke(), 0);
    });
    assert.equal(body.locked, false);
    assert.equal(pulled, overflow ? 1 : 2);
    assert.equal(cancelled, overflow ? 1 : 0);
  }
});

test("実 ReadableStream の途中失敗でも lock を解放", async () => {
  let pulled = 0;
  const body = new ReadableStream({
    pull(controller) {
      pulled++;
      if (pulled === 1) controller.enqueue(valid.subarray(0, 8));
      else controller.error(new TypeError("途中失敗"));
    },
  }, { highWaterMark: 0 });
  await withFetch(new Response(body), () => observeWasm(async (counts) => {
    await assert.rejects(instantiateRemlCore(url), unavailable("read", "TypeError"));
    assert.deepEqual(counts, { compile: 0, instantiate: 0 });
  }));
  assert.equal(body.locked, false);
  assert.equal(pulled, 2);
});

test("URL の既定上限と内部 abort は超過時だけ作動", async () => {
  const actual = 16 * 1024 * 1024 + 1;
  for (const overflow of [false, true]) {
    const response = mockResponse([overflow ? new Uint8Array(actual) : valid]);
    await withFetch(response, async (init) => {
      if (overflow) await assert.rejects(instantiateRemlCore(url), budget(actual, actual - 1));
      else await instantiateRemlCore(url);
      assert.equal(init().signal.aborted, overflow);
    });
  }
});
