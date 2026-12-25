#!/usr/bin/env node

import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";

const repositoryRoot = path.resolve(import.meta.dirname, "../..");
const args = process.argv.slice(2);
const valueAfter = (flag, fallback = null) => {
  const index = args.indexOf(flag);
  return index >= 0 ? args[index + 1] : fallback;
};

const level = valueAfter("--level", args.includes("--self-test") ? "full" : null);
const mode = valueAfter("--mode", "preflight");
const sliceId = valueAfter("--slice-id");
const family = valueAfter("--family");
const evidencePath = valueAfter("--evidence");
const dryRun = args.includes("--dry-run");
const selfTest = args.includes("--self-test");
const generatedAt = new Date().toISOString();

const apiRoot = "libraries/std/api";
const toolsRoot = "dev/stdlib_api";
const logicalRoot = "compiler/contracts/data/stdlib/logical";
const paths = {
  canonical: `${logicalRoot}/canonical-logical-index.json`,
  compatibility: `${logicalRoot}/compatibility-catalog.json`,
  slices: `${logicalRoot}/resolved-function-slices.json`,
  summary: `${logicalRoot}/projection-summary.json`,
  runtime: `${logicalRoot}/products/runtime-profile.json`,
  official: `${logicalRoot}/products/official-package.json`,
  internal: `${logicalRoot}/products/internal.json`,
  releaseBaseline: `${apiRoot}/release-surface-baseline.json`,
  canonicalManifest: `${apiRoot}/canonical-api-manifest.json`,
};

function readJson(relativePath) {
  return JSON.parse(fs.readFileSync(path.join(repositoryRoot, relativePath), "utf8"));
}

function unique(values) {
  return new Set(values).size === values.length;
}

// 計画の時系列と中間段階の手順は旧計画側で検査する。こちらでは保守に必要な
// 完了時の条件と全入力を検査し、現行契約の検査は後続のコマンドで行う。
function validateMaintenance(maintenance, errors) {
  const work = maintenance.completed_work_packages ?? [];
  if (maintenance.status !== "complete" || maintenance.active_work_package !== null ||
      maintenance.destructive_migrations_authorized !== false || work.length !== 24 ||
      !unique(work) || !work.includes("P06-signature-type-closure") || work.at(-1) !== "P80-release-readiness") {
    errors.push("標準ライブラリの保守開始条件が不正です");
  }
  const inputDir = path.join(repositoryRoot, apiRoot);
  const inputs = fs.readdirSync(inputDir).filter((name) =>
    name !== "maintenance.json" && name !== "README.md" && /\.(json|csv|md)$/.test(name));
  const hashes = maintenance.inputHashes ?? {};
  if (Object.keys(hashes).length !== inputs.length) errors.push("保守用入力の一覧が一致しません");
  for (const name of inputs) {
    const bytes = fs.readFileSync(path.join(inputDir, name));
    if (createHash("sha256").update(bytes).digest("hex") !== hashes[name]) {
      errors.push(`保守用入力の内容が一致しません: ${name}`);
    }
  }
  const audit = readJson(`${apiRoot}/p80-release-readiness-checklist.json`);
  if (audit.status !== "PASS" || audit.counts?.openRisks !== 0 ||
      Object.values(audit.checks ?? {}).some((value) => value !== "passed")) {
    errors.push("P80 の完了判定が不正です");
  }
  const deferred = readJson(`${apiRoot}/p40-residual-cell-slices.json`).slices;
  if (deferred?.length !== audit.counts?.p40EvidenceBackedDeferredSlices ||
      !unique(deferred.map((slice) => slice.sliceId)) ||
      deferred.some((slice) => slice.state !== "deferred" || !slice.revisitTrigger?.trim())) {
    errors.push("保留中の項目または再開条件が欠落しています");
  }
}

function validateArguments(errors) {
  if (!new Set(["slice", "family", "full"]).has(level)) {
    errors.push("--level は slice / family / full のいずれかでなければならない");
  }
  if (!new Set(["preflight", "closure"]).has(mode)) {
    errors.push("--mode は preflight / closure のいずれかでなければならない");
  }
  if (level === "slice" && !sliceId) errors.push("slice gate には --slice-id が必要");
  if (level === "family" && !family) errors.push("family gate には --family が必要");
  if (level === "full" && (sliceId || family)) errors.push("full gate に scope selector は指定できない");
  if (mode === "closure" && !evidencePath) errors.push("closure mode には --evidence が必要");
}

function validateCatalogs(errors) {
  const canonical = readJson(paths.canonical);
  const compatibility = readJson(paths.compatibility);
  const slices = readJson(paths.slices);
  const summary = readJson(paths.summary);
  const runtime = readJson(paths.runtime);
  const official = readJson(paths.official);
  const internal = readJson(paths.internal);
  const releaseBaseline = readJson(paths.releaseBaseline);
  const canonicalManifest = readJson(paths.canonicalManifest);
  const expected = releaseBaseline.counts ?? {};
  const entries = canonical.entries ?? [];
  const functions = entries.filter((entry) => entry.kind === "function");

  if (releaseBaseline.schemaVersion !== "reml.stdlib-release-surface-baseline/1") errors.push("release surface baseline schemaが不正");
  const maintenance = readJson(`${apiRoot}/maintenance.json`);
  // P80 の完了後は過去の中間状態を受理せず、凍結した基準と比較する。
  if (releaseBaseline.status !== maintenance.release_surface_baseline_status ||
      releaseBaseline.frozenByWorkPackage !== "P06-signature-type-closure" ||
      releaseBaseline.amendedByWorkPackage !== "P50-function-drift") {
    errors.push("公開面の基準が P80 完了時の判定と一致しません");
  }
  validateMaintenance(maintenance, errors);
  if (entries.length !== expected.resolvedCanonicalLogicalCount || canonical.counts?.total !== expected.resolvedCanonicalLogicalCount) errors.push("正準論理API件数がrelease surface baselineと一致しない");
  if (functions.length !== expected.resolvedFunctionCount || canonical.counts?.functions !== expected.resolvedFunctionCount) errors.push("正準論理関数件数がrelease surface baselineと一致しない");
  if (canonical.counts?.types !== expected.resolvedTypeCount || canonical.counts?.constructors !== expected.resolvedConstructorCount) errors.push("型・constructor件数がrelease surface baselineと一致しない");
  if (!unique(entries.map((entry) => entry.apiId))) errors.push("正準論理API IDが重複している");
  if (!unique(entries.map((entry) => entry.canonicalName))) errors.push("正準論理名が重複している");

  const sliceApiIds = (slices.slices ?? []).flatMap((slice) => slice.apiIds ?? []);
  if (slices.sliceCount !== expected.resolvedFunctionSliceCount || slices.slices?.length !== expected.resolvedFunctionSliceCount) errors.push("解決済みfunction slice件数がrelease surface baselineと一致しない");
  if (slices.functionCount !== expected.resolvedFunctionCount || sliceApiIds.length !== expected.resolvedFunctionCount || !unique(sliceApiIds)) errors.push("function sliceがrelease surface baselineの正準関数を重複なく覆っていない");
  if ((slices.slices ?? []).some((slice) => slice.apiCount < 1 || slice.apiCount > 8 || slice.apiCount !== slice.apiIds?.length)) {
    errors.push("各function sliceは1〜8 APIで、apiCountとapiIdsが一致しなければならない");
  }
  const functionIds = new Set(functions.map((entry) => entry.apiId));
  if (sliceApiIds.some((apiId) => !functionIds.has(apiId))) errors.push("function sliceに正準関数以外のIDがある");

  const expectedSummary = {
    candidateDecisionCount: expected.candidateDecisionCount,
    resolvedCanonicalLogicalCount: expected.resolvedCanonicalLogicalCount,
    publicCanonicalLogicalCount: expected.publicCanonicalLogicalCount,
    internalLogicalCount: expected.internalLogicalCount,
    physicalSurfaceCount: expected.physicalSurfaceCount,
    compatibilityForwarderCandidates: expected.compatibilityForwarderCandidates,
    packageRelocations: expected.packageRelocations,
    spellingMigrations: expected.spellingMigrations,
  };
  for (const [key, expected] of Object.entries(expectedSummary)) {
    if (summary[key] !== expected) errors.push(`projection summary ${key} は ${expected} でなければならない`);
  }
  if (summary.status !== "PASS") errors.push("projection summaryがPASSではない");
  if (summary.logicalConstructors !== expected.resolvedConstructorCount || summary.physicalConstructorSurfaces !== expected.physicalConstructorSurfaceCount) {
    errors.push("logical/physical constructor件数がrelease surface baselineと一致しない");
  }
  if (runtime.count !== expected.runtimeProfileLogicalCount || runtime.unsupportedPolicy !== "stable-diagnostic-required" || runtime.publicProjectionAllowed !== true) {
    errors.push("runtime profileの件数またはunsupported policyが不正");
  }
  if (official.count !== expected.officialPackageLogicalCount || official.projectionTarget !== "official-package-registry" || official.publicProjectionAllowed !== true) {
    errors.push("official packageの件数またはpublic projection規則が不正");
  }
  if (internal.count !== expected.internalLogicalCount || internal.projectionTarget !== "no-public-projection" || internal.publicProjectionAllowed !== false) {
    errors.push("internal APIの件数またはpublic projection禁止規則が不正");
  }

  let scope;
  if (level === "slice") {
    let selected = null;
    let sliceCatalog = paths.slices;
    if (sliceId?.startsWith("P50-")) {
      const p50Catalog = `${apiRoot}/p50-residual-function-slices.json`;
      const p50Slices = readJson(p50Catalog);
      selected = p50Slices.slices?.find((slice) => slice.sliceId === sliceId);
      if (selected) sliceCatalog = p50Catalog;
      if (!selected) {
        const progressCatalog = `${apiRoot}/implementation-progress-overrides.json`;
        const completed = (readJson(progressCatalog).overrides ?? []).filter(
          (override) => override.scopeId === sliceId,
        );
        if (completed.length > 0) {
          selected = {
            sliceId,
            apiIds: completed.flatMap((override) => override.apiIds ?? []),
          };
          sliceCatalog = progressCatalog;
        }
      }
    }
    if (!selected) selected = slices.slices?.find((slice) => slice.sliceId === sliceId);
    if (!selected) {
      const dataDir = path.join(repositoryRoot, apiRoot);
      for (const filename of fs.readdirSync(dataDir).filter((name) => name.endsWith("-slices.json")).sort()) {
        const relativePath = `${apiRoot}/${filename}`;
        const candidateCatalog = readJson(relativePath);
        const candidate = candidateCatalog.slices?.find((slice) => slice.sliceId === sliceId);
        if (candidate) {
          selected = candidate;
          sliceCatalog = relativePath;
          break;
        }
      }
    }
    if (!selected) errors.push(`未知のslice: ${sliceId}`);
    const selectedApiIds = selected?.apiIds
      ?? selected?.typeApiIds
      ?? selected?.targets?.map((target) => target.canonicalApiId)
      ?? [];
    const manifestById = new Map((canonicalManifest.entries ?? []).map((entry) => [entry.api_id, entry]));
    const compatibilityTargetBySourceId = new Map(
      (compatibility.entries ?? [])
        .filter((entry) => entry.sourceApiId && entry.targetApiId)
        .map((entry) => [entry.sourceApiId, entry.targetApiId]),
    );
    const logicalIds = new Set(entries.map((entry) => entry.apiId));
    const logicalNames = new Set(entries.map((entry) => entry.canonicalName));
    const resolvesToLogicalIdentity = (apiId) => {
      if (logicalIds.has(apiId)) return true;
      if (logicalIds.has(compatibilityTargetBySourceId.get(apiId))) return true;
      const manifestEntry = manifestById.get(apiId);
      const aliasPrefix = "alias-of:";
      const effectContract = manifestEntry?.effect_contract;
      return typeof effectContract === "string" &&
        effectContract.startsWith(aliasPrefix) &&
        logicalNames.has(effectContract.slice(aliasPrefix.length));
    };
    if (selected && (selectedApiIds.length === 0 || selectedApiIds.some((apiId) => !resolvesToLogicalIdentity(apiId)))) {
      errors.push(`slice ${sliceId} に未知または空のAPI集合がある`);
    }
    scope = selected ? {
      id: sliceId,
      apiCount: selectedApiIds.length,
      apiIds: selectedApiIds,
      family: selected.family ?? entries.find((entry) => entry.apiId === selectedApiIds[0])?.family ?? null,
      catalog: sliceCatalog,
    } : null;
  } else if (level === "family") {
    const selected = entries.filter((entry) => entry.family === family);
    if (selected.length === 0) errors.push(`未知または空のfamily: ${family}`);
    scope = { id: family, apiCount: selected.length, apiIds: selected.map((entry) => entry.apiId), family };
  } else {
    scope = { id: "all", apiCount: entries.length, apiIds: entries.map((entry) => entry.apiId), family: null };
  }
  return scope;
}

function validateEvidence(scope, errors) {
  if (mode !== "closure" || !evidencePath) return { commands: [], document: null };
  const resolved = path.resolve(repositoryRoot, evidencePath);
  if (!resolved.startsWith(`${repositoryRoot}${path.sep}`)) {
    errors.push("evidenceはrepository内になければならない");
    return { commands: [], document: null };
  }
  let evidence;
  try {
    evidence = JSON.parse(fs.readFileSync(resolved, "utf8"));
  } catch (error) {
    errors.push(`evidenceを読めない: ${error.message}`);
    return { commands: [], document: null };
  }
  if (evidence.schemaVersion !== "reml.stdlib-api-gate-evidence/2") errors.push("evidence schemaVersionが不正");
  if (evidence.level !== level || evidence.scopeId !== scope?.id) errors.push("evidenceのlevel/scopeIdがgate対象と一致しない");
  if (!Array.isArray(evidence.apiIds) || !scope || evidence.apiIds.length !== scope.apiIds.length || !unique(evidence.apiIds)) {
    errors.push("evidence apiIdsの件数または一意性が不正");
  } else if (evidence.apiIds.some((apiId) => !scope.apiIds.includes(apiId))) {
    errors.push("evidence apiIdsがgate対象と一致しない");
  }
  const owners = evidence.applicableOwners ?? {};
  const allowedStates = new Set(["required", "not-applicable", "not-audited"]);
  const mandatoryOwners = ["contract", "frontend", "test", "docs"];
  const maintenance = readJson(`${apiRoot}/maintenance.json`);
  if (maintenance.completed_work_packages?.includes("P06-signature-type-closure")) {
    mandatoryOwners.push("typeClosure");
  }
  for (const owner of mandatoryOwners) {
    if (owners[owner] !== "required") errors.push(`closure evidenceでは${owner} ownerをrequiredにする必要がある`);
  }
  for (const [owner, state] of Object.entries(owners)) {
    if (!allowedStates.has(state)) errors.push(`owner ${owner} のapplicabilityが不正`);
    if (state === "not-audited") errors.push(`closure evidenceに未監査owner ${owner} を残せない`);
  }
  const gateResults = evidence.gateResults ?? {};
  for (const gate of ["G0", "G1", "G2", "G3", "G4", "G5", "G7", "G8", "G9"]) {
    if (gateResults[gate] !== "passed") errors.push(`closure evidenceでは${gate}をpassedにする必要がある`);
  }
  for (const gate of ["G6", "G10", "G11"]) {
    if (!["passed", "not-applicable"].includes(gateResults[gate])) errors.push(`${gate}の判定が不足または不正`);
  }
  if (owners.typeClosure === "required" && gateResults.G10 !== "passed") errors.push("typeClosure requiredではG10をpassedにする必要がある");
  if (owners.aggregateOwnership === "required" && gateResults.G11 !== "passed") errors.push("aggregateOwnership requiredではG11をpassedにする必要がある");
  const sha256Pattern = /^[0-9a-f]{64}$/;
  const snapshot = evidence.sourceSnapshot ?? {};
  if (!/^\d{4}-\d{2}-\d{2}T/.test(snapshot.capturedAt ?? "") || !/^[0-9a-f]{40}$/.test(snapshot.repositoryHead ?? "") || typeof snapshot.dirtyWorktree !== "boolean") {
    errors.push("sourceSnapshotの日時、repository HEAD、dirty状態が不足または不正");
  }
  const inputHashes = Array.isArray(snapshot.inputHashes) ? snapshot.inputHashes : [];
  if (inputHashes.length === 0 || inputHashes.some((item) => !item.path || !sha256Pattern.test(item.sha256 ?? ""))) errors.push("sourceSnapshotに入力pathとSHA-256が必要");
  const environment = evidence.environment ?? {};
  if (![environment.os, environment.arch, environment.hostTarget].every((value) => typeof value === "string" && value.length > 0)
      || !environment.toolchains || Object.keys(environment.toolchains).length === 0
      || !Array.isArray(environment.profiles) || environment.profiles.length === 0) {
    errors.push("実行環境のOS、arch、target、toolchain、profileが不足している");
  }
  const artifacts = Array.isArray(evidence.artifacts) ? evidence.artifacts : [];
  if (artifacts.length === 0 || artifacts.some((item) => !item.path || !item.role || !sha256Pattern.test(item.sha256 ?? ""))) errors.push("成果物path、role、SHA-256が不足している");
  const checks = Array.isArray(evidence.checks) ? evidence.checks : [];
  if (!unique(checks.map((check) => check.id))) errors.push("evidence check IDが重複している");
  for (const owner of Object.keys(owners).filter((key) => owners[key] === "required")) {
    if (!checks.some((check) => check.owner === owner && check.required === true)) errors.push(`required owner ${owner} のcheckがない`);
  }
  for (const check of checks) {
    if (!check.id || !check.owner || !Array.isArray(check.command) || check.command.length === 0 || check.command.some((part) => typeof part !== "string" || part.length === 0)
        || check.expectedExitCode !== 0 || !Array.isArray(check.evidenceRefs) || check.evidenceRefs.length === 0) {
      errors.push("各evidence checkにはid、owner、command、expectedExitCode=0、evidenceRefsが必要");
    }
    if (["failure", "unsupported", "lifecycle"].includes(check.proves)
        && (!Array.isArray(check.assertions) || check.assertions.length === 0)) {
      errors.push(`check ${check.id} は${check.proves}を証明するassertionsが必要`);
    }
  }
  return { commands: checks.filter((check) => check.required).map((check) => check.command), document: evidence };
}

function baseCommands() {
  const common = [
    ["python3", `${toolsRoot}/generate_p70_stdlib_reference.py`, "--check"],
    ["python3", `${toolsRoot}/validate_owner_census.py`],
    ["python3", `${toolsRoot}/build_product_projection.py`, "--check"],
    ["python3", `${toolsRoot}/build_release_surface_baseline.py`, "--check"],
    ["python3", `${toolsRoot}/build_lifecycle_carrier_inventory.py`, "--check"],
    ["python3", `${toolsRoot}/build_referenced_type_closure_inventory.py`, "--check"],
    ["cargo", "run", "--manifest-path", "dev/xtask/Cargo.toml", "--", "stdlib-contract", "check"],
  ];
  if (level === "slice") {
    return [...common, ["cargo", "test", "--manifest-path", "compiler/contracts/Cargo.toml"]];
  }
  if (level === "family") {
    const frontendFamilyCommands = {
      parse: [
        ["cargo", "test", "--manifest-path", "compiler/frontend/Cargo.toml", "--test", "typeck_std_parse_bindings"],
        ["cargo", "test", "--manifest-path", "compiler/frontend/Cargo.toml", "--test", "standard_samples", "example_sources"],
      ],
    };
    const scopedFrontendCommands = frontendFamilyCommands[family] ?? [
      ["cargo", "test", "--manifest-path", "compiler/frontend/Cargo.toml", "--test", "typeck_std_api_id"],
      ["cargo", "test", "--manifest-path", "compiler/frontend/Cargo.toml", "--test", "manifest_integration"],
    ];
    return [
      ...common,
      ["cargo", "test", "--manifest-path", "compiler/contracts/Cargo.toml"],
      ...scopedFrontendCommands,
    ];
  }
  return [
    ...common,
    ["cargo", "test", "--manifest-path", "compiler/contracts/Cargo.toml"],
    ["cargo", "test", "--manifest-path", "runtime/hosts/adapter/Cargo.toml"],
    ["node", "dev/scripts/quality_gate/run.mjs", "--lane", "full", "--cleanup", "none", "--target-total-gb", "30"],
    ["dev/examples/run_examples.sh", "--suite", "spec_core"],
    ["dev/examples/run_examples.sh", "--suite", "practical"],
  ];
}

function execute(command) {
  const startedAt = Date.now();
  process.stdout.write(`stdlib-api-gate: ${command.join(" ")}\n`);
  if (dryRun) return { command, status: "planned", exitCode: null, elapsedMs: 0, spawnError: null };
  const result = spawnSync(command[0], command.slice(1), { cwd: repositoryRoot, env: process.env, stdio: "inherit" });
  return {
    command,
    status: result.status === 0 ? "passed" : "failed",
    exitCode: result.status,
    elapsedMs: Date.now() - startedAt,
    spawnError: result.error?.message ?? null,
  };
}

const errors = [];
validateArguments(errors);
let scope = null;
try {
  scope = validateCatalogs(errors);
} catch (error) {
  errors.push(`catalog検査に失敗: ${error.message}`);
}
const evidence = validateEvidence(scope, errors);
const commands = errors.length === 0 && !selfTest ? [...baseCommands(), ...evidence.commands] : [];
const commandResults = [];
for (const command of commands) {
  const result = execute(command);
  commandResults.push(result);
  if (result.status === "failed") break;
}

let status = "PASS";
if (errors.length > 0 || commandResults.some((result) => result.status === "failed")) status = "FAIL";
else if (dryRun) status = "PLANNED";
const report = {
  schemaVersion: "reml.stdlib-api-gate-report/1",
  generatedAt,
  level,
  mode,
  status,
  scope,
  staticValidation: { status: errors.length === 0 ? "PASS" : "FAIL", errors },
  evidence: evidencePath ? { path: evidencePath, loaded: evidence.document !== null } : null,
  commands: commandResults,
  browserHtmlAudit: "not-run-by-user-instruction",
};

const suffix = generatedAt.replace(/[:.]/g, "-");
const scopeSuffix = String(scope?.id ?? "invalid").replace(/[^A-Za-z0-9_-]+/g, "-");
const reportDir = path.join(repositoryRoot, "reports/build-artifacts/stdlib-rebuild-pipeline/stdlib-api-gates");
fs.mkdirSync(reportDir, { recursive: true });
const reportPath = path.join(reportDir, `${suffix}-${level ?? "invalid"}-${scopeSuffix}.json`);
fs.writeFileSync(reportPath, `${JSON.stringify(report, null, 2)}\n`);
process.stdout.write(`${JSON.stringify({ report: path.relative(repositoryRoot, reportPath), level, mode, status, errors })}\n`);
process.exit(status === "FAIL" ? 1 : 0);
