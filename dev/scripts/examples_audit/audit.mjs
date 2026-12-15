#!/usr/bin/env node

import crypto from "node:crypto";
import fs from "node:fs";
import { inputRoots } from "../examples_audit/roots.mjs";
import path from "node:path";
import process from "node:process";
import { execFileSync } from "node:child_process";

const repoRoot = path.resolve(import.meta.dirname, "../../..");
const args = process.argv.slice(2);
const check = args.includes("--check");
const outputIndex = args.indexOf("--output-dir");
const outputDir = path.resolve(
  repoRoot,
  outputIndex >= 0 ? args[outputIndex + 1] : "reports/examples-audit/20260722",
);
const catalogPath = path.join(repoRoot, "tests/examples/catalog.json");
const referenceSources = new Set(Object.values(JSON.parse(fs.readFileSync(path.join(repoRoot, "docs/reference/pages.json"), "utf8"))));
const catalog = JSON.parse(fs.readFileSync(catalogPath, "utf8"));
const expectedCatalog = JSON.parse(fs.readFileSync(path.join(repoRoot, "tests/expected/catalog.json"), "utf8"));
const suites = JSON.parse(fs.readFileSync(path.join(repoRoot, "tests/examples/suites.json"), "utf8"));
const locations = Object.entries(JSON.parse(fs.readFileSync(path.join(repoRoot, "tests/examples/locations.json"), "utf8")));
const commands = new Map(suites.owners.map(({ id, command }) => [id, command]));
const migration = JSON.parse(fs.readFileSync(path.join(repoRoot, "docs/migration/source.json"), "utf8"));
const originalBookPaths = new Set(migration.book_fixtures.map((entry) => entry.source_path));
const docsManifestPath = path.join(repoRoot, "tests/conformance/documents/manifest.json");
const docsManifest = fs.existsSync(docsManifestPath) ? JSON.parse(fs.readFileSync(docsManifestPath, "utf8")) : { entries: [] };
const docsEntryByPath = new Map(docsManifest.entries.filter((entry) => !entry.original_id).map((entry) => [entry.path, entry]));
const natural = (left, right) => left.localeCompare(right, "en", { numeric: true });
const slash = (value) => value.split(path.sep).join("/");

function trackedFiles(prefix = "") {
  const commandArgs = ["ls-files", "-z", "--cached", "--others", "--exclude-standard"];
  if (prefix) commandArgs.push("--", prefix);
  return execFileSync("git", commandArgs, { cwd: repoRoot, maxBuffer: 32 * 1024 * 1024 })
    .toString("utf8")
    .split("\0")
    .filter((file) => file && fs.existsSync(path.join(repoRoot, file)))
    .sort(natural);
}

function sha256(buffer) {
  return crypto.createHash("sha256").update(buffer).digest("hex");
}

function isProbablyText(buffer) {
  if (buffer.includes(0)) return false;
  const sample = buffer.subarray(0, Math.min(buffer.length, 8192));
  let suspicious = 0;
  for (const byte of sample) {
    if (byte < 9 || (byte > 13 && byte < 32)) suspicious += 1;
  }
  return sample.length === 0 || suspicious / sample.length < 0.02;
}

function matchingRule(file) {
  const base = catalog.rules.find((rule) => file.startsWith(rule.prefix));
  const docsEntry = docsEntryByPath.get(file);
  if (docsEntry && docsEntry.purpose !== "conformance") return base;
  if (docsEntry?.source_status === "promoted_test_fixture") {
    return { ...base, disposition: "retain_contract_fixture", validation_level: "parse", owner: "docs-promoted-fixture" };
  }
  return base;
}

function extensionOf(file) {
  const extension = path.extname(file);
  return extension || "<none>";
}

function sourceStatus(file, source) {
  if (!file.endsWith(".reml")) return { syntaxStatus: "not_reml", apiNamingStatus: "not_reml" };
  const legacy = [...source.matchAll(/\b(?:Core|Platform|Interop)\.[A-Za-z_][A-Za-z0-9_.]*/g)].map((match) => match[0]);
  const camel = [...source.matchAll(/\b[A-Za-z_][A-Za-z0-9_]*[a-z][A-Z][A-Za-z0-9_]*\b/g)].map((match) => match[0]);
  return {
    syntaxStatus: "pending_suite_validation",
    apiNamingStatus: legacy.length === 0 && camel.length === 0 ? "no_token_candidate" : "candidate_reviewed_by_role",
    legacyCandidates: [...new Set(legacy)].sort(natural),
    camelCandidates: [...new Set(camel)].sort(natural),
  };
}

function portability(file, buffer, mode) {
  if (file.endsWith(".wasm")) return "portable_binary_fixture";
  if (mode & 0o111 && !isProbablyText(buffer)) return "platform_binary";
  return "source_or_data";
}

function normalizeExampleToken(raw) {
  let token = raw.replace(/\\/g, "/");
  token = token.replace(/[),;:'"`}>\]]+$/g, "");
  token = token.replace(/\.$/, "");
  return token;
}

function referenceScope(sourceFile, token) {
  // 取り込み元の資料に現れる examples は、そのライブラリ内の相対パス。
  if (sourceFile.startsWith("libraries/native/libraries/")) return "upstream_reference";
  if (sourceFile === "docs/migration/source.json" && originalBookPaths.has(token)) return "historical_reference";
  if (catalog.historical_path_references.some((entry) => entry.source === sourceFile && entry.target === token)) {
    return "historical_reference";
  }
  if (catalog.virtual_path_sources.some((prefix) => sourceFile.startsWith(prefix))) return "virtual_display_path";
  if (catalog.generated_path_prefixes.some((prefix) => token.startsWith(prefix))) return "generated_output";
  if (/[*?{}]/.test(token)) return "glob_or_prefix";
  const absolute = path.join(repoRoot, token);
  if (fs.existsSync(absolute)) return fs.statSync(absolute).isDirectory() ? "exact_directory" : "exact_file";
  if (sourceFile.endsWith(".md") && path.extname(token) === "") return "glob_or_prefix";
  return "broken_active_reference";
}

const allTracked = trackedFiles();
const sourceRoots = inputRoots(catalog);
const expectedRoots = inputRoots(expectedCatalog, "tests/expected/");
const exampleFiles = allTracked.filter((file) => sourceRoots.some((root) => file.startsWith(root)) || matchingRule(file));
const expectedFiles = allTracked.filter((file) => expectedRoots.some((root) => file.startsWith(root)));
const expectedSet = new Set(expectedFiles);
const caseIndex = JSON.parse(fs.readFileSync(path.join(repoRoot, "tests/conformance/cases.json"), "utf8"));
const casePaths = new Map(caseIndex.map(({ id, path }) => [id, path]));
// 取得時の標準出力をそのまま保存し、記録された入力は移動先で検査する。
function resolveRecordedInput(file, token) {
  if (casePaths.has(token)) return casePaths.get(token);
  if (expectedSet.has(file)) {
    for (const [old, current] of locations) {
      if (token.startsWith(old + "/")) return current + token.slice(old.length);
    }
    const rule = expectedCatalog.rules.find((item) => file.startsWith(item.prefix));
    if (rule?.owner === "spec-matrix") return token.replace(/^examples\/spec_matrix\//, rule.source_root);
    if (rule?.owner === "frontend-spec-core") return token.replace(/^examples\/spec_core\/chapter[12]\//, rule.source_root);
  }
  if (file.startsWith("docs/books/programming/examples/") || file.startsWith("libraries/std/parse/tests/evidence/")) {
    return token.replace(/^examples\/book\//, "docs/books/programming/examples/");
  }
  return token;
}
const escapedRoots = [...sourceRoots, "examples/spec_core/", "examples/spec_matrix/", "examples/book/"].map((root) => root.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
const referencePattern = new RegExp("(?<![A-Za-z0-9_./-])(?:" + escapedRoots.join("|") + ")[A-Za-z0-9_.*/?{}-]+", "g");
const references = [];
const referenceFilesByTarget = new Map();

for (const sourceFile of allTracked) {
  if (["tests/examples/catalog.json", "tests/examples/locations.json"].includes(sourceFile)) continue;
  const absolute = path.join(repoRoot, sourceFile);
  const buffer = fs.readFileSync(absolute);
  if (!isProbablyText(buffer) || buffer.length > 5_000_000) continue;
  const source = buffer.toString("utf8");
  const tokens = new Set();
  for (const match of source.matchAll(referencePattern)) {
    // シェル変数 $examples は外部から渡すディレクトリ。接頭辞判定も実ファイル参照と区別する。
    const before = source.slice(Math.max(0, match.index - 32), match.index);
    if (before.endsWith("$")) continue;
    if (before.endsWith('starts_with("') && match[0].endsWith("/")) continue;
    const token = resolveRecordedInput(sourceFile, normalizeExampleToken(match[0]));
    if (token.length > "examples/".length) tokens.add(token);
  }
  for (const token of [...tokens].sort(natural)) {
    const repoTarget = path.join(repoRoot, token);
    const sourceRelativeTarget = path.resolve(repoRoot, path.dirname(sourceFile), token);
    if (!fs.existsSync(repoTarget) && fs.existsSync(sourceRelativeTarget)) continue;
    const kind = referenceScope(sourceFile, token);
    references.push({ source: sourceFile, target: token, kind });
    if (kind === "exact_file") {
      if (!referenceFilesByTarget.has(token)) referenceFilesByTarget.set(token, []);
      referenceFilesByTarget.get(token).push(sourceFile);
    }
  }
}

const inventory = [];
const uncovered = [];
const trackedBinaryViolations = [];
for (const file of exampleFiles) {
  const absolute = path.join(repoRoot, file);
  const buffer = fs.readFileSync(absolute);
  const stat = fs.statSync(absolute);
  const rule = matchingRule(file);
  if (!rule) uncovered.push(file);
  const source = isProbablyText(buffer) ? buffer.toString("utf8") : "";
  const sourceAudit = sourceStatus(file, source);
  const portable = portability(file, buffer, stat.mode);
  if (
    portable === "platform_binary" &&
    !catalog.allowed_tracked_binaries.includes(file)
  ) trackedBinaryViolations.push(file);
  const refs = [...new Set(referenceFilesByTarget.get(file) ?? [])].sort(natural);
  inventory.push({
    path: file,
    bundle_id: slash(path.dirname(file)),
    role: rule?.role ?? "unowned",
    spec_owner: refs.filter((ref) => ref.startsWith("spec/") || referenceSources.has(ref)),
    doc_owner: refs.filter((ref) => ref.startsWith("docs/guides/") || ref.startsWith("docs/README")),
    suite: rule?.owner ?? "unowned",
    test_owner: refs.filter((ref) => /(?:^|\/)(?:tests?|test_data)\//.test(ref)),
    ci_owner: refs.filter((ref) => ref.startsWith(".github/workflows/")),
    report_owner: refs.filter((ref) => ref.startsWith("reports/")),
    expected_paths: refs.filter((ref) => expectedSet.has(ref)),
    validation_level: rule?.validation_level ?? "unowned",
    ...sourceAudit,
    portability: portable,
    generator: portable.includes("binary") ? "review_required" : null,
    disposition: rule?.disposition ?? "needs_judgment",
    replacement: null,
    reason: rule?.owner ?? "catalog rule missing",
    reviewer: "examples-organization-20260722",
    size_bytes: stat.size,
    sha256: sha256(buffer),
    executable: Boolean(stat.mode & 0o111),
    extension: extensionOf(file),
    references: refs,
  });
}

const missingReferences = references.filter((reference) => reference.kind === "broken_active_reference");
const registeredOwners = new Set(suites.owners.map((owner) => owner.id));
const missingCommands = suites.owners.filter((owner) => !owner.command?.trim()).map(({ id }) => id);
const missingLocations = locations.filter(([, root]) => !fs.existsSync(path.join(repoRoot, root)));
const unknownOwners = [...new Set(catalog.rules.map((rule) => rule.owner).filter((owner) => !registeredOwners.has(owner)))].sort(natural);
const suiteRegistryMissingRoots = suites.owners.flatMap((owner) => owner.roots
  .filter((root) => !fs.existsSync(path.join(repoRoot, root)))
  .map((root) => ({ owner: owner.id, root })));
const runnerSource = fs.readFileSync(path.join(repoRoot, "dev/examples/run_examples.sh"), "utf8");
const suiteRunnerMissingNames = suites.owners.flatMap((owner) => {
  const match = owner.command?.match(/^dev\/examples\/run_examples\.sh --suite ([a-z0-9_]+)$/);
  return match && !runnerSource.includes(match[1]) ? [{ owner: owner.id, suite: match[1] }] : [];
});
const expectedInventory = [];
const uncoveredExpected = [];
const missingExpectedSourceRoots = [];
const unknownExpectedOwners = [];
for (const file of expectedFiles) {
  const rule = expectedCatalog.rules.find((candidate) => file.startsWith(candidate.prefix));
  if (!rule) uncoveredExpected.push(file);
  if (rule && !registeredOwners.has(rule.owner)) unknownExpectedOwners.push({ path: file, owner: rule.owner });
  const sourceRoot = rule?.source_root ?? null;
  const sourceExists = sourceRoot ? fs.existsSync(path.join(repoRoot, sourceRoot)) : false;
  if (rule && !sourceExists) missingExpectedSourceRoots.push({ path: file, source_root: sourceRoot });
  expectedInventory.push({
    path: file,
    owner: rule?.owner ?? "unowned",
    source_root: sourceRoot,
    source_root_exists: sourceExists,
    kind: rule?.kind ?? "unowned",
  });
}
const byRole = Object.fromEntries(
  [...new Set(inventory.map((entry) => entry.role))].sort(natural).map((role) => [role, inventory.filter((entry) => entry.role === role).length]),
);

// 旧 ID と実行手順の対応を一つの一覧にする。複数章の共用入力も章別の ID を残す。
const routes = [];
const docsByPath = new Map();
for (const entry of docsManifest.entries) {
  if (!docsByPath.has(entry.path)) docsByPath.set(entry.path, []);
  docsByPath.get(entry.path).push(entry);
}
const casesByPath = new Map(caseIndex.map((row) => [row.path, row]));
function oldLocation(file) {
  const moved = locations.find(([, current]) => file.startsWith(current + "/"));
  return moved ? moved[0] + file.slice(moved[1].length) : file;
}
for (const entry of inventory) {
  const item = casesByPath.get(entry.path);
  for (const document of docsByPath.get(entry.path) ?? [null]) {
    const oldId = document ? "tests/conformance/documents/spec/" + document.id : oldLocation(entry.path);
    const expected = item?.goldens ?? expectedInventory
      .filter((row) => row.source_root && entry.path.startsWith(row.source_root))
      .map((row) => row.path);
    if (document && document.purpose !== "conformance") {
      expected.push(document.purpose === "compatibility"
        ? "tests/compatibility/documents.json" : "compiler/frontend/tests/regression/documents.json");
    }
    routes.push({
      id: item?.id ?? oldId, input: entry.path, expected,
      expectationScope: item || document ? "input" : "suite",
      owner: entry.suite, command: commands.get(entry.suite),
      tests: document?.test_owners ?? entry.test_owner,
    });
  }
}
const duplicateIds = routes.length - new Set(routes.map(({ id }) => id)).size;
const linkedExpected = new Set(routes.flatMap(({ expected }) => expected));
// 空ディレクトリを Git に残すための印は期待値として使わない。
const directoryMarkers = expectedFiles.filter((file) => path.basename(file) === ".gitkeep");
const missingExpectedRoutes = expectedFiles.filter((file) =>
  !linkedExpected.has(file) && !directoryMarkers.includes(file)
);
const byDisposition = Object.fromEntries(
  [...new Set(inventory.map((entry) => entry.disposition))].sort(natural).map((disposition) => [disposition, inventory.filter((entry) => entry.disposition === disposition).length]),
);
const remlHashes = new Map();
for (const entry of inventory.filter((item) => item.path.endsWith(".reml"))) {
  if (!remlHashes.has(entry.sha256)) remlHashes.set(entry.sha256, []);
  remlHashes.get(entry.sha256).push(entry.path);
}
const duplicateRemlGroups = [...remlHashes.values()].filter((files) => files.length > 1);
const canonicalFilenameViolations = inventory
  .filter((entry) => ["canonical", "practical"].includes(entry.role) && entry.path.endsWith(".reml"))
  .map((entry) => entry.path)
  .filter((file) => !/^[a-z0-9_]+\.reml$/.test(path.basename(file)));
const summary = {
  schemaVersion: catalog.schema_version,
  trackedExamples: exampleFiles.length,
  inventoryEntries: inventory.length,
  coveragePercent: exampleFiles.length === 0 ? 100 : (inventory.length - uncovered.length) / exampleFiles.length * 100,
  uncovered,
  references: references.length,
  missingActiveReferences: missingReferences.length,
  trackedBinaryViolations,
  unknownOwners,
  missingCommands,
  missingLocations,
  duplicateIds,
  missingExpectedRoutes,
  directoryMarkers,
  suiteRegistryMissingRoots,
  suiteRunnerMissingNames,
  trackedExpected: expectedFiles.length,
  expectedInventoryEntries: expectedInventory.length,
  expectedCoveragePercent: expectedFiles.length === 0 ? 100 : (expectedInventory.length - uncoveredExpected.length) / expectedFiles.length * 100,
  uncoveredExpected,
  missingExpectedSourceRoots,
  unknownExpectedOwners,
  duplicateRemlGroups,
  canonicalFilenameViolations,
  byRole,
  byDisposition,
};

fs.mkdirSync(outputDir, { recursive: true });
fs.writeFileSync(path.join(outputDir, "routes.json"), JSON.stringify(routes, null, 2) + "\n");
fs.writeFileSync(path.join(outputDir, "inventory.json"), `${JSON.stringify({ summary, inventory }, null, 2)}\n`);
fs.writeFileSync(path.join(outputDir, "expected-inventory.json"), `${JSON.stringify({ summary, inventory: expectedInventory }, null, 2)}\n`);
fs.writeFileSync(path.join(outputDir, "references.json"), `${JSON.stringify({ summary: { references: references.length, missingActiveReferences: missingReferences.length }, references }, null, 2)}\n`);
fs.writeFileSync(path.join(outputDir, "summary.json"), `${JSON.stringify(summary, null, 2)}\n`);
const markdown = [
  "# examples audit summary",
  "",
  `- tracked examples: ${summary.trackedExamples}`,
  `- inventory entries: ${summary.inventoryEntries}`,
  `- coverage: ${summary.coveragePercent.toFixed(2)}%`,
  `- references: ${summary.references}`,
  `- missing active references: ${summary.missingActiveReferences}`,
  `- tracked binary violations: ${summary.trackedBinaryViolations.length}`,
  `- tracked expected: ${summary.trackedExpected}`,
  `- expected coverage: ${summary.expectedCoveragePercent.toFixed(2)}%`,
  "",
  "## Missing active references",
  "",
  ...missingReferences.map((item) => `- \`${item.source}\` -> \`${item.target}\``),
  "",
  "## Tracked binary violations",
  "",
  ...trackedBinaryViolations.map((file) => `- \`${file}\``),
  "",
].join("\n");
fs.writeFileSync(path.join(outputDir, "summary.md"), markdown);

process.stdout.write(`${JSON.stringify(summary)}\n`);
if (check && (
  uncovered.length > 0 ||
  missingReferences.length > 0 ||
  trackedBinaryViolations.length > 0 ||
  unknownOwners.length > 0 ||
  missingCommands.length > 0 ||
  missingLocations.length > 0 ||
  duplicateIds > 0 ||
  missingExpectedRoutes.length > 0 ||
  uncoveredExpected.length > 0 ||
  missingExpectedSourceRoots.length > 0 ||
  unknownExpectedOwners.length > 0
  || suiteRegistryMissingRoots.length > 0
  || suiteRunnerMissingNames.length > 0
  || duplicateRemlGroups.length > 0
  || canonicalFilenameViolations.length > 0
)) process.exit(1);
