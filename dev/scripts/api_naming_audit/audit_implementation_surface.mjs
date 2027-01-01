#!/usr/bin/env node

import fs from "node:fs";
import { inputRoots } from "../examples_audit/roots.mjs";
import path from "node:path";
import process from "node:process";
import { spawnSync } from "node:child_process";

const repositoryRoot = path.resolve(import.meta.dirname, "../../..");
const args = process.argv.slice(2);
const outputArg = args.indexOf("--output-dir");
const outputDir = path.resolve(
  repositoryRoot,
  outputArg >= 0 ? args[outputArg + 1] : "reports/api-naming-implementation-audit/20260721",
);
const check = args.includes("--check");
const sourceEpoch = Number(process.env.SOURCE_DATE_EPOCH || Math.floor(Date.now() / 1000));
const generatedAt = new Date(sourceEpoch * 1000).toISOString();
const runtimeDumpPath = path.join(outputDir, "runtime-registry-dump.json");

const relative = (file) => path.relative(repositoryRoot, file).split(path.sep).join("/");
const natural = (left, right) => left.localeCompare(right, "en", { numeric: true });
const lineAt = (source, index) => source.slice(0, index).split(/\r?\n/).length;

function walk(root, predicate = () => true) {
  if (!fs.existsSync(root)) return [];
  const result = [];
  const excludedDirectories = new Set([".git", "target", "node_modules", "dist", "build"]);
  for (const entry of fs.readdirSync(root, { withFileTypes: true })) {
    const full = path.join(root, entry.name);
    if (entry.isDirectory() && !excludedDirectories.has(entry.name)) {
      result.push(...walk(full, predicate));
    }
    else if (predicate(full)) result.push(full);
  }
  return result.sort(natural);
}

function read(file) {
  return fs.readFileSync(file, "utf8");
}

function writeJson(file, value) {
  fs.writeFileSync(file, `${JSON.stringify(value, null, 2)}\n`);
}

function writeJsonl(file, values) {
  fs.writeFileSync(file, values.map((value) => JSON.stringify(value)).join("\n") + "\n");
}

function parseCompat(source, file) {
  const armPattern = /^\s*"([^"]+)"\s*=>\s*&\[(.*?)\],?\s*$/gms;
  return [...source.matchAll(armPattern)].map((match) => ({
    canonical: match[1],
    index: match.index,
    bodyStart: match.index + match[0].length,
    line: lineAt(source, match.index),
    aliases: [...match[2].matchAll(/"([^"]+)"/g)].map((item) => item[1]),
    file: relative(file),
  }));
}

function firstQuotedOccurrence(name, files) {
  const needle = `"${name}"`;
  for (const file of files) {
    const source = read(file);
    const index = source.indexOf(needle);
    if (index >= 0) return { file: relative(file), line: lineAt(source, index) };
  }
  return null;
}

function ownerFunctionAt(source, index) {
  const before = source.slice(0, index);
  const functions = [...before.matchAll(/\bfn\s+([a-zA-Z0-9_]+)\s*\(/g)];
  return functions.at(-1)?.[1] ?? null;
}

function extractStaticRegistrations(files) {
  const records = [];
  const pattern = /registry\.(register|register_poly|register_canonical)\(\s*"([^"]+)"/g;
  for (const file of files) {
    const source = read(file);
    for (const match of source.matchAll(pattern)) {
      records.push({
        name: match[2],
        registerKind: match[1],
        file: relative(file),
        line: lineAt(source, match.index),
        ownerFunction: ownerFunctionAt(source, match.index),
      });
    }
  }
  return records;
}

function extractSharedContractRegistrations(files) {
  const records = [];
  const pattern = /canonical_member:\s*"([^"]+)"/g;
  for (const file of files) {
    const source = read(file);
    for (const match of source.matchAll(pattern)) {
      records.push({
        name: match[1],
        registerKind: "shared_contract",
        file: relative(file),
        line: lineAt(source, match.index),
        ownerFunction: "shared_contract",
      });
    }
  }
  return records;
}

function memberCaseOk(name) {
  const leaf = name.split(/[.:]/).filter(Boolean).at(-1) ?? name;
  if (/^[A-Z][A-Za-z0-9]*$/.test(leaf)) return true;
  return /^[a-z][a-z0-9]*(?:_[a-z0-9]+)*$/.test(leaf);
}

// 標準ライブラリの層。base.* も公開する名前として扱う。
function isLibraryName(name) {
  return /^(?:std|base)\./.test(name ?? "");
}

function namespaceKind(name) {
  if (isLibraryName(name)) return "std";
  if (/^(Core|Platform|Interop|Backend|Reml)\./.test(name)) return "legacy-root";
  if (/^[A-Z][A-Za-z0-9_]*(?:\.|::)/.test(name)) return "shallow-facade";
  if (/^[a-z][a-z0-9_]*$/.test(name)) return "bare";
  if (name.includes("__")) return "encoded-member";
  return "other";
}

const preludeAssociatedOwners = new Set(["Option", "Result", "Box"]);
const preludeBareNames = new Set(["println", "parse_int"]);

function familyFor(name, stdAliases = []) {
  const candidate = isLibraryName(name) ? name : (stdAliases[0] ?? name);
  const parts = candidate.split(".");
  if (parts[0] === "std" || parts[0] === "base") return parts.slice(0, Math.min(3, parts.length)).join(".");
  return parts[0] || "unknown";
}

const specOwnerByRoot = [
  ["base.intrinsics", "libraries/base/intrinsics/reference.md"],
  ["std.errors", "libraries/std/errors/reference.md"],
  ["std.collections", "libraries/std/collections/reference.md"],
  ["std.text", "libraries/std/text/reference.md"],
  ["std.math", "libraries/std/math/reference.md"],
  ["std.time", "libraries/std/time/reference.md"],
  ["std.parse", "libraries/std/parse/reference.md"],
  ["std.io", "libraries/std/io/reference.md"],
  ["std.path", "libraries/std/path/reference.md"],
  ["std.net", "libraries/std/net/reference.md"],
  ["std.cli", "libraries/std/cli/reference.md"],
  ["std.os", "libraries/std/os/reference.md"],
  ["std.concurrency", "libraries/std/concurrency/reference.md"],
  ["std.encode", "libraries/std/encode/reference.md"],
  ["std.db", "libraries/std/db/reference.md"],
  ["std.c", "libraries/std/c/reference.md"],
  ["std.sys", "libraries/std/sys/reference.md"],
  ["std.platform", "libraries/std/platform/reference.md"],
  ["std.test", "libraries/std/test/reference.md"],
  ["std.log", "libraries/std/log/reference.md"],
  ["std.crypto", "libraries/std/crypto-identity/reference.md"],
  ["std.identity", "libraries/std/crypto-identity/reference.md"],
  ["std.random", "libraries/std/crypto-identity/reference.md"],
  ["std.resource", "libraries/std/internal.md"],
];

function specOwner(name, stdAliases) {
  const candidates = [name, ...stdAliases];
  for (const [root, file] of specOwnerByRoot) {
    if (candidates.some((candidate) => candidate === root || candidate.startsWith(`${root}.`))) {
      return fs.existsSync(path.join(repositoryRoot, file)) ? file : null;
    }
  }
  if (/^(Option|Result|Box)\./.test(name) || preludeBareNames.has(name)) {
    return "spec/values/values-and-types.md";
  }
  return null;
}

function classifyCanonical(name, aliases, publicCanonical = null) {
  const stdAliases = aliases.filter((alias) => isLibraryName(alias));
  const owner = name.split(/[.:]/)[0];
  const ns = namespaceKind(name);
  const caseOk = memberCaseOk(name);
  const spec = specOwner(name, stdAliases);
  if (isLibraryName(name)) {
    return {
      surfaceClass: "source-canonical",
      status: caseOk ? (spec ? "compliant" : "needs-spec-owner") : "implementation-drift",
      namespaceOk: true,
      memberCaseOk: caseOk,
      specOwner: spec,
      reason: caseOk ? (spec ? "std canonical owner" : "std root has no mapped spec owner") : "canonical member is not snake_case",
    };
  }
  if (preludeBareNames.has(name) || preludeAssociatedOwners.has(owner)) {
    return {
      surfaceClass: "prelude-builtin",
      status: "justified-exception",
      namespaceOk: true,
      memberCaseOk: caseOk,
      specOwner: spec,
      reason: "language prelude/builtin spelling",
    };
  }
  if (name.startsWith("Core.Async.")) {
    return {
      surfaceClass: "frontend-internal",
      status: "implementation-drift",
      namespaceOk: false,
      memberCaseOk: caseOk,
      specOwner: "libraries/std/concurrency/reference.md",
      reason: "legacy-root helper is inserted into the source-visible TypeEnv",
    };
  }
  if (name.includes("__")) {
    return {
      surfaceClass: "frontend-internal",
      status: "implementation-drift",
      namespaceOk: false,
      memberCaseOk: false,
      specOwner: spec,
      reason: "encoded dispatch key is inserted into the source-visible TypeEnv",
    };
  }
  if (publicCanonical && publicCanonical !== name) {
    if (!caseOk) {
      return {
        surfaceClass: "implementation-target",
        status: "implementation-drift",
        namespaceOk: false,
        memberCaseOk: false,
        specOwner: spec,
        reason: "implementation target uses a non-snake member spelling",
      };
    }
    if (/^[A-Z][A-Za-z0-9_]*\./.test(name)) {
      return {
        surfaceClass: "type-associated",
        status: "justified-exception",
        namespaceOk: true,
        memberCaseOk: true,
        specOwner: spec,
        reason: "std-owned type/facade member spelling after import or re-export",
      };
    }
    return {
      surfaceClass: "implementation-target",
      status: "implementation-drift",
      namespaceOk: false,
      memberCaseOk: caseOk,
      specOwner: spec,
      reason: "bare implementation target remains source-visible although std.* is public canonical",
    };
  }
  if (!caseOk) {
    return {
      surfaceClass: "source-canonical",
      status: "implementation-drift",
      namespaceOk: false,
      memberCaseOk: false,
      specOwner: spec,
      reason: "declared canonical uses non-snake member spelling",
    };
  }
  return {
    surfaceClass: ns === "legacy-root" ? "compat-alias" : "source-canonical",
    status: ns === "legacy-root" ? "implementation-drift" : "needs-spec-owner",
    namespaceOk: false,
    memberCaseOk: caseOk,
    specOwner: spec,
    reason: ns === "legacy-root" ? "legacy root is declared canonical" : "non-std public spelling has no explicit prelude/internal owner",
  };
}

function extractBackendNames(file, knownNames) {
  const source = read(file);
  const records = [];
  for (const match of source.matchAll(/"((?:\\.|[^"\\])*)"/g)) {
    const name = match[1];
    if (!knownNames.has(name) && !/^(std|Core|Platform|Interop|Backend|Parse|Lex|Data|Config|Time|IO|Text|Bytes|Unicode|Runtime|Diag|SysDiag|Audit|Async|List|Map|Set|Iter|Json|Process|Signal|Daemon|Generator)\./.test(name)) continue;
    records.push({ name, file: relative(file), line: lineAt(source, match.index) });
  }
  return records;
}

function extractDiagnosticReplacements(file) {
  const source = read(file);
  return [...source.matchAll(/replacement:\s*"([^"]+)"/g)].map((match) => ({
    name: match[1],
    file: relative(file),
    line: lineAt(source, match.index),
    status: /^(std\.|[A-Z][A-Za-z0-9_]*\s*\/)/.test(match[1]) ? "compliant" : /^(Core|Platform|Interop|Backend)\./.test(match[1]) ? "implementation-drift" : "needs-decision",
  }));
}

function extractExports(files) {
  const records = [];
  for (const file of files) {
    const source = read(file);
    if (file.endsWith(".rs")) {
      for (const match of source.matchAll(/pub\s+(?:unsafe\s+)?extern\s+"C"\s+fn\s+([A-Za-z0-9_]+)/g)) {
        records.push({ name: match[1], language: "rust-c-abi", file: relative(file), line: lineAt(source, match.index), surfaceClass: "runtime-abi", status: "internal-only" });
      }
    } else {
      for (const match of source.matchAll(/\b(reml_[A-Za-z0-9_]+)\s*\(/g)) {
        records.push({ name: match[1], language: "c-abi", file: relative(file), line: lineAt(source, match.index), surfaceClass: "runtime-abi", status: "internal-only" });
      }
    }
  }
  const unique = new Map();
  for (const record of records) unique.set(`${record.name}\u0000${record.file}\u0000${record.line}`, record);
  return [...unique.values()].sort((a, b) => natural(`${a.name}\u0000${a.file}`, `${b.name}\u0000${b.file}`));
}

if (args.includes("--refresh-registry")) {
  fs.mkdirSync(outputDir, { recursive: true });
  const stage = fs.mkdtempSync(path.join(outputDir, ".registry-"));
  const generated = path.join(stage, "runtime-registry-dump.json");
  try {
    const result = spawnSync("cargo", [
      "test", "--locked", "--manifest-path", "compiler/analysis/Cargo.toml",
      "--lib", "implementation_api_registry_inventory_dump",
    ], {
      cwd: repositoryRoot, stdio: "inherit",
      env: { ...process.env, REML_IMPL_API_AUDIT_OUT: generated },
    });
    if (result.error) throw result.error;
    if (result.status !== 0 || !fs.existsSync(generated)) {
      throw new Error("意味解析の API 登録一覧を今回の検査で生成できませんでした");
    }
    fs.renameSync(generated, runtimeDumpPath);
  } finally {
    fs.rmSync(stage, { recursive: true, force: true });
  }
}

if (!fs.existsSync(runtimeDumpPath)) {
  console.error(`runtime registry dump is missing: ${relative(runtimeDumpPath)}`);
  process.exit(2);
}

fs.mkdirSync(outputDir, { recursive: true });
const runtimeDump = JSON.parse(read(runtimeDumpPath));
const valuesDir = path.join(repositoryRoot, "compiler/analysis/src/typeck/driver/stdlib_surface/values");
const valueFiles = [path.join(repositoryRoot, "compiler/analysis/src/typeck/driver/stdlib_surface/values.rs"), ...walk(valuesDir, (file) => file.endsWith(".rs"))];
const compatFile = path.join(valuesDir, "compat.rs");
// Phase 7 では互換 registry 自体を物理削除する。監査はファイル不在を
// 「互換 alias 0件」という正常な終端状態として扱う。
const compatEntries = fs.existsSync(compatFile) ? parseCompat(read(compatFile), compatFile) : [];
const aliasToCanonical = new Map();
const aliasesByCanonical = new Map();
for (const entry of compatEntries) {
  aliasesByCanonical.set(entry.canonical, entry.aliases);
  for (const alias of entry.aliases) {
    if (!aliasToCanonical.has(alias)) aliasToCanonical.set(alias, entry.canonical);
  }
}

const publicCanonicalByTarget = new Map();
for (const entry of compatEntries) {
  const publicCanonical = isLibraryName(entry.canonical)
    ? entry.canonical
    : entry.aliases.find((alias) => isLibraryName(alias) && specOwner(alias, []) !== null) ?? null;
  publicCanonicalByTarget.set(entry.canonical, publicCanonical);
}

const sharedContractFiles = walk(
  path.join(repositoryRoot, "compiler/contracts/src"),
  (file) => file.endsWith(".rs"),
);
const driverFile = path.join(repositoryRoot, "compiler/analysis/src/typeck/driver.rs");
const ownershipFiles = [...valueFiles.filter((file) => file !== compatFile), driverFile];
const directlyExtractedRegistrations = [
  ...extractStaticRegistrations(valueFiles.filter((file) => file !== compatFile)),
  ...extractSharedContractRegistrations(sharedContractFiles),
];
const runtimeValues = [...runtimeDump.values].sort(natural);
const runtimeValueSurfaces = new Map((runtimeDump.valueSurfaces ?? []).map((entry) => [entry.name, entry]));
const runtimeTypeSurfaces = new Map((runtimeDump.typeSurfaces ?? []).map((entry) => [entry.name, entry]));
const runtimeConstructorSurfaces = new Map((runtimeDump.constructorSurfaces ?? []).map((entry) => [entry.name, entry]));
const runtimeValueSet = new Set(runtimeValues);
const canonicalRuntimeValues = runtimeValues.filter((name) => !aliasToCanonical.has(name));
const directlyExtractedNames = new Set(
  directlyExtractedRegistrations.map((record) => record.name),
);
// helper / array / loop 経由の登録は literal register call として現れない。
// runtime dump の canonical 集合との積を取り、literal の実在位置を owner
// evidence とする。文字列があるだけの API を新規登録扱いにしないため、dump に
// 存在する canonical value だけを対象にする。
const dumpAssistedRegistrations = canonicalRuntimeValues.flatMap((name) => {
  if (directlyExtractedNames.has(name)) return [];
  const occurrence = firstQuotedOccurrence(name, ownershipFiles);
  if (!occurrence) return [];
  const source = read(path.join(repositoryRoot, occurrence.file));
  const index = source.indexOf(`"${name}"`);
  return [{
    name,
    registerKind: "runtime_dump_assisted_literal",
    file: occurrence.file,
    line: occurrence.line,
    ownerFunction: index >= 0 ? ownerFunctionAt(source, index) : null,
  }];
});
const staticRegistrations = [
  ...directlyExtractedRegistrations,
  ...dumpAssistedRegistrations,
];
const staticByName = new Map(staticRegistrations.map((record) => [record.name, record]));
const records = [];
let occurrenceSequence = 1;

for (const name of runtimeValues) {
  const aliasTarget = aliasToCanonical.get(name) ?? null;
  const aliases = aliasTarget ? [] : (aliasesByCanonical.get(name) ?? []);
  const implementationTarget = aliasTarget ?? name;
  const declaredSurface = runtimeValueSurfaces.get(name) ?? null;
  const publicCanonical = declaredSurface?.canonicalName ?? publicCanonicalByTarget.get(implementationTarget) ?? (isLibraryName(name) ? name : null);
  const staticRecord = staticByName.get(name) ?? firstQuotedOccurrence(name, valueFiles.filter((file) => file !== compatFile));
  const isPublicCanonical = publicCanonical === name;
  let classification = isPublicCanonical ? {
    surfaceClass: "source-canonical",
    status: memberCaseOk(name) && specOwner(name, []) ? "compliant" : "needs-spec-owner",
    namespaceOk: true,
    memberCaseOk: memberCaseOk(name),
    specOwner: specOwner(name, []),
    reason: "spec-owned std.* public canonical routed through the frontend registry",
  } : aliasTarget ? {
    surfaceClass: "compat-alias",
    status: "compatibility-only",
    namespaceOk: false,
    memberCaseOk: memberCaseOk(name),
    specOwner: specOwner(aliasTarget, []),
    reason: "compat.rs alias with a finite target",
  } : classifyCanonical(name, aliases, publicCanonical);
  if (declaredSurface?.role === "prelude_builtin") {
    classification = {
      surfaceClass: "prelude-builtin",
      status: "justified-exception",
      namespaceOk: true,
      memberCaseOk: memberCaseOk(name),
      specOwner: "spec/values/values-and-types.md",
      reason: "language prelude/builtin spelling declared by registry metadata",
    };
  } else if (
    declaredSurface?.role === "compat_alias"
    || declaredSurface?.role === "compatibility_alias"
    || declaredSurface?.visibility === "compatibility"
  ) {
    classification = {
      surfaceClass: "compat-alias",
      status: "compatibility-only",
      namespaceOk: false,
      memberCaseOk: memberCaseOk(name),
      specOwner: publicCanonical ? specOwner(publicCanonical, []) : null,
      reason: "registry metadata restricts the spelling to finite compatibility use",
    };
  } else if (declaredSurface?.visibility === "internal") {
    classification = {
      surfaceClass: "frontend-internal",
      status: "internal-only",
      namespaceOk: true,
      memberCaseOk: memberCaseOk(name),
      specOwner: publicCanonical ? specOwner(publicCanonical, []) : null,
      reason: "source lookup rejects registry metadata marked internal",
    };
  } else if (declaredSurface?.visibility === "imported" && publicCanonical) {
    classification = {
      surfaceClass: "type-associated",
      status: "justified-exception",
      namespaceOk: true,
      memberCaseOk: memberCaseOk(name),
      specOwner: specOwner(publicCanonical, []),
      reason: "source lookup permits this short spelling only after owner import",
    };
  }
  records.push({
    id: `IMPL-API-OCC-${String(occurrenceSequence++).padStart(6, "0")}`,
    observedName: name,
    role: declaredSurface?.role?.replaceAll("_", "-") ?? (isPublicCanonical ? "canonical-public" : aliasTarget ? "alias" : publicCanonical ? "implementation-target" : "declared-canonical"),
    surfaceClass: classification.surfaceClass,
    kind: "value",
    layer: "frontend-registry",
    file: staticRecord?.file ?? "compiler/analysis/src/typeck/driver.rs",
    line: staticRecord?.line ?? 4240,
    ownerFunction: staticRecord?.ownerFunction ?? "register_prelude_value_bindings/runtime-dump",
    declaredTarget: aliasTarget,
    resolvedTarget: publicCanonical ?? aliasTarget,
    specOwner: classification.specOwner,
    style: { namespaceOk: classification.namespaceOk, memberCaseOk: classification.memberCaseOk },
    family: familyFor(publicCanonical ?? aliasTarget ?? name, aliases),
    status: classification.status,
    reason: classification.reason,
    declaredVisibility: declaredSurface?.visibility ?? null,
    ownerNamespace: declaredSurface?.ownerNamespace ?? null,
    metadataCanonicalName: declaredSurface?.canonicalName ?? null,
  });
}

// std.* の修飾部分はモジュール名、型と構築子は大文字始まり。
// C と同一の綴りを使う型は、interop 契約に宣言されたものに限る。
const cTypeNames = new Set(
  JSON.parse(read(path.join(repositoryRoot, "compiler/contracts/data/stdlib/v3/families/interop.json")))
    .contract.surfaces.filter((surface) => surface.category === "type" &&
      surface.canonicalPath.startsWith("std.c.types.")).map((surface) => surface.canonicalPath),
);
for (const [kind, names] of [["type", runtimeDump.types], ["constructor", runtimeDump.constructors]]) {
  for (const name of [...names].sort(natural)) {
    const source = firstQuotedOccurrence(name, [path.join(repositoryRoot, "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs")]);
    const declaredSurface = kind === "type" ? runtimeTypeSurfaces.get(name) : runtimeConstructorSurfaces.get(name);
    const qualified = isLibraryName(name);
    const owner = qualified ? specOwner(name, []) : "spec/values/values-and-types.md";
    const typeSpellingOk = qualified
      ? (kind === "type" && cTypeNames.has(name)) ||
        /^(?:std|base)(?:\.[a-z][a-z0-9]*(?:_[a-z0-9]+)*)+\.[A-Z][A-Za-z0-9_]*(?:(?:\.|::)[A-Z][A-Za-z0-9_]*)*$/.test(name)
      : name.split(/::|\./).every((part) => /^[A-Z][A-Za-z0-9_]*$/.test(part));
    records.push({
      id: `IMPL-API-OCC-${String(occurrenceSequence++).padStart(6, "0")}`,
      observedName: name,
      role: "declared-canonical",
      surfaceClass: "prelude-builtin",
      kind,
      layer: "frontend-type-registry",
      file: source?.file ?? "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs",
      line: source?.line ?? 1,
      ownerFunction: "apply_prelude_types",
      declaredTarget: null,
      resolvedTarget: null,
      specOwner: owner,
      style: { namespaceOk: true, memberCaseOk: typeSpellingOk },
      family: qualified ? familyFor(name) : "prelude.types",
      // 型宣言の綴りは値の canonical-public 規則とは別に判定する。
      status: !typeSpellingOk ? "implementation-drift" : !owner ? "needs-spec-owner" : "justified-exception",
      reason: qualified ? "標準ライブラリの修飾型名・構築子名" : "prelude type/constructor inventory",
      declaredVisibility: declaredSurface?.visibility ?? null,
      ownerNamespace: declaredSurface?.ownerNamespace ?? null,
      metadataCanonicalName: declaredSurface?.canonicalName ?? null,
    });
  }
}

const canonicalSet = new Set(canonicalRuntimeValues);
const aliasChains = [];
const aliasMultiTargets = [];
const seenTargets = new Map();
for (const entry of compatEntries) {
  for (const alias of entry.aliases) {
    if (canonicalSet.has(alias)) aliasChains.push({ alias, target: entry.canonical });
    const prior = seenTargets.get(alias);
    if (prior && prior !== entry.canonical) aliasMultiTargets.push({ alias, targets: [prior, entry.canonical] });
    seenTargets.set(alias, entry.canonical);
  }
}
const compatOrphans = compatEntries.filter((entry) => !runtimeValueSet.has(entry.canonical));
const missingRuntimeAliases = compatEntries.flatMap((entry) => entry.aliases.filter((alias) => !runtimeValueSet.has(alias)).map((alias) => ({ canonical: entry.canonical, alias })));

const backendFile = path.join(repositoryRoot, "compiler/backend/llvm/src/codegen.rs");
// 分割先の本番loweringも走査し、試験fixtureの名前はrouteに混入させない。
const backendFiles = [
  backendFile,
  ...walk(path.join(repositoryRoot, "compiler/backend/llvm/src/codegen"),
    (file) => file.endsWith(".rs")
      && !file.endsWith("_tests.rs")
      && !file.split(path.sep).includes("tests")),
];
const knownNames = new Set([...runtimeValues, ...canonicalSet, ...aliasToCanonical.keys()]);
const backendNames = backendFiles.flatMap((file) => extractBackendNames(file, knownNames));
const backendNameSet = new Set(backendNames.map((record) => record.name));
const legacyOnlyRoutes = [];
const backendRouteTargets = runtimeValues.filter((name) => {
  const surface = runtimeValueSurfaces.get(name);
  return surface?.role === "implementation_target" && surface.canonicalName;
});
for (const canonical of backendRouteTargets) {
  const publicCanonical = runtimeValueSurfaces.get(canonical)?.canonicalName
    ?? publicCanonicalByTarget.get(canonical)
    ?? null;
  if (publicCanonical && backendNameSet.has(publicCanonical)) continue;
  const aliases = aliasesByCanonical.get(canonical) ?? [];
  const routedAliases = aliases.filter((alias) => alias !== publicCanonical && backendNameSet.has(alias));
  if (backendNameSet.has(canonical)) routedAliases.unshift(canonical);
  if (routedAliases.length > 0) legacyOnlyRoutes.push({ canonical: publicCanonical, implementationTarget: canonical, routedAliases: [...new Set(routedAliases)] });
}

const diagnosticFile = path.join(repositoryRoot, "compiler/frontend/src/bin/reml_frontend.rs");
// CLI のprivate担当を含め、移動した診断本体を引き続き検査する。
const diagnosticFiles = [
  diagnosticFile,
  ...walk(path.join(repositoryRoot, "compiler/frontend/src/bin/reml_frontend"),
    (file) => file.endsWith(".rs") && !file.endsWith("_tests.rs")),
];
const diagnosticReplacements = diagnosticFiles.flatMap(extractDiagnosticReplacements);
const runtimeFiles = [
  ...walk(path.join(repositoryRoot, "runtime/src"), (file) => file.endsWith(".rs")),
  ...walk(path.join(repositoryRoot, "runtime/native"), (file) => /\.(?:c|h)$/.test(file)),
  ...walk(path.join(repositoryRoot, "runtime/ffi"), (file) => /\.(?:rs|c|h)$/.test(file)),
];
const exports = extractExports(runtimeFiles);
const exportsByDecodedName = new Map();
for (const record of exports) {
  const decoded = record.name.replaceAll("_u002E", ".");
  const values = exportsByDecodedName.get(decoded) ?? [];
  values.push(record.name);
  exportsByDecodedName.set(decoded, values);
}

const routeRecords = backendRouteTargets.map((canonical, index) => {
  const aliases = aliasesByCanonical.get(canonical) ?? [];
  const publicCanonical = runtimeValueSurfaces.get(canonical)?.canonicalName
    ?? publicCanonicalByTarget.get(canonical)
    ?? null;
  const backendMatches = [canonical, ...aliases].filter((name) => backendNameSet.has(name));
  const runtimeSymbols = [...new Set([canonical, ...aliases].flatMap((name) => exportsByDecodedName.get(name) ?? []))].sort(natural);
  const classification = classifyCanonical(publicCanonical ?? canonical, aliases, publicCanonical);
  return {
    id: `IMPL-API-ROUTE-${String(index + 1).padStart(6, "0")}`,
    canonicalName: publicCanonical,
    implementationTarget: canonical,
    specOwner: classification.specOwner,
    frontendRegistry: publicCanonical ? [publicCanonical] : [],
    frontendAliases: aliases.filter((alias) => alias !== publicCanonical),
    mirNames: publicCanonical ? [publicCanonical] : [canonical],
    backendBranches: backendMatches,
    runtimeSymbols,
    tests: [],
    routeStatus: backendMatches.length > 0 ? "name-routed" : runtimeSymbols.length > 0 ? "runtime-export-routed" : "generic-call-or-frontend-only",
    routeReason: backendMatches.length > 0
      ? "a name-specific backend branch was observed"
      : runtimeSymbols.length > 0
        ? "an exact decoded runtime export was observed"
        : "no name-specific branch/export was observed; ordinary calls use the generic call path or are frontend-only",
  };
});

const staticRuntimeDiff = canonicalRuntimeValues
  .filter((name) => !staticByName.has(name))
  .map((name) => {
    const occurrence = firstQuotedOccurrence(name, ownershipFiles);
    return {
      name,
      publicCanonical: publicCanonicalByTarget.get(name) ?? null,
      reason: occurrence ? "registered through helper/array/loop rather than a literal register* call" : "runtime-only registration; static owner unresolved",
      file: occurrence?.file ?? "compiler/analysis/src/typeck/driver.rs",
      line: occurrence?.line ?? 4240,
    };
  });

const sourceFiles = ["compiler", "runtime", "libraries/std", "tools", "dev"].flatMap((root) => walk(path.join(repositoryRoot, root), (file) => /\.(?:rs|c|h|mjs|js|ts|json)$/.test(file)));
const sourceInventory = sourceFiles.map((file) => ({ file: relative(file), bytes: fs.statSync(file).size }));
const statusCounts = {};
const classCounts = {};
const layerCounts = {};
const roleCounts = {};
const namespaceCounts = {};
for (const record of records) {
  statusCounts[record.status] = (statusCounts[record.status] ?? 0) + 1;
  classCounts[record.surfaceClass] = (classCounts[record.surfaceClass] ?? 0) + 1;
  layerCounts[record.layer] = (layerCounts[record.layer] ?? 0) + 1;
  roleCounts[record.role] = (roleCounts[record.role] ?? 0) + 1;
  const namespace = namespaceKind(record.observedName);
  namespaceCounts[namespace] = (namespaceCounts[namespace] ?? 0) + 1;
}

const candidates = records.filter((record) => ["needs-spec-owner", "implementation-drift", "routing-drift", "dead-or-orphan", "needs-decision"].includes(record.status));
const findingByReason = new Map([
  ["non-std public spelling has no explicit prelude/internal owner", "IMPL-NAMING-0002"],
  ["declared canonical uses non-snake member spelling", "IMPL-NAMING-0003"],
  ["implementation target uses a non-snake member spelling", "IMPL-NAMING-0003"],
  ["bare implementation target remains source-visible although std.* is public canonical", "IMPL-NAMING-0004"],
  ["legacy root is declared canonical", "IMPL-NAMING-0005"],
  ["legacy-root helper is inserted into the source-visible TypeEnv", "IMPL-NAMING-0005"],
  ["encoded dispatch key is inserted into the source-visible TypeEnv", "IMPL-NAMING-0006"],
]);
const familyOwnerFiles = new Map([
  ["std.parse", "libraries/std/parse/reference.md"],
  ["std.text", "libraries/std/text/reference.md"],
  ["std.math", "libraries/std/math/reference.md"],
  ["std.io", "libraries/std/io/reference.md"],
  ["std.path", "libraries/std/path/reference.md"],
  ["std.net", "libraries/std/net/reference.md"],
  ["std.cli", "libraries/std/cli/reference.md"],
  ["std.os", "libraries/std/os/reference.md"],
  ["std.concurrency", "libraries/std/concurrency/reference.md"],
  ["std.encode", "libraries/std/encode/reference.md"],
  ["std.db", "libraries/std/db/reference.md"],
  ["std.c", "libraries/std/c/reference.md"],
  ["std.sys", "libraries/std/sys/reference.md"],
  ["std.platform", "libraries/std/platform/reference.md"],
]);

function remediationFamily(record) {
  if (isLibraryName(record.family)) return record.family.split(".").slice(0, 2).join(".");
  const file = record.file ?? "";
  if (/parse|span/.test(file)) return "std.parse";
  if (/text|json/.test(file)) return "std.text";
  if (/math/.test(file) || /^(?:Core\.)?Numeric\./.test(record.observedName ?? "")) return "std.math";
  if (/\bio\b/.test(file)) return "std.io";
  if (/path/.test(file)) return "std.path";
  if (/net/.test(file)) return "std.net";
  if (/concurrency|Async|Task/.test(`${file}:${record.observedName ?? ""}`)) return "std.concurrency";
  if (/ffi|unsafe/.test(file)) return "std.c";
  if (/tools|Cli|Lsp/.test(`${file}:${record.observedName ?? ""}`)) return "std.test";
  return "std.os";
}

function remediationCanonicalCandidate(record, family) {
  if (isLibraryName(record.resolvedTarget)) return record.resolvedTarget;
  if (isLibraryName(record.observedName)) return record.observedName;
  const leaf = (record.observedName ?? "")
    .split(/[.:]/)
    .filter(Boolean)
    .at(-1)
    ?.replace(/([a-z0-9])([A-Z])/g, "$1_$2")
    .toLowerCase();
  return leaf ? `${family}.${leaf}` : `${family}.<owner-decision>`;
}
const reviewedCandidates = candidates.map((record) => {
  const findingId = findingByReason.get(record.reason) ?? null;
  return {
    id: record.id,
    observedName: record.observedName,
    reviewStatus: findingId ? "reviewed" : "unreviewed",
    disposition: record.status,
    findingId,
    specOwner: record.specOwner,
    rationale: record.reason,
    evidence: `${record.file}:${record.line}`,
  };
});

const ownerDecisions = records
  .filter((record) => record.layer === "frontend-registry" && ["implementation-target", "prelude-builtin"].includes(record.role))
  .map((record) => ({
    id: `OWNER-${record.id}`,
    observedName: record.observedName,
    canonicalName: record.metadataCanonicalName,
    ownerNamespace: record.ownerNamespace,
    visibility: record.declaredVisibility,
    disposition: record.role === "prelude-builtin"
      ? "language-prelude-or-builtin"
      : record.declaredVisibility === "internal"
        ? "internal-only"
        : isLibraryName(record.metadataCanonicalName)
          ? "retained-with-spec-owner"
          : "compatibility-only",
    specOwner: record.specOwner,
    rationale: record.reason,
    evidence: `${record.file}:${record.line}`,
  }));

const remediationRegistryItems = candidates.map((record) => {
  const family = remediationFamily(record);
  return {
    id: `WORK-${record.id}`,
    sourceId: record.id,
    findingId: findingByReason.get(record.reason),
    kind: "registry-candidate",
    observedName: record.observedName,
    family,
    owner: familyOwnerFiles.get(family),
    canonicalCandidate: remediationCanonicalCandidate(record, family),
    compatPolicy: record.status === "implementation-drift" ? "retain-as-deprecated-adapter-if-source-visible" : "adjudicate-before-publication",
    implementationFiles: [record.file],
    tests: ["canonical-positive", "compat-or-negative", "audit-check"],
    reopenRequired: false,
    status: "planned",
  };
});

const catalog = JSON.parse(read(path.join(repositoryRoot, "tests/examples/catalog.json")));
const exampleFiles = new Set(inputRoots(catalog).flatMap((root) =>
  walk(path.join(repositoryRoot, root), (file) => file.endsWith(".reml")),
));
const consumerFiles = [
  ...walk(path.join(repositoryRoot, "compiler"), (file) => /\/tests\/.*\.rs$/.test(file)),
  ...walk(path.join(repositoryRoot, "dev"), (file) => /(?:\/tests\/|\.test\.|\.spec\.).*\.(?:rs|ts|js)$/.test(file)),
  ...walk(path.join(repositoryRoot, "tools"), (file) => /(?:\/tests\/|\.test\.|\.spec\.).*\.(?:rs|ts|js)$/.test(file)),
  ...walk(path.join(repositoryRoot, "runtime"), (file) => /(?:\/tests\/|\.test\.|\.spec\.).*\.(?:rs|ts|js)$/.test(file)),
  ...walk(path.join(repositoryRoot, "libraries/std"), (file) => /(?:\/tests\/|\.test\.|\.spec\.).*\.(?:rs|ts|js)$/.test(file)),
  ...exampleFiles,
];
const consumerInventory = consumerFiles.map((file) => {
  const fileName = relative(file);
  const source = read(file);
  const sourceForApiUse = source
    .split(/\r?\n/)
    .filter((line) => !/^\s*(?:module\b|\/\/)/.test(line))
    .join("\n");
  const explicitCompat = /(?:compat|deprecated|legacy)/i.test(fileName)
    || /compat fixture|deprecated alias|legacy alias/i.test(source)
    || (fileName.startsWith("tests/examples/spec-gap-closure/")
      && /(?:^|\n)\s*use\s+(?:Core|Platform|Interop|Backend)\./m.test(source));
  const historical = ["tests/conformance/documents/", "tests/compatibility/documents/", "compiler/frontend/tests/regression/documents/"].some((prefix) => fileName.startsWith(prefix));
  const fixedPipeline = fileName.startsWith("tests/examples/runtime_smoke/");
  const testSupport = !exampleFiles.has(file);
  const legacyRootOccurrences = (sourceForApiUse.match(/(?<![A-Za-z0-9_.])(?:Core|Platform|Interop|Backend)\./g) ?? []).length;
  const stdOccurrences = (sourceForApiUse.match(/\bstd\./g) ?? []).length;
  return {
    file: fileName,
    category: historical ? "historical" : explicitCompat ? "compat" : testSupport ? "test-support" : fixedPipeline ? "fixed-pipeline" : "canonical-active",
    stdOccurrences,
    legacyRootOccurrences,
  };
}).sort((a, b) => natural(a.file, b.file));
const consumerCategoryCounts = {};
for (const record of consumerInventory) {
  consumerCategoryCounts[record.category] = (consumerCategoryCounts[record.category] ?? 0) + 1;
}
const activeLegacyConsumers = consumerInventory.filter((record) => ["canonical-active", "fixed-pipeline"].includes(record.category) && record.legacyRootOccurrences > 0);
const remediationRouteItems = legacyOnlyRoutes.map((record, index) => ({
  id: `WORK-ROUTE-${String(index + 1).padStart(6, "0")}`,
  findingId: "IMPL-NAMING-0008",
  kind: "backend-route",
  observedName: record.implementationTarget,
  family: isLibraryName(record.canonical) ? record.canonical.split(".").slice(0, 2).join(".") : "std.parse",
  owner: record.canonical?.startsWith("std.os") ? familyOwnerFiles.get("std.os") : familyOwnerFiles.get("std.parse"),
  canonicalCandidate: record.canonical ?? `std.parse.${record.implementationTarget.replace(/([a-z0-9])([A-Z])/g, "$1_$2").toLowerCase()}`,
  compatPolicy: "legacy branches converge on canonical builtin discriminator",
  implementationFiles: backendFiles.map(relative),
  tests: ["backend-route-unit", "canonical-fixed-pipeline"],
  reopenRequired: false,
  status: "planned",
}));
const remediationConsumerItems = activeLegacyConsumers.map((record, index) => ({
  id: `WORK-CONSUMER-${String(index + 1).padStart(6, "0")}`,
  findingId: "IMPL-NAMING-0009",
  kind: "active-consumer",
  observedName: null,
  family: "consumer-migration",
  owner: record.file.split("/").slice(0, 2).join("/"),
  canonicalCandidate: "corresponding Chapter 2 std.* path",
  compatPolicy: "migrate active use; preserve explicitly marked compat/historical cases",
  implementationFiles: [record.file],
  tests: [record.category === "fixed-pipeline" ? "fixed-pipeline" : "example-suite"],
  reopenRequired: false,
  status: "planned",
}));
const remediationWorklist = [...remediationRegistryItems, ...remediationRouteItems, ...remediationConsumerItems];
const routeStatusCounts = {};
for (const record of routeRecords) {
  routeStatusCounts[record.routeStatus] = (routeStatusCounts[record.routeStatus] ?? 0) + 1;
}
const staticRegistrationKinds = {};
for (const record of staticRegistrations) {
  staticRegistrationKinds[record.registerKind] =
    (staticRegistrationKinds[record.registerKind] ?? 0) + 1;
}
const summary = {
  generatedAt,
  sourceFiles: sourceInventory.length,
  runtimeValues: runtimeValues.length,
  runtimeTypes: runtimeDump.types.length,
  runtimeConstructors: runtimeDump.constructors.length,
  declaredCanonicals: canonicalRuntimeValues.length,
  publicCanonicals: records.filter((record) => record.role === "canonical-public").length,
  registeredAliases: records.filter((record) => record.role === "compat-alias").length,
  compatEntries: compatEntries.length,
  routeAliases: aliasToCanonical.size,
  compatAliases: records.filter((record) => record.role === "compat-alias").length,
  staticRegistrations: staticRegistrations.length,
  staticRuntimeUnresolved: canonicalRuntimeValues.filter((name) => !staticByName.has(name)).length,
  staticRegistrationKinds,
  records: records.length,
  candidates: candidates.length,
  aliasChains: aliasChains.length,
  aliasMultiTargets: aliasMultiTargets.length,
  compatOrphans: compatOrphans.length,
  missingRuntimeAliases: missingRuntimeAliases.length,
  backendNames: backendNames.length,
  legacyOnlyRoutes: legacyOnlyRoutes.length,
  diagnosticReplacements: diagnosticReplacements.length,
  diagnosticLegacyReplacements: diagnosticReplacements.filter((record) => record.status === "implementation-drift").length,
  exports: exports.length,
  consumers: consumerInventory.length,
  activeLegacyConsumers: activeLegacyConsumers.length,
  unreviewed: reviewedCandidates.filter((record) => record.reviewStatus !== "reviewed").length,
  unknownSurface: records.filter((record) => record.surfaceClass === "unknown").length,
  byStatus: statusCounts,
  bySurfaceClass: classCounts,
  byLayer: layerCounts,
  byRole: roleCounts,
  byNamespaceKind: namespaceCounts,
  consumerCategories: consumerCategoryCounts,
  routeStatuses: routeStatusCounts,
  snakeCaseMismatches: records.filter((record) => record.style.memberCaseOk === false).length,
  canonicalSnakeCaseMismatches: records.filter((record) => record.role === "canonical-public" && record.style.memberCaseOk === false).length,
  specOwned: records.filter((record) => record.specOwner !== null).length,
  specUnowned: records.filter((record) => record.specOwner === null).length,
  surfaceMetadataMissing: records.filter((record) => record.ownerNamespace === null || record.declaredVisibility === null).length,
  canonicalRoleMisclassified: records.filter((record) => record.status === "compliant" && isLibraryName(record.observedName) && record.role !== "canonical-public").length,
  forbiddenCanonicalNamespaces: records.filter((record) => record.role === "canonical-public" && record.observedName.startsWith("std.parse.lex.")).length,
};

writeJson(path.join(outputDir, "source-inventory.json"), { generatedAt, files: sourceInventory });
writeJsonl(path.join(outputDir, "registry-entries.jsonl"), records);
writeJsonl(path.join(outputDir, "name-routes.jsonl"), routeRecords);
writeJsonl(path.join(outputDir, "exports.jsonl"), exports);
writeJsonl(path.join(outputDir, "candidate-occurrences.jsonl"), candidates);
writeJson(path.join(outputDir, "compat-graph.json"), { generatedAt, entries: compatEntries, aliasChains, aliasMultiTargets, compatOrphans, missingRuntimeAliases });
// 補完callerと共有contract担当を参照する。rootのimportや試験文字列は根拠にしない。
const lspCompletionSource = read(path.join(repositoryRoot, "tools/lsp/src/server/completion.rs"));
const lspStandardApiSource = read(path.join(repositoryRoot, "tools/lsp/src/server/standard_api.rs"));
const sharedContractCompletion = lspCompletionSource.includes("build_std_math_completion_items(&prefix)")
  && lspStandardApiSource.includes("pub(super) fn build_std_math_completion_items")
  && lspStandardApiSource.includes("stdlib::v3::math_values_catalog_contract()");
writeJson(path.join(outputDir, "frontend-exposure.json"), {
  generatedAt,
  diagnosticReplacements,
  lsp: {
    completionSource: sharedContractCompletion
      ? "diagnostic expected alternatives + shared canonical contract"
      : "diagnostic expected alternatives",
    registryCompletion: sharedContractCompletion,
    contractFamilies: sharedContractCompletion ? ["std.math"] : [],
  },
});
writeJson(path.join(outputDir, "backend-routes.json"), { generatedAt, names: backendNames, legacyOnlyRoutes });
writeJson(path.join(outputDir, "static-registration-owners.json"), {
  generatedAt,
  method: "literal register calls + shared contracts + runtime-dump-assisted canonical literal intersection",
  entries: staticRegistrations,
});
writeJson(path.join(outputDir, "static-runtime-diff.json"), { generatedAt, entries: staticRuntimeDiff });
writeJson(path.join(outputDir, "consumer-inventory.json"), { generatedAt, files: consumerInventory, activeLegacyConsumers });
writeJson(path.join(outputDir, "extraction-summary.json"), summary);
writeJson(path.join(outputDir, "reviewed-candidates.json"), { generatedAt, candidates: reviewedCandidates });
writeJson(path.join(outputDir, "owner-decisions.json"), {
  generatedAt,
  summary: Object.fromEntries([...new Set(ownerDecisions.map((record) => record.disposition))].sort(natural).map((disposition) => [
    disposition,
    ownerDecisions.filter((record) => record.disposition === disposition).length,
  ])),
  decisions: ownerDecisions,
});
writeJson(path.join(outputDir, "remediation-worklist.json"), {
  generatedAt,
  summary: {
    registryCandidates: remediationRegistryItems.length,
    backendRoutes: remediationRouteItems.length,
    activeConsumers: remediationConsumerItems.length,
    total: remediationWorklist.length,
    unassigned: remediationWorklist.filter((item) => !item.findingId || !item.owner || !item.canonicalCandidate).length,
  },
  items: remediationWorklist,
});

console.log(JSON.stringify(summary, null, 2));

if (check) {
  const failures = [];
  if (summary.runtimeValues === 0) failures.push("runtime value inventory is empty");
  if (summary.records === 0) failures.push("registry record inventory is empty");
  if (summary.compatEntries !== 0) failures.push(`compatEntries=${summary.compatEntries}`);
  if (summary.registeredAliases !== 0) failures.push(`registeredAliases=${summary.registeredAliases}`);
  if (summary.routeAliases !== 0) failures.push(`routeAliases=${summary.routeAliases}`);
  if (summary.activeLegacyConsumers !== 0) failures.push(`activeLegacyConsumers=${summary.activeLegacyConsumers}`);
  if (summary.legacyOnlyRoutes !== 0) failures.push(`legacyOnlyRoutes=${summary.legacyOnlyRoutes}`);
  if (routeRecords.length !== backendRouteTargets.length) failures.push("route inventory does not cover every public implementation target");
  if (summary.unreviewed !== 0) failures.push(`unreviewed=${summary.unreviewed}`);
  if (summary.unknownSurface !== 0) failures.push(`unknownSurface=${summary.unknownSurface}`);
  if (summary.surfaceMetadataMissing !== 0) failures.push(`surfaceMetadataMissing=${summary.surfaceMetadataMissing}`);
  if (summary.canonicalRoleMisclassified !== 0) failures.push(`canonicalRoleMisclassified=${summary.canonicalRoleMisclassified}`);
  if (summary.forbiddenCanonicalNamespaces !== 0) failures.push(`forbiddenCanonicalNamespaces=${summary.forbiddenCanonicalNamespaces}`);
  if (summary.canonicalSnakeCaseMismatches !== 0) failures.push(`canonicalSnakeCaseMismatches=${summary.canonicalSnakeCaseMismatches}`);
  const missingRequired = records.filter((record) => !record.id || !record.observedName || !record.role || !record.surfaceClass || !record.kind || !record.layer || !record.file || !record.ownerFunction || !record.status);
  if (missingRequired.length > 0) failures.push(`records missing required fields=${missingRequired.length}`);
  if (failures.length > 0) {
    console.error("implementation API naming audit check failed");
    for (const failure of failures) console.error(`- ${failure}`);
    process.exit(1);
  }
}
