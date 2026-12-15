export const REML_BROWSER_LOADER_SCHEMA = "reml.browser-loader/1";

export class RemlBrowserDiagnostic extends Error {
  constructor(code, message, details = {}) {
    super(message);
    this.name = "RemlBrowserDiagnostic";
    this.code = code;
    this.details = details;
  }
}

function checkModuleSize(actual, limit) {
  if (actual > limit) {
    throw new RemlBrowserDiagnostic(
      "execution.wasm.resource_limit",
      `module size ${actual} exceeds ${limit}`,
      { resource: "module_bytes", actual, limit },
    );
  }
}

function artifactUnavailable(phase, error, status) {
  return new RemlBrowserDiagnostic(
    "execution.browser.artifact_unavailable",
    phase === "http" ? `failed to fetch Reml Wasm artifact: ${status}`
      : `failed to ${phase} Reml Wasm artifact: ${error instanceof Error ? error.message : String(error)}`,
    { phase, ...(status === undefined ? {} : { status }),
      ...(error === undefined ? {} : { cause: error?.name ?? "unknown" }) },
  );
}

async function readBytes(source, limit) {
  if (source instanceof Uint8Array || source instanceof ArrayBuffer) {
    const bytes = source instanceof Uint8Array ? source : new Uint8Array(source);
    checkModuleSize(bytes.byteLength, limit);
    return bytes;
  }

  const controller = new AbortController();
  let response;
  let reader;
  let failure;
  let phase = "fetch";
  const chunks = [];
  let actual = 0;
  try {
    response = await fetch(source, { credentials: "omit", signal: controller.signal });
    phase = "http";
    if (!response.ok) throw artifactUnavailable(phase, undefined, response.status);
    phase = "read";
    if (response.body === null) return new Uint8Array();
    reader = response.body.getReader();
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;
      actual += value.byteLength;
      checkModuleSize(actual, limit);
      // 超過 chunk は保持しない。ヘッダーではなく実際の本文だけを計数する。
      if (value.byteLength !== 0) chunks.push(value);
    }
    const bytes = new Uint8Array(actual);
    let offset = 0;
    for (const chunk of chunks) {
      bytes.set(chunk, offset);
      offset += chunk.byteLength;
    }
    return bytes;
  } catch (error) {
    failure = error instanceof RemlBrowserDiagnostic ? error : artifactUnavailable(phase, error);
    controller.abort(failure);
    try {
      if (reader) await reader.cancel(failure);
      else if (response?.body) await response.body.cancel(failure);
    } catch {
      // 後始末の失敗で取得失敗・容量超過の主診断を置き換えない。
    }
    throw failure;
  } finally {
    chunks.length = 0;
    if (reader) {
      try {
        reader.releaseLock();
      } catch (error) {
        if (!failure) throw artifactUnavailable("read", error);
      }
    }
  }
}

const capabilityId = /^[a-z][a-z0-9_-]*(?:\.[a-z][a-z0-9_-]*)*$/;
const capabilityStages = ["experimental", "beta", "stable"];
const entryName = "reml_core_entry_v1";
const panicCode = "execution.program.panic";

function encodeLaunchGrants(grants) {
  if (grants === undefined) return new Uint8Array();
  if (grants === null || typeof grants !== "object" || Array.isArray(grants)) {
    throw new TypeError("launchCapabilityGrants must map capability IDs to stages");
  }
  const entries = Object.entries(grants).map(([id, stage]) => {
    if (!capabilityId.test(id) || id.trim() !== id || !capabilityStages.includes(stage)) {
      throw new TypeError(`invalid launch capability grant: ${id}`);
    }
    return `${id}@${stage}`;
  });
  return new TextEncoder().encode(entries.join(","));
}

function prepareLaunchGrants(exports, bytes) {
  const prepare = exports.reml_wasm_prepare_launch_grants_v1;
  if (bytes.length === 0 || typeof prepare !== "function") return;
  try {
    const offset = prepare(bytes.length) >>> 0;
    if (offset !== 0 && exports.memory instanceof WebAssembly.Memory) {
      new Uint8Array(exports.memory.buffer, offset, bytes.length).set(bytes);
      return;
    }
  } catch {
    // 領域の取得と書き込みの失敗を同じ起動診断にまとめる。
  }
  throw new RemlBrowserDiagnostic(
    "execution.browser.launch_grants_unavailable",
    "failed to prepare Reml Wasm launch capability grants",
  );
}

function decodeReport(bytes) {
  const flags = bytes[0];
  if ((flags & ~3) !== 0) return null;
  const entries = [];
  const decoder = new TextDecoder("utf-8", { ignoreBOM: true });
  let offset = 1;
  while (offset < bytes.length) {
    if (bytes.length - offset < 3) return null;
    const tag = bytes[offset] & 127;
    const truncated = (bytes[offset] & 128) !== 0;
    const length = bytes[offset + 1] | (bytes[offset + 2] << 8);
    offset += 3;
    if (bytes.length - offset < length || tag > 3) return null;
    let message = decoder.decode(bytes.subarray(offset, offset + length));
    offset += length;
    let code = panicCode;
    const details = {};
    if (tag === 3) {
      const [id, required, actual, ...extra] = message.split("@");
      const requiredIndex = capabilityStages.indexOf(required);
      const actualIndex = capabilityStages.indexOf(actual);
      if ((!truncated && !capabilityId.test(id)) || extra.length > 0 || requiredIndex < 0
          || (actual !== undefined && (actualIndex < 0 || actualIndex >= requiredIndex))) return null;
      code = actual === undefined
        ? "execution.capability.denied" : "execution.capability.stage_insufficient";
      message = actual === undefined
        ? "required launch capability was not granted" : "launch capability stage is insufficient";
      details.required_capability = id;
      details.required_stage = required;
      details.reason = actual === undefined ? "grant_missing" : "stage_mismatch";
      if (actual !== undefined) details.actual_stage = actual;
    }
    entries.push({ tag, truncated, code, message, details });
  }
  const [primary, ...cleanup] = entries;
  if (!primary || primary.tag === 2 || (primary.tag === 1 && (flags & 1) === 0)
      || cleanup.some(({ tag }) => tag === 1)) return null;
  if (primary.tag === 1) {
    primary.details.failure_origin = "body";
    primary.details.body_error = primary.message;
    if (primary.truncated) primary.details.body_error_truncated = true;
    primary.message = `Err(${primary.message}${primary.truncated ? "…" : ""})`;
  } else {
    if (flags & 1) primary.details.failure_origin = "cleanup";
    if (primary.truncated) primary.details.message_truncated = true;
  }
  if (cleanup.length > 0) {
    primary.details.cleanup_failures = cleanup.map(({ tag, code, message, details, truncated }) => ({
      code,
      message: tag === 2 ? `Err(${message}${truncated ? "…" : ""})` : message,
      ...details,
      ...(truncated ? { message_truncated: true } : {}),
    }));
  }
  if (flags & 2) primary.details.cleanup_failures_truncated = true;
  return primary;
}

function readPanicReport(exports) {
  const report = exports.reml_wasm_panic_report_v1;
  if (typeof report !== "function") return null;
  const location = report();
  const length = Number(BigInt.asUintN(64, location) >> 32n);
  if (length === 0) return null;
  const offset = Number(location & 0xffffffffn);
  const memory = exports.memory?.buffer;
  const decoded = memory && length <= 16_384 && offset + length <= memory.byteLength
    ? decodeReport(new Uint8Array(memory, offset, length)) : null;
  return decoded ?? { code: panicCode, message: "Reml runtime reported a program panic", details: {} };
}

export async function instantiateRemlCore(source, options = {}) {
  const maxModuleBytes = options.maxModuleBytes ?? 16 * 1024 * 1024;
  if (typeof maxModuleBytes !== "number") {
    throw new TypeError("maxModuleBytes must be a number");
  }
  if (!Number.isSafeInteger(maxModuleBytes) || maxModuleBytes < 0) {
    throw new RangeError("maxModuleBytes must be a non-negative safe integer");
  }
  const grants = encodeLaunchGrants(options.launchCapabilityGrants);
  const bytes = await readBytes(source, maxModuleBytes);

  const module = await WebAssembly.compile(bytes);
  const imports = WebAssembly.Module.imports(module);
  if (imports.length !== 0) {
    throw new RemlBrowserDiagnostic(
      "execution.browser.ambient_import_denied",
      "initial browser profile accepts import-free Core modules only",
      { imports },
    );
  }
  const instance = await WebAssembly.instantiate(module, Object.create(null));
  prepareLaunchGrants(instance.exports, grants);
  const sourceMap = options.sourceMap ?? { exports: {} };

  return {
    schema: REML_BROWSER_LOADER_SCHEMA,
    exports: instance.exports,
    invoke(name = entryName, args = []) {
      const callable = instance.exports[name];
      if (typeof callable !== "function") {
        throw new RemlBrowserDiagnostic(
          "execution.browser.export_unavailable",
          `Reml Wasm export is unavailable: ${name}`,
          { export: name },
        );
      }
      const mapped = sourceMap.exports?.[name] ?? sourceMap.default ?? null;
      const location = { export: name, source: mapped, source_mapping: mapped ? "exact" : "unknown" };
      let result;
      let report;
      try {
        result = callable(...args);
        if (name === entryName && result === 1) report = readPanicReport(instance.exports);
      } catch (error) {
        throw new RemlBrowserDiagnostic(
          "execution.wasm.trap",
          error instanceof Error ? error.message : String(error),
          { ...location, cause: error?.name ?? "unknown" },
        );
      }
      if (report) {
        throw new RemlBrowserDiagnostic(report.code, report.message, { ...report.details, ...location });
      }
      return result;
    },
  };
}
