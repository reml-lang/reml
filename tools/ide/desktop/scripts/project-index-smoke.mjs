import { spawn } from "node:child_process";
import { mkdir, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = fileURLToPath(new URL(".", import.meta.url));
const prototypeRoot = resolve(__dirname, "..");
const workspaceRoot = join(tmpdir(), `reml-ide-v5-large-index-${Date.now()}`);
const fileCount = Number.parseInt(process.env.REML_IDE_INDEX_SMOKE_FILES ?? "120", 10);
const iterations = Number.parseInt(process.env.REML_IDE_INDEX_SMOKE_ITERATIONS ?? "2", 10);

let backend;
const pending = new Map();
let nextId = 1;
let stdoutBuffer = "";
let bootResolver;
let bootRejecter;
const bootPromise = new Promise((resolveBoot, rejectBoot) => {
  bootResolver = resolveBoot;
  bootRejecter = rejectBoot;
});

try {
  await createWorkspace(workspaceRoot, fileCount);
  backend = spawn("cargo", [
    "run",
    "--quiet",
    "--manifest-path",
    join(prototypeRoot, "rust/Cargo.toml"),
  ], {
    cwd: prototypeRoot,
    stdio: ["pipe", "pipe", "pipe"],
  });

  backend.stdout.setEncoding("utf8");
  backend.stderr.setEncoding("utf8");
  backend.stdout.on("data", handleStdout);
  backend.stderr.on("data", (chunk) => {
    const text = chunk.trim();
    if (text) {
      process.stderr.write(`[project-index-smoke][rust] ${text}\n`);
    }
  });
  backend.on("exit", (code, signal) => {
    const message = `backend exited before smoke completed (code=${code}, signal=${signal})`;
    bootRejecter(new Error(message));
    for (const [, request] of pending) {
      request.reject(new Error(message));
    }
    pending.clear();
  });

  await withTimeout(bootPromise, 120_000, "backend boot timed out");

  const build = await request("projectIndex.build", { rootPath: workspaceRoot });
  assert(build.remlFileCount === fileCount, `expected ${fileCount} Reml files, got ${build.remlFileCount}`);
  assert(build.symbolCount >= fileCount * 3, `expected at least ${fileCount * 3} symbols, got ${build.symbolCount}`);
  assert(
    build.moduleDependencies.length >= fileCount - 1,
    `expected at least ${fileCount - 1} module dependencies, got ${build.moduleDependencies.length}`,
  );

  const symbolSearch = await request("projectIndex.searchSymbols", {
    query: `run${fileCount - 1}`,
    maxResults: 5,
  });
  assert(symbolSearch.symbols.length > 0, "symbol search returned no results");
  assert(
    symbolSearch.symbols[0].name.startsWith(`run${fileCount - 1}`),
    "symbol search did not prioritize prefix matches for completion",
  );

  const sharedImportSearch = await request("projectIndex.searchSymbols", {
    query: "Shared",
    maxResults: 20,
  });
  const sharedImport = sharedImportSearch.symbols.find((symbol) =>
    symbol.name === "Shared" &&
    symbol.namespace === "import" &&
    symbol.qualifiedName === "large.shared"
  );
  assert(sharedImport, "import alias symbol was not available for add missing import");

  const references = await request("projectIndex.searchReferences", {
    rootPath: workspaceRoot,
    symbol: "SharedItem",
    maxResults: fileCount * 4,
  });
  assert(references.locations.length >= fileCount, "workspace references returned too few locations");

  const sharedImportReferences = await request("projectIndex.searchReferences", {
    rootPath: workspaceRoot,
    symbol: "Shared",
    maxResults: fileCount * 3,
    targetPath: "module_001.reml",
    targetLine: 1,
    targetCharacter: 20,
  });
  assert(
    sharedImportReferences.locations.length >= fileCount * 2,
    "import alias references did not include alias declarations and qualified usages",
  );
  assert(
    sharedImportReferences.locations.some((location) =>
      location.path === "module_001.reml" && location.range.start.line === 1
    ),
    "import alias references did not include the target import declaration",
  );
  assert(
    sharedImportReferences.locations.some((location) =>
      location.path === "module_001.reml" && location.range.start.line === 7
    ),
    "import alias references did not include the qualified usage",
  );

  await writeFile(
    join(workspaceRoot, "module_000.reml"),
    moduleContent(0, fileCount, true),
    "utf8",
  );

  const updatedContent = moduleContent(0, fileCount, true);
  const update = await request("projectIndex.updateFile", {
    rootPath: workspaceRoot,
    path: "module_000.reml",
    content: updatedContent,
  });
  assert(update.operation === "updateFile", "updateFile operation did not round-trip");
  assert(update.remlFileCount === fileCount, "updateFile changed file count unexpectedly");
  assert(update.symbolCount >= build.symbolCount + 1, "updateFile did not add a symbol");

  const addedSymbol = await request("projectIndex.searchSymbols", {
    query: "added_after_update",
    maxResults: 5,
  });
  assert(addedSymbol.symbols.length > 0, "updated symbol was not searchable");

  const remove = await request("projectIndex.removeFile", {
    rootPath: workspaceRoot,
    path: "module_000.reml",
  });
  assert(remove.operation === "removeFile", "removeFile operation did not round-trip");
  assert(remove.remlFileCount === fileCount - 1, "removeFile did not remove one Reml file");

  await request("projectIndex.updateFile", {
    rootPath: workspaceRoot,
    path: "module_000.reml",
    content: updatedContent,
  });

  const benchmark = await request("projectIndex.benchmarkIncremental", {
    rootPath: workspaceRoot,
    path: "module_000.reml",
    content: updatedContent,
    iterations,
  });
  assert(benchmark.iterations === Math.max(1, Math.min(iterations, 20)), "incremental benchmark iterations did not round-trip");
  assert(benchmark.updateDurationsMs.length === benchmark.iterations, "update duration sample count mismatch");
  assert(benchmark.removeDurationsMs.length === benchmark.iterations, "remove duration sample count mismatch");
  assert(benchmark.finalRemlFileCount === fileCount, "incremental benchmark did not restore Reml files");
  assert(benchmark.finalSymbolCount >= build.symbolCount + 1, "incremental benchmark did not restore updated symbols");
  assert(benchmark.finalDependencyCount >= fileCount - 1, "incremental benchmark lost dependency edges");

  console.log(
    [
      "project-index-smoke ok",
      `files=${benchmark.finalRemlFileCount}`,
      `symbols=${benchmark.finalSymbolCount}`,
      `deps=${benchmark.finalDependencyCount}`,
      `updateAvg=${benchmark.avgUpdateMs.toFixed(1)}ms`,
      `removeAvg=${benchmark.avgRemoveMs.toFixed(1)}ms`,
      `updateSamples=${benchmark.updateDurationsMs.join(",")}ms`,
      `removeSamples=${benchmark.removeDurationsMs.join(",")}ms`,
    ].join(" "),
  );
} finally {
  if (backend && !backend.killed) {
    backend.kill();
  }
  await rm(workspaceRoot, { recursive: true, force: true });
}

function handleStdout(chunk) {
  stdoutBuffer += chunk;
  let newlineIndex = stdoutBuffer.indexOf("\n");
  while (newlineIndex >= 0) {
    const line = stdoutBuffer.slice(0, newlineIndex).trim();
    stdoutBuffer = stdoutBuffer.slice(newlineIndex + 1);
    if (line) {
      handleLine(line);
    }
    newlineIndex = stdoutBuffer.indexOf("\n");
  }
}

function handleLine(line) {
  let message;
  try {
    message = JSON.parse(line);
  } catch (error) {
    throw new Error(`failed to parse backend line: ${line}\n${error}`);
  }

  if (message.id === "boot") {
    if (message.ok) {
      bootResolver(message.result);
    } else {
      bootRejecter(new Error(message.error ?? "backend boot failed"));
    }
    return;
  }

  const request = pending.get(message.id);
  if (!request) {
    return;
  }
  pending.delete(message.id);
  if (message.ok) {
    request.resolve(message.result);
    return;
  }
  request.reject(new Error(message.error ?? "backend request failed"));
}

function request(method, params = {}) {
  const id = `smoke-${nextId++}`;
  const payload = `${JSON.stringify({ id, method, params })}\n`;
  const response = new Promise((resolveRequest, rejectRequest) => {
    pending.set(id, { resolve: resolveRequest, reject: rejectRequest });
  });
  backend.stdin.write(payload);
  return withTimeout(response, 120_000, `${method} timed out`);
}

function withTimeout(promise, timeoutMs, message) {
  let timeout;
  const timeoutPromise = new Promise((_, reject) => {
    timeout = setTimeout(() => reject(new Error(message)), timeoutMs);
  });
  return Promise.race([promise, timeoutPromise]).finally(() => clearTimeout(timeout));
}

async function createWorkspace(root, count) {
  await mkdir(root, { recursive: true });
  for (let index = 0; index < count; index += 1) {
    await writeFile(join(root, `module_${index.toString().padStart(3, "0")}.reml`), moduleContent(index, count), "utf8");
  }
}

function moduleContent(index, count, includeExtraSymbol = false) {
  const previous = index > 0 ? `use large.module${index - 1} as Prev\n` : "";
  const nextName = index + 1 < count ? `Next${index + 1}` : "Last";
  const extra = includeExtraSymbol ? "\nfn added_after_update() -> SharedItem {\n  Value\n}\n" : "";
  return [
    `module large.module${index}`,
    "use large.shared as Shared",
    previous.trimEnd(),
    "",
    "type SharedItem = Value",
    `type ${nextName} = Done`,
    `fn run${index}(input: SharedItem) -> SharedItem {`,
    "  Shared.value",
    "  input",
    "}",
    extra,
  ].filter((line) => line !== undefined).join("\n");
}

function assert(condition, message) {
  if (!condition) {
    throw new Error(message);
  }
}
