#!/usr/bin/env node

import fs from "node:fs";
import path from "node:path";
import process from "node:process";

const repositoryRoot = path.resolve(import.meta.dirname, "../..");
const args = process.argv.slice(2);
const apiRoot = "libraries/std/api";

function option(name, fallback) {
  const index = args.indexOf(name);
  return path.resolve(repositoryRoot, index >= 0 ? args[index + 1] : fallback);
}

const manifestPath = option("--manifest", "compiler/contracts/data/stdlib_api_manifest.json");
const ledgerPath = option("--ledger", `${apiRoot}/implementation-ledger.json`);
const edgePath = option("--edges", `${apiRoot}/logical-physical-edges.json`);
const closureDir = option("--closure-dir", apiRoot);
const closureIndexPath = path.join(closureDir, "closure-index.json");
const outputDir = option("--output-dir", "reports/api-surface-traceability/20260722");
const check = args.includes("--check");
const generatedAt = new Date(
  Number(process.env.SOURCE_DATE_EPOCH || Math.floor(Date.now() / 1000)) * 1000,
).toISOString();

function relative(file) {
  return path.relative(repositoryRoot, file).split(path.sep).join("/");
}

function readJson(file) {
  if (!fs.existsSync(file)) throw new Error(`入力が存在しません: ${relative(file)}`);
  return JSON.parse(fs.readFileSync(file, "utf8"));
}

function writeJson(file, value) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, `${JSON.stringify(value, null, 2)}\n`);
}

function state(status, evidence = [], reason = null) {
  return { status, evidence, reason };
}

function ownerState(owner, dimension) {
  if (typeof owner !== "string" || owner.length === 0) {
    return state("missing", [], `${dimension} owner が ledger にない`);
  }
  if (owner.startsWith("N/A:")) {
    return state("not_applicable", [relative(ledgerPath)], owner.slice(4).trim());
  }
  return state("verified", [owner, relative(ledgerPath)]);
}

const manifest = readJson(manifestPath);
const ledger = readJson(ledgerPath);
const edges = readJson(edgePath);
const ledgerById = new Map(ledger.map((entry) => [entry.api_id, entry]));
const contractRoot = path.join(repositoryRoot, "compiler/contracts/data");
const projectionPath = path.join(contractRoot, "stdlib/logical/logical-physical-edges.json");
const migrationPath = path.join(contractRoot, "stdlib_migration_ledger.json");
const implementationPath = path.join(contractRoot, "stdlib_implementation_inventory.json");
const familyIndexPath = path.join(contractRoot, "stdlib/v3/index.json");

function uniqueIndex(rows, keyOf) {
  const result = new Map();
  for (const row of rows) {
    const key = keyOf(row);
    if (result.has(key)) throw new Error(`契約のキーが重複しています: ${key}`);
    result.set(key, row);
  }
  return result;
}

const physicalKey = (edge) => `${edge.physical_key.split(":")[0]}:${edge.physical_path}`;
const projected = new Set(readJson(projectionPath).edges.map(physicalKey));
const migrations = uniqueIndex(readJson(migrationPath).entries, (row) => `${row.category}:${row.surfaceKey}`);
const implementations = uniqueIndex(readJson(implementationPath).entries, (row) => `${row.category}:${row.sourcePath}`);
const families = new Map();
for (const [family, file] of Object.entries(readJson(familyIndexPath).families)) {
  const source = path.resolve(path.dirname(familyIndexPath), file);
  const { contract } = readJson(source);
  families.set(family, {
    source: relative(source),
    surfaces: uniqueIndex(contract.surfaces, (row) => row.key),
    frontend: uniqueIndex(contract.frontend, (row) => row.surfaceKey),
    execution: uniqueIndex(contract.execution, (row) => row.surfaceKey),
  });
}

// physical_key は canonical key と compatibility alias の provenance を持つ。
// manifest の surface identity は category + physical_path なので、その同一 identity で join する。
const edgeByManifestKey = new Map();
const duplicateEdgeKeys = [];
for (const edge of edges) {
  const key = physicalKey(edge);
  if (edgeByManifestKey.has(key)) duplicateEdgeKeys.push(key);
  edgeByManifestKey.set(key, edge);
}

// 元の証跡名の辞書順で、同じ API に最初に対応した判定を使う。
// --closure-dir で個別の証跡を指定した場合も同じ順序にする。
const closureEvidenceByApiId = new Map();
const index = fs.existsSync(closureIndexPath) ? readJson(closureIndexPath) : null;
const closureFiles = index ? Object.keys(index).sort() : fs.readdirSync(closureDir)
  .filter((name) => name.endsWith("-closure-evidence.json")).sort();
for (const name of closureFiles) {
  const file = path.join(closureDir, name);
  const document = index ? index[name] : readJson(file);
  const source = index ? `${relative(closureIndexPath)}#/${name}` : relative(file);
  if (!document.apiIds?.length) continue;
  if (document.schemaVersion !== "reml.stdlib-api-gate-evidence/2" ||
      !Array.from({ length: 12 }, (_, i) => i).every((i) => {
        const result = document.gateResults?.[`G${i}`];
        return result === "passed" || ([6, 10, 11].includes(i) && result === "not-applicable");
      })) {
    throw new Error(`完了証跡の検査結果が不正です: ${source}`);
  }
  for (const apiId of document.apiIds ?? []) {
    if (!closureEvidenceByApiId.has(apiId)) closureEvidenceByApiId.set(apiId, source);
  }
}

// 凍結した論理 API に入っている場合は必ず元の対応表を要求する。
// 凍結後に追加された正準 API に限り、現行の移行台帳、実装台帳、契約を突き合わせる。
function currentBinding(entry, apiId) {
  if (projected.has(apiId)) return null;
  const migration = migrations.get(apiId);
  const family = families.get(migration?.family);
  const surface = family?.surfaces.get(apiId);
  const frontend = family?.frontend.get(apiId);
  const implementation = implementations.get(`${entry.category}:${entry.sourcePath}`);
  if (!surface || !frontend?.sourceOwner || !implementation ||
      !migration.currentPresence || migration.states.catalog !== "closed" ||
      migration.states.frontend !== "closed" || implementation.frontend.status !== "observed" ||
      !implementation.frontend.evidence.length || implementation.ownerNamespace !== entry.ownerNamespace ||
      implementation.runtimeOwner !== entry.runtimeOwner || surface.category !== entry.category ||
      surface.canonicalPath !== migration.surfaceKey || surface.catalogFamily !== migration.family ||
      !surface.specificationOwner || !fs.existsSync(path.join(repositoryRoot, surface.specificationOwner))) {
    return null;
  }
  const evidence = [`${family.source}#${apiId}`, relative(migrationPath), relative(implementationPath)];
  const isValue = entry.category === "value";
  const execution = family.execution.get(apiId);
  if (isValue && (!execution?.route || migration.states.execution !== "closed")) return null;
  const providerPaths = Object.values(implementation.runtime)
    .filter((provider) => provider.status === "observed").flatMap((provider) => provider.evidence);
  const closure = closureEvidenceByApiId.get(apiId);
  const notApplicable = state("not_applicable", evidence, "型・構築子の登録はフロントエンドが担当する");
  const executionProof = closure ? state("verified", [closure, ...evidence])
    : state("missing", evidence, "値 API に対応する完了証跡がない");
  return {
    apiId, category: entry.category, sourcePath: entry.sourcePath, ownerNamespace: entry.ownerNamespace,
    logicalApiId: surface.key, relation: "canonical", mappingSource: "stdlib-contract/3",
    states: {
      specified: state("verified", [surface.specificationOwner, ...evidence]),
      frontend_registered: state("verified", [...implementation.frontend.evidence, ...evidence]),
      backend_lowered: !isValue ? notApplicable : migration.states.backend === "closed" && implementation.backend.evidence.length
        ? state("verified", [...implementation.backend.evidence, ...evidence])
        : state("missing", evidence, "バックエンドの実装を確認できない"),
      runtime_owned: !isValue ? notApplicable : migration.states.abi === "closed" && providerPaths.length
        ? state("verified", [...providerPaths, ...evidence])
        : state("missing", evidence, "ランタイムの実装を確認できない"),
      source_smoke_passed: isValue ? executionProof : notApplicable,
      fixed_pipeline: isValue ? executionProof : notApplicable,
      deferred_or_internal: state("verified", evidence, `stability=${surface.stability}`),
    },
  };
}

const unmappedManifestEntries = [];
const missingLedgerEntries = [];
const dimensionNames = [
  "specified",
  "frontend_registered",
  "backend_lowered",
  "runtime_owned",
  "source_smoke_passed",
  "fixed_pipeline",
  "deferred_or_internal",
];
const entries = manifest.entries.map((entry) => {
  const apiId = `${entry.category}:${entry.identityPath ?? entry.sourcePath}`;
  const edge = edgeByManifestKey.get(apiId);
  if (!edge) {
    const current = currentBinding(entry, apiId);
    if (current) return current;
    unmappedManifestEntries.push(apiId);
    return {
      apiId,
      category: entry.category,
      sourcePath: entry.sourcePath,
      ownerNamespace: entry.ownerNamespace,
      logicalApiId: null,
      relation: null,
      states: Object.fromEntries(dimensionNames.map((dimension) => [
        dimension,
        state("missing", [], "physical surface と logical API の対応がない"),
      ])),
    };
  }

  const logical = ledgerById.get(edge.logical_api_id);
  if (!logical) missingLedgerEntries.push(`${apiId} -> ${edge.logical_api_id}`);
  const closureEvidence = closureEvidenceByApiId.get(edge.logical_api_id);
  const ledgerEvidence = [relative(ledgerPath), relative(edgePath)];
  const noExecutionReason =
    "type/constructor surface は実行パイプラインの対象外であり、frontend registration で閉じる";

  return {
    apiId,
    category: entry.category,
    sourcePath: entry.sourcePath,
    ownerNamespace: entry.ownerNamespace,
    logicalApiId: edge.logical_api_id,
    relation: edge.relation,
    states: {
      specified: logical
        ? ownerState(logical.spec_owner, "spec")
        : state("missing", ledgerEvidence, "logical API が ledger にない"),
      frontend_registered: logical
        ? ownerState(logical.frontend_owner, "frontend")
        : state("missing", ledgerEvidence, "logical API が ledger にない"),
      backend_lowered: logical
        ? ownerState(logical.backend_owner, "backend")
        : state("missing", ledgerEvidence, "logical API が ledger にない"),
      runtime_owned: logical
        ? ownerState(logical.runtime_owner, "runtime")
        : state("missing", ledgerEvidence, "logical API が ledger にない"),
      source_smoke_passed: closureEvidence
        ? state("verified", [closureEvidence, logical.test_owner, ...ledgerEvidence])
        : entry.category === "value"
          ? state("missing", ledgerEvidence, "value surface の closure evidence がない")
          : state("not_applicable", ledgerEvidence, noExecutionReason),
      fixed_pipeline: closureEvidence && entry.category === "value"
        ? state("verified", [closureEvidence, ...ledgerEvidence])
        : entry.category === "value"
          ? state("missing", ledgerEvidence, "value surface の closure evidence がない")
          : state("not_applicable", ledgerEvidence, noExecutionReason),
      deferred_or_internal: logical
        ? state(
          "verified",
          ledgerEvidence,
          `surface_status=${logical.surface_status}; product=${logical.product}; relation=${edge.relation}`,
        )
        : state("missing", ledgerEvidence, "logical API が ledger にない"),
    },
  };
});

const dimensions = Object.keys(entries[0]?.states ?? {});
const byState = Object.fromEntries(dimensions.map((dimension) => [
  dimension,
  entries.reduce((counts, entry) => {
    const status = entry.states[dimension].status;
    counts[status] = (counts[status] || 0) + 1;
    return counts;
  }, {}),
]));
const duplicateIds = entries
  .map((entry) => entry.apiId)
  .filter((id, index, all) => all.indexOf(id) !== index);
const missingFrontend = entries.filter(
  (entry) => !new Set(["verified", "not_applicable"]).has(entry.states.frontend_registered.status),
);

const report = {
  schemaVersion: "reml.api-traceability/2",
  generatedAt,
  inputs: {
    manifest: relative(manifestPath),
    implementationLedger: relative(ledgerPath),
    logicalPhysicalEdges: relative(edgePath),
    frozenProjection: relative(projectionPath),
    currentFamilyIndex: relative(familyIndexPath),
    migrationLedger: relative(migrationPath),
    implementationInventory: relative(implementationPath),
    closureEvidenceDirectory: relative(closureDir),
    closureEvidenceFileCount: closureFiles.length,
  },
  policy: {
    statuses: ["verified", "missing", "not_applicable"],
    unknownIsSuccess: false,
    ownerPathsAreRequired: true,
    fixedPipelineRequiresClosureEvidence: true,
    historicalRegistryDumpIsCurrentEvidence: false,
  },
  counts: {
    entries: entries.length,
    byCategory: manifest.counts,
    byState,
    duplicateIds: duplicateIds.length,
    duplicateEdgeKeys: duplicateEdgeKeys.length,
    currentContractEntries: entries.filter((row) => row.mappingSource === "stdlib-contract/3").length,
    unmappedManifestEntries: unmappedManifestEntries.length,
    missingLedgerEntries: missingLedgerEntries.length,
    missingFrontend: missingFrontend.length,
  },
  findings: { duplicateEdgeKeys, unmappedManifestEntries, missingLedgerEntries },
  entries,
};

writeJson(path.join(outputDir, "api-traceability.json"), report);
writeJson(path.join(outputDir, "summary.json"), {
  schemaVersion: report.schemaVersion,
  generatedAt,
  inputs: report.inputs,
  policy: report.policy,
  counts: report.counts,
  findings: report.findings,
});
process.stdout.write(`${JSON.stringify(report.counts)}\n`);

if (check) {
  const failures = [];
  if (entries.length !== manifest.counts.total) {
    failures.push(`entry count ${entries.length} != manifest ${manifest.counts.total}`);
  }
  if (duplicateIds.length > 0) failures.push(`duplicate API IDs: ${duplicateIds.length}`);
  if (duplicateEdgeKeys.length > 0) failures.push(`duplicate logical/physical joins: ${duplicateEdgeKeys.length}`);
  if (unmappedManifestEntries.length > 0) failures.push(`unmapped manifest entries: ${unmappedManifestEntries.length}`);
  if (missingLedgerEntries.length > 0) failures.push(`missing logical ledger entries: ${missingLedgerEntries.length}`);
  if (missingFrontend.length > 0) failures.push(`frontend registration missing: ${missingFrontend.length}`);
  const missingValueClosures = entries.filter(
    (entry) => entry.category === "value" && entry.states.fixed_pipeline.status !== "verified",
  );
  if (missingValueClosures.length > 0) failures.push(`value closure evidence missing: ${missingValueClosures.length}`);
  if (failures.length > 0) {
    process.stderr.write(`${failures.join("\n")}\n`);
    process.exitCode = 1;
  }
}
