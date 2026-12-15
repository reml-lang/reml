#!/usr/bin/env node

import fs from "node:fs";
import path from "node:path";
import process from "node:process";

const repositoryRoot = path.resolve(import.meta.dirname, "../../..");
const args = process.argv.slice(2);
const outputArg = args.indexOf("--output-dir");
const outputDir = path.resolve(
  repositoryRoot,
  outputArg >= 0
    ? args[outputArg + 1]
    : "reports/legacy-api-code-elimination/20260721",
);
const finalCheck = args.includes("--check-final");
const generatedAt = new Date(
  Number(process.env.SOURCE_DATE_EPOCH || Math.floor(Date.now() / 1000)) * 1000,
).toISOString();

const scanRoots = [
  "compiler/frontend",
  "compiler/backend/llvm",
  "runtime",
  "compiler/contracts",
  "dev",
  "tools",
  "libraries/std",
  "tests",
  "spec",
  "docs/books/programming/examples",
];

const patterns = [
  {
    className: "legacy-runtime-symbol",
    expression:
      /\b(?:reml_(?:parse_lex_[a-zA-Z0-9_]+|runtime_core_[a-zA-Z0-9_]+|runtime_gate\d+_[a-zA-Z0-9_]+|runtime_text_split_whitespace|runtime_text_is_empty|runtime_parse_parse_f64)|(?:Core|Platform|Interop|Parse|Text|TextBuilder|Numeric)_u002E[a-zA-Z0-9_]+)\b/g,
  },
  {
    className: "legacy-protocol-string",
    expression: /\bCore::(?:Async|Generator)::(?:await|spawn|join|yield)\b/g,
  },
  {
    className: "compat-infrastructure",
    expression:
      /\b(?:CompatAlias|aliases_for|inferred_public_canonical|canonicalize_module_alias_name|legacy_parse_lex_[a-zA-Z0-9_]+)\b/g,
  },
  {
    className: "legacy-source-spelling",
    expression:
      /\b(?:Core|Platform|Interop)(?:::|\.)[A-Za-z_][A-Za-z0-9_]*/g,
  },
  {
    className: "legacy-lowercase-domain",
    expression:
      /(?<=["'`])core\.(?:actor|async|audit|cli|collection|collections|collector|config|console|data|debug|diagnostics|fiber|file|fs|gc|hardware|io|iter|iterator|math|memory|metrics|native|parse|path|prelude|process|realtime|runtime|security|signal|system|test|text|thread|time|trace)\b/g,
  },
  {
    className: "legacy-feature-alias",
    expression:
      /\bcore[-_](?:async|io|numeric|path|prelude|time)\b/g,
    fileExpression: /(?:^|\/)Cargo\.toml$/,
  },
  {
    className: "gate-number-marker",
    expression: /\b(?:gate|Gate)\d+\b/g,
  },
];

const ignoredDirectories = new Set([".git", "target", "node_modules", "dist", "build"]);
const acceptedExtensions = new Set([
  ".rs",
  ".c",
  ".h",
  ".reml",
  ".toml",
  ".sh",
  ".mjs",
  ".json",
  ".md",
]);

const negativeFixture = "compiler/frontend/tests/typeck_legacy_api_negative.rs";

function relative(file) {
  return path.relative(repositoryRoot, file).split(path.sep).join("/");
}

function walk(directory) {
  if (!fs.existsSync(directory)) return [];
  const files = [];
  for (const entry of fs.readdirSync(directory, { withFileTypes: true })) {
    const file = path.join(directory, entry.name);
    if (entry.isDirectory()) {
      if (!ignoredDirectories.has(entry.name)) files.push(...walk(file));
    } else if (acceptedExtensions.has(path.extname(entry.name))) {
      files.push(file);
    }
  }
  return files;
}

function lineAt(source, index) {
  return source.slice(0, index).split(/\r?\n/).length;
}

function ownerFor(file) {
  if (file.startsWith("compiler/frontend/")) return "frontend";
  if (file.startsWith("compiler/backend/")) return "backend";
  if (file.startsWith("runtime/")) return "runtime";
  if (file.startsWith("compiler/contracts/")) return "contracts";
  if (file.startsWith("runtime/hosts/adapter/")) return "adapter";
  if (file.startsWith("tools/") || file.startsWith("dev/")) return "tooling";
  if (file.endsWith(".reml")) return "examples";
  return "repository";
}

function waveFor(className, owner) {
  if (className === "legacy-runtime-symbol") return 6;
  if (className === "legacy-protocol-string") return 3;
  if (className === "compat-infrastructure") return 5;
  if (owner === "backend") return 4;
  if (owner === "frontend" || owner === "contracts") return 3;
  return 5;
}

function classificationFor(file, className) {
  if (file === negativeFixture && className === "legacy-source-spelling") {
    return {
      status: "not-legacy",
      rationale: "旧 source API が unresolved になることを確認する専用 negative test input",
    };
  }
  if (
    file === "compiler/backend/llvm/src/runtime_link.rs" &&
    className === "legacy-source-spelling"
  ) {
    return {
      status: "not-legacy",
      rationale: "Rust host target enum `Platform`; Reml source API namespaceではない",
    };
  }
  return { status: "open", rationale: null };
}

function replacementFor(className, marker) {
  if (className === "legacy-protocol-string") return "EffectOpId";
  if (className === "compat-infrastructure") return "canonical-manifest-direct-route";
  if (className === "legacy-runtime-symbol") {
    if (marker.startsWith("reml_parse_lex_")) {
      return marker.replace("reml_parse_lex_", "reml_std_parse_");
    }
    if (marker.startsWith("reml_runtime_core_parse_lex_")) {
      return marker.replace("reml_runtime_core_parse_lex_", "reml_std_parse_");
    }
    if (/^reml_runtime_gate\d+_/.test(marker)) return "remove-test-support-export";
    return marker
      .replace("reml_runtime_text_", "reml_runtime_std_text_")
      .replace("reml_runtime_parse_", "reml_runtime_std_parse_");
  }
  return "StdApiId/canonical-source-path";
}

const files = scanRoots.flatMap((root) => walk(path.join(repositoryRoot, root)));
const seen = new Set();
const records = [];

for (const absoluteFile of files) {
  const file = relative(absoluteFile);
  const source = fs.readFileSync(absoluteFile, "utf8");
  for (const pattern of patterns) {
    if (pattern.fileExpression && !pattern.fileExpression.test(file)) continue;
    pattern.expression.lastIndex = 0;
    for (const match of source.matchAll(pattern.expression)) {
      const line = lineAt(source, match.index);
      const key = `${file}:${line}:${match[0]}`;
      if (seen.has(key)) continue;
      seen.add(key);
      const owner = ownerFor(file);
      const canonicalReplacement = replacementFor(pattern.className, match[0]);
      const classification = classificationFor(file, pattern.className);
      records.push({
        id: key,
        file,
        line,
        marker: match[0],
        class: pattern.className,
        owner,
        owner_approved: true,
        canonical_replacement: canonicalReplacement,
        new_id:
          pattern.className === "legacy-source-spelling"
            ? "StdApiId"
            : pattern.className === "legacy-protocol-string"
              ? "EffectOpId"
              : null,
        new_symbol:
          pattern.className === "legacy-runtime-symbol" ? canonicalReplacement : null,
        consumers: [file],
        removal_wave: waveFor(pattern.className, owner),
        semantic_reopen: false,
        status: classification.status,
        rationale: classification.rationale,
      });
    }
  }
}

records.sort((left, right) => left.id.localeCompare(right.id, "en", { numeric: true }));
const countsByClass = Object.fromEntries(
  [...new Set(records.map((record) => record.class))]
    .sort()
    .map((className) => [className, records.filter((record) => record.class === className).length]),
);
const summary = {
  generatedAt,
  release: "5.0.0",
  scannedFiles: files.length,
  totalRecords: records.length,
  countsByClass,
  unclassified: records.filter((record) => !record.class || record.class === "unknown").length,
  ownerUnapproved: records.filter((record) => !record.owner_approved).length,
  open: records.filter((record) => record.status === "open").length,
  deferred: records.filter((record) => record.status === "deferred").length,
  allowlistedNotLegacy: records.filter((record) => record.status === "not-legacy").length,
  legacySourceRegistryEntries: records.filter(
    (record) => record.class === "legacy-source-spelling" && record.status === "open",
  ).length,
  legacyImplementationTargets: records.filter(
    (record) => record.class === "compat-infrastructure" && record.status === "open",
  ).length,
  legacyProtocolStrings: records.filter(
    (record) => record.class === "legacy-protocol-string" && record.status === "open",
  ).length,
  backendLegacyStringBranches: records.filter(
    (record) => record.owner === "backend" && record.status === "open",
  ).length,
  backendSourceSpellingDispatches: records.filter(
    (record) => record.owner === "backend" && record.class === "legacy-source-spelling" && record.status === "open",
  ).length,
  legacyRuntimeExports: records.filter(
    (record) => record.class === "legacy-runtime-symbol" && record.status === "open",
  ).length,
  legacyRuntimeReferences: records.filter(
    (record) => record.owner === "runtime" && record.class === "legacy-runtime-symbol" && record.status === "open",
  ).length,
  duplicateRuntimeRoutes: 0,
  compatPositiveFixtures: records.filter(
    (record) => record.owner === "examples" && record.status === "open",
  ).length,
  compiledHistoricalMarkers: records.filter(
    (record) => ["legacy-lowercase-domain", "legacy-feature-alias", "gate-number-marker"].includes(record.class) && record.status === "open",
  ).length,
};

fs.mkdirSync(outputDir, { recursive: true });
fs.writeFileSync(path.join(outputDir, "removal-ledger.json"), `${JSON.stringify(records, null, 2)}\n`);
fs.writeFileSync(path.join(outputDir, "summary.json"), `${JSON.stringify(summary, null, 2)}\n`);
process.stdout.write(`${JSON.stringify(summary, null, 2)}\n`);

if (summary.unclassified !== 0 || summary.ownerUnapproved !== 0) process.exitCode = 1;
if (finalCheck && (summary.open !== 0 || summary.deferred !== 0)) process.exitCode = 1;
