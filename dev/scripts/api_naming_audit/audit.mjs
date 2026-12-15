#!/usr/bin/env node

import fs from "node:fs";
import { inputRoots } from "../examples_audit/roots.mjs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { chapterPaths, referenceChapters, schemaPaths } from "../spec_audit/document_paths.mjs";

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(scriptDir, "../../..");
const referencePages = referenceChapters(repoRoot);
const defaultOutput = path.join(repoRoot, "reports/api-naming-namespace-audit/20260721");
const reviewFile = path.join(scriptDir, "reviewed-candidates.json");
const findingsFile = path.join(scriptDir, "findings.jsonl");

function usage() {
  console.error("usage: node dev/scripts/api_naming_audit/audit.mjs [--output-dir <path>] [--check]");
}

function parseArgs(argv) {
  let outputDir = defaultOutput;
  let check = false;
  for (let index = 0; index < argv.length; index += 1) {
    if (argv[index] === "--output-dir" && argv[index + 1]) {
      outputDir = path.resolve(repoRoot, argv[index + 1]);
      index += 1;
    } else if (argv[index] === "--check") {
      check = true;
    } else {
      usage();
      process.exit(2);
    }
  }
  return { outputDir, check };
}

function repoRelative(file) {
  return path.relative(repoRoot, file).split(path.sep).join("/");
}

function naturalSort(left, right) {
  return left.localeCompare(right, "en", { numeric: true });
}

function walk(root, predicate, ignored = new Set()) {
  if (!fs.existsSync(root)) return [];
  const result = [];
  for (const entry of fs.readdirSync(root, { withFileTypes: true })) {
    if (ignored.has(entry.name)) continue;
    const absolute = path.join(root, entry.name);
    if (entry.isDirectory()) result.push(...walk(absolute, predicate, ignored));
    else if (predicate(absolute)) result.push(absolute);
  }
  return result;
}

function timestamp() {
  const epoch = process.env.SOURCE_DATE_EPOCH;
  return epoch ? new Date(Number(epoch) * 1000).toISOString() : new Date().toISOString();
}

const ownerByFile = {
  "std-errors.md": "std.errors",
  "std-collections.md": "std.collections",
  "std-text.md": "std.text",
  "std-math.md": "std.math",
  "std-time.md": "std.time",
  "std-parse.md": "std.parse",
  "std-io.md": "std.io",
  "std-path.md": "std.path",
  "std-net.md": "std.net",
  "std-system.md": "std.system",
  "std-concurrency.md": "std.concurrency",
  "std-encode.md": "std.encode",
  "std-db.md": "std.db",
  "std-interop.md": "std.interop",
  "std-platform.md": "std.platform",
  "std-tools.md": "std.tools",
  "std-observability.md": "std.observability",
  "std-crypto-identity.md": "std.crypto/std.identity",
  "std-testing.md": "std.testing",
  "internal.md": "internal",
};

const schemaOwner = {
  "diagnostic.schema.json": "std.errors/std.system",
  "conductor-dependency-graph.schema.json": "language-conductor/std.system",
  "ide-run-configurations.schema.json": "ecosystem-tooling",
  "remlc-metrics.schema.json": "ecosystem-tooling",
  "plugin-bundle-registration.schema.json": "plugin-runtime",
  "plugin-install-response.schema.json": "plugin-runtime",
};

const compatPattern = /\b(?:compat|deprecated|legacy|alias)\b|互換|旧|移行|再配置|読み替え|非推奨|廃止/i;
const historicalPattern = /historical|履歴|過去|旧章|比較材料/i;
const builtinPattern = /組み込み|組込|keyword|キーワード|primitive|intrinsic|構文|文法|prelude/i;
const publicPattern = /公開|正準|API|シグネチャ|signature|必須|標準ライブラリ/i;

function contextClass(text) {
  if (compatPattern.test(text)) return "compat";
  if (historicalPattern.test(text)) return "historical";
  return "active";
}

function expectedStyle(kind) {
  if (["module", "function", "method", "operation", "value", "field", "parameter", "attribute"].includes(kind)) return "lower_snake";
  if (["type", "trait", "constructor"].includes(kind)) return "PascalCase";
  if (kind === "constant") return "UPPER_SNAKE";
  if (kind === "effect") return "PascalCase";
  if (kind === "schema-field" || kind === "id") return "lower_snake";
  if (kind === "qualified-path") return "namespace_path";
  return "unknown";
}

function styleMatches(name, style) {
  if (style === "lower_snake") return /^[a-z][a-z0-9]*(?:_[a-z0-9]+)*$/.test(name);
  if (style === "PascalCase") return /^[A-Z][A-Za-z0-9]*$/.test(name);
  if (style === "UPPER_SNAKE") return /^[A-Z][A-Z0-9]*(?:_[A-Z0-9]+)*$/.test(name);
  if (style === "namespace_path") {
    const normalized = name.replaceAll("::", ".");
    if (!normalized.startsWith("std.")) return true;
    const parts = normalized.split(".").slice(1);
    let memberMode = false;
    for (const part of parts) {
      if (!memberMode && /^[a-z][a-z0-9_]*$/.test(part)) continue;
      if (!memberMode && /^[A-Z][A-Za-z0-9]*$/.test(part)) {
        memberMode = true;
        continue;
      }
      if (memberMode && (/^[a-z][a-z0-9_]*$/.test(part) || /^[A-Z][A-Za-z0-9]*$/.test(part))) continue;
      return false;
    }
    return true;
  }
  return true;
}

function referenceSection(file) {
  return /^docs\/reference\/([^/]+)\//.exec(file)?.[1];
}

function specDocumentClass(basename, section) {
  if (basename === "internal.md") return "normative-internal";
  if (section === "project" || basename === "stdlib-selection-and-layering.md") return "policy";
  if (section === "stdlib" && basename !== "language-api-context.md") return "normative";
  if (section === "ecosystem" || section === "plugins") return "draft";
  if (section === "execution" && basename !== "language-implementation.md") return "normative-core";
  if (basename === "README.md") return "overview";
  return "analysis";
}

function namespaceForPath(observed) {
  const normalized = observed.replaceAll("::", ".");
  const root = normalized.split(".")[0];
  if (root === "std") return "std";
  if (root === "internal") return "internal";
  if (["Core", "Platform", "Interop", "Backend"].includes(root)) return "compat";
  return "unknown";
}

function inferDeclarationContext(documentClass, section, owner, heading, explicitPublic) {
  if (documentClass === "normative-internal") return { visibility: "internal", namespaceClass: "internal", normativity: "normative-internal" };
  if (owner.startsWith("std.")) return { visibility: "public", namespaceClass: "std", normativity: "normative" };
  if (section === "plugins") return { visibility: "public", namespaceClass: "plugin", normativity: "draft" };
  if (section === "ecosystem") return { visibility: explicitPublic ? "public" : "unknown", namespaceClass: "package", normativity: "draft" };
  if (documentClass === "normative-core" && (builtinPattern.test(heading) || publicPattern.test(heading) || explicitPublic)) {
    return { visibility: "public", namespaceClass: "built-in", normativity: "normative-core" };
  }
  if (documentClass === "policy") return { visibility: "example-local", namespaceClass: "package", normativity: "policy" };
  return { visibility: "example-local", namespaceClass: "package", normativity: "illustrative" };
}

function scanMarkdown(file) {
  const text = fs.readFileSync(file, "utf8");
  const lines = text.split(/\r?\n/);
  const scanned = [];
  let heading = "";
  let inFence = false;
  let fenceMarker = "";
  let language = "";
  let fenceCount = 0;
  for (let index = 0; index < lines.length; index += 1) {
    const line = lines[index];
    const fence = line.match(/^\s*(```+|~~~+)\s*([^\s`]*)/);
    if (fence) {
      const marker = fence[1][0];
      if (!inFence) {
        inFence = true;
        fenceMarker = marker;
        language = (fence[2] || "plain").toLowerCase();
        fenceCount += 1;
      } else if (marker === fenceMarker) {
        inFence = false;
        fenceMarker = "";
        language = "";
      }
      continue;
    }
    const headingMatch = !inFence && line.match(/^#{1,6}\s+(.+?)\s*#*$/);
    if (headingMatch) heading = headingMatch[1];
    scanned.push({ line: index + 1, text: line, heading, inFence, language });
  }
  return { lines: scanned, lineCount: lines.length - (text.endsWith("\n") ? 1 : 0), fenceCount };
}

function makeOccurrence({ surface, file, line, heading = "", observedName, kind, visibility, normativity, namespaceClass, styleRule, context, owner, canonicalName = null, evidence = null }) {
  const matches = styleMatches(observedName, styleRule);
  let status = "compliant";
  if (context === "historical" || visibility === "example-local") status = "excluded-context";
  else if (namespaceClass === "compat") status = "candidate";
  else if (namespaceClass === "internal") status = visibility === "internal" ? "justified-exception" : "candidate";
  else if (!matches && ["public", "reexported", "unknown"].includes(visibility)) status = "candidate";
  else if (namespaceClass === "built-in") status = "justified-exception";
  else if (["plugin", "package", "unknown"].includes(namespaceClass) && visibility === "public") status = "candidate";
  else if (namespaceClass === "external-abi" && visibility === "public" && !matches) status = "candidate";
  return {
    surface,
    file,
    line,
    heading,
    observedName,
    kind,
    visibility,
    normativity,
    namespaceClass,
    styleRule,
    styleMatches: matches,
    context,
    owner,
    canonicalName,
    status,
    evidence,
  };
}

function extractQualifiedPaths(line) {
  return [...line.matchAll(/\b(?:std|internal|Core|Platform|Interop|Backend)(?:(?:\.|::)[A-Za-z_][A-Za-z0-9_]*)+/g)].map((match) => match[0]);
}

function extractDeclaredPath(line) {
  const match = line.match(/^\s*(module|use|import|open)\s+(::)?([A-Za-z_][A-Za-z0-9_.:]*)/);
  if (!match) return null;
  return { declaration: match[1], observedName: `${match[2] ?? ""}${match[3]}` };
}

function extractSpecOccurrences(specFiles) {
  const occurrences = [];
  const documents = [];
  for (const file of specFiles) {
    const relative = repoRelative(file);
    const page = referencePages.get(relative) ?? relative;
    const basename = path.basename(page);
    const section = referenceSection(page);
    const documentClass = specDocumentClass(basename, section);
    const sectionOwners = { plugins: "plugin", ecosystem: "ecosystem" };
    const owner = ownerByFile[basename] ?? (documentClass === "normative-core" ? "language-core" : sectionOwners[section] ?? "documentation");
    const scanned = scanMarkdown(file);
    documents.push({ file: relative, lines: scanned.lineCount, fences: scanned.fenceCount, class: documentClass, owner });
    for (const row of scanned.lines) {
      const combinedContext = `${row.heading}\n${row.text}`;
      const context = contextClass(combinedContext);
      for (const observedName of extractQualifiedPaths(row.text)) {
        const namespaceClass = namespaceForPath(observedName);
        const canonicalTargets = extractQualifiedPaths(row.text).filter((value) => value.startsWith("std."));
        let visibility = namespaceClass === "internal" ? "internal" : "public";
        if (context === "historical") visibility = "unknown";
        occurrences.push(makeOccurrence({
          surface: "spec",
          file: relative,
          line: row.line,
          heading: row.heading,
          observedName,
          kind: "qualified-path",
          visibility,
          normativity: context === "active" ? documentClass : context,
          namespaceClass,
          styleRule: "namespace_path",
          context,
          owner,
          canonicalName: namespaceClass === "std" ? observedName.replaceAll("::", ".") : canonicalTargets[0]?.replaceAll("::", ".") ?? null,
          evidence: namespaceClass === "compat" ? { canonicalTargets } : null,
        }));
      }

      const declaredPath = row.inFence && row.language === "reml" ? extractDeclaredPath(row.text) : null;
      if (declaredPath && namespaceForPath(declaredPath.observedName) === "unknown") {
        const inferred = inferDeclarationContext(documentClass, section, owner, row.heading, declaredPath.declaration === "module");
        occurrences.push(makeOccurrence({
          surface: "spec",
          file: relative,
          line: row.line,
          heading: row.heading,
          observedName: declaredPath.observedName,
          kind: "module",
          visibility: inferred.visibility,
          normativity: context === "active" ? inferred.normativity : context,
          namespaceClass: inferred.namespaceClass === "std" ? "unknown" : inferred.namespaceClass,
          styleRule: "namespace_path",
          context,
          owner,
          evidence: { declaration: declaredPath.declaration },
        }));
      }

      const declarationSources = row.inFence && row.language === "reml"
        ? [row.text]
        : [...row.text.matchAll(/`([^`]+)`/g)].map((match) => match[1]);
      const declarationPattern = /\b(pub\s+)?(fn|type|trait|effect|operation|const|let|var)\s+([A-Za-z_][A-Za-z0-9_]*)(?:(?:\.|::)([A-Za-z_][A-Za-z0-9_]*))?/g;
      for (const declarationSource of declarationSources) {
      for (const match of declarationSource.matchAll(declarationPattern)) {
        const explicitPublic = Boolean(match[1]);
        const tokenKind = match[2];
        const observedName = match[4] ?? match[3];
        const kind = tokenKind === "fn" && match[4]
          ? "method"
          : ({ fn: "function", type: "type", trait: "trait", effect: "effect", operation: "operation", const: "constant", let: "value", var: "value" })[tokenKind];
        const inferred = inferDeclarationContext(documentClass, section, owner, row.heading, explicitPublic);
        const styleRule = expectedStyle(kind);
        const canonicalName = inferred.namespaceClass === "std"
          ? `${owner}.${match[4] ? `${match[3]}.` : ""}${observedName}`
          : null;
        occurrences.push(makeOccurrence({
          surface: "spec",
          file: relative,
          line: row.line,
          heading: row.heading,
          observedName,
          kind,
          visibility: inferred.visibility,
          normativity: context === "active" ? inferred.normativity : context,
          namespaceClass: inferred.namespaceClass,
          styleRule,
          context,
          owner,
          canonicalName,
        }));
      }
      }

      if (row.inFence && row.language === "reml" && !/\b(fn|type|trait|effect|operation|const|let|var)\b/.test(row.text)) {
        const field = row.text.match(/^\s*(?:pub\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*:\s*[^:=]/);
        if (field) {
          const inferred = inferDeclarationContext(documentClass, section, owner, row.heading, /\bpub\b/.test(row.text));
          occurrences.push(makeOccurrence({
            surface: "spec",
            file: relative,
            line: row.line,
            heading: row.heading,
            observedName: field[1],
            kind: "field",
            visibility: inferred.visibility,
            normativity: context === "active" ? inferred.normativity : context,
            namespaceClass: inferred.namespaceClass,
            styleRule: "lower_snake",
            context,
            owner,
          }));
        }
      }

      for (const match of row.text.matchAll(/@([A-Za-z_][A-Za-z0-9_]*)/g)) {
        const inferred = inferDeclarationContext(documentClass, section, owner, row.heading, false);
        if (documentClass === "policy" || documentClass === "normative-core") {
          inferred.visibility = "public";
          inferred.namespaceClass = "built-in";
        }
        occurrences.push(makeOccurrence({
          surface: "spec",
          file: relative,
          line: row.line,
          heading: row.heading,
          observedName: match[1],
          kind: "attribute",
          visibility: inferred.visibility,
          normativity: context === "active" ? inferred.normativity : context,
          namespaceClass: inferred.namespaceClass,
          styleRule: "lower_snake",
          context,
          owner,
        }));
      }
    }
  }
  return { occurrences, documents };
}

function exampleContext(file) {
  const relative = repoRelative(file);
  if (/\/(deprecated_aliases|spec-gap-closure|(?:cases|tests)\/matrix)\//.test(`/${relative}`)) return "compat";
  if (["tests/conformance/documents/", "tests/compatibility/documents/", "compiler/frontend/tests/regression/documents/"].some((prefix) => relative.startsWith(prefix))) return "illustrative";
  return "active";
}

function extractTextSurface(files, surface) {
  const occurrences = [];
  for (const file of files) {
    const relative = repoRelative(file);
    const lines = fs.readFileSync(file, "utf8").split(/\r?\n/);
    const fileContext = surface === "example" ? exampleContext(file) : "active";
    lines.forEach((line, index) => {
      const context = contextClass(line) === "active" ? fileContext : contextClass(line);
      for (const observedName of extractQualifiedPaths(line)) {
        const namespaceClass = namespaceForPath(observedName);
        const activePublic = surface === "guide" || context === "active";
        occurrences.push(makeOccurrence({
          surface,
          file: relative,
          line: index + 1,
          observedName,
          kind: "qualified-path",
          visibility: activePublic ? "public" : "unknown",
          normativity: context,
          namespaceClass,
          styleRule: "namespace_path",
          context,
          owner: surface === "guide" ? "guide-owner" : "example-owner",
          canonicalName: namespaceClass === "std" ? observedName.replaceAll("::", ".") : null,
        }));
      }
      const declaredPath = extractDeclaredPath(line);
      if (declaredPath && namespaceForPath(declaredPath.observedName) === "unknown") {
        occurrences.push(makeOccurrence({
          surface,
          file: relative,
          line: index + 1,
          observedName: declaredPath.observedName,
          kind: "module",
          visibility: surface === "guide" ? "unknown" : "example-local",
          normativity: context,
          namespaceClass: "package",
          styleRule: "namespace_path",
          context,
          owner: surface === "guide" ? "guide-owner" : "example-owner",
          evidence: { declaration: declaredPath.declaration },
        }));
      }
      for (const match of line.matchAll(/\b(pub\s+)?fn\s+([a-z_][A-Za-z0-9_]*[A-Z][A-Za-z0-9_]*)/g)) {
        occurrences.push(makeOccurrence({
          surface,
          file: relative,
          line: index + 1,
          observedName: match[2],
          kind: "function",
          visibility: match[1] ? "public" : "example-local",
          normativity: context,
          namespaceClass: "package",
          styleRule: "lower_snake",
          context,
          owner: surface === "guide" ? "guide-owner" : "example-owner",
        }));
      }
    });
  }
  return occurrences;
}

function extractSchemaFields(schemaFiles) {
  const occurrences = [];
  for (const file of schemaFiles) {
    const basename = path.basename(file);
    const relative = repoRelative(file);
    let schema;
    try {
      schema = JSON.parse(fs.readFileSync(file, "utf8"));
    } catch {
      continue;
    }
    function visit(value, pointer) {
      if (!value || typeof value !== "object") return;
      if (value.properties && typeof value.properties === "object") {
        for (const name of Object.keys(value.properties)) {
          occurrences.push(makeOccurrence({
            surface: "schema",
            file: relative,
            line: null,
            heading: pointer,
            observedName: name,
            kind: "schema-field",
            visibility: "public",
            normativity: "structured-contract",
            namespaceClass: "external-abi",
            styleRule: "lower_snake",
            context: "active",
            owner: schemaOwner[basename] ?? "schema-owner-unknown",
            evidence: { jsonPointer: `${pointer}/properties/${name}` },
          }));
        }
      }
      for (const [key, child] of Object.entries(value)) {
        if (key === "properties") {
          for (const [name, property] of Object.entries(child)) visit(property, `${pointer}/properties/${name}`);
        } else if (typeof child === "object") visit(child, `${pointer}/${key}`);
      }
    }
    visit(schema, "#");
  }
  return occurrences;
}

function extractImplementationPaths(files) {
  const occurrences = [];
  for (const file of files) {
    const relative = repoRelative(file);
    let text;
    try {
      text = fs.readFileSync(file, "utf8");
    } catch {
      continue;
    }
    text.split(/\r?\n/).forEach((line, index) => {
      for (const observedName of extractQualifiedPaths(line)) {
        const namespaceClass = namespaceForPath(observedName);
        occurrences.push({
          surface: "implementation",
          file: relative,
          line: index + 1,
          heading: "",
          observedName,
          kind: "qualified-path",
          visibility: "unknown",
          normativity: "implementation",
          namespaceClass,
          styleRule: "namespace_path",
          styleMatches: styleMatches(observedName, "namespace_path"),
          context: contextClass(line),
          owner: "implementation-evidence",
          canonicalName: namespaceClass === "std" ? observedName.replaceAll("::", ".") : null,
          status: "evidence-only",
          evidence: null,
        });
      }
    });
  }
  return occurrences;
}

function applyReviewedCandidates(occurrences) {
  if (!fs.existsSync(reviewFile)) return { reviewed: 0, invalidIds: [], missingRequired: [] };
  const review = JSON.parse(fs.readFileSync(reviewFile, "utf8"));
  const byId = new Map(occurrences.map((item) => [item.id, item]));
  const invalidIds = [];
  const missingRequired = [];
  let reviewed = 0;
  function ruleMatches(occurrence, match) {
    for (const [key, expected] of Object.entries(match ?? {})) {
      if (key.endsWith("Pattern")) {
        const field = key.slice(0, -"Pattern".length);
        if (!new RegExp(expected).test(String(occurrence[field] ?? ""))) return false;
      } else if (Array.isArray(expected)) {
        if (!expected.includes(occurrence[key])) return false;
      } else if (occurrence[key] !== expected) {
        return false;
      }
    }
    return true;
  }
  for (const occurrence of occurrences) {
    if (occurrence.status !== "candidate") continue;
    const rule = (review.rules ?? []).find((entry) => ruleMatches(occurrence, entry.match));
    if (!rule) continue;
    if (!rule.disposition || !rule.reason || !rule.owner) {
      missingRequired.push(rule.id ?? occurrence.id);
      continue;
    }
    occurrence.review = { ruleId: rule.id, disposition: rule.disposition, reason: rule.reason, owner: rule.owner, findingId: rule.findingId ?? null };
    occurrence.status = rule.disposition;
    reviewed += 1;
  }
  for (const entry of review.reviews ?? []) {
    const occurrence = byId.get(entry.occurrenceId);
    if (!occurrence) {
      invalidIds.push(entry.occurrenceId);
      continue;
    }
    if (!entry.disposition || !entry.reason || !entry.owner) {
      missingRequired.push(entry.occurrenceId);
      continue;
    }
    occurrence.review = entry;
    occurrence.status = entry.disposition;
    reviewed += 1;
  }
  return { reviewed, invalidIds, missingRequired };
}

function loadFindings() {
  if (!fs.existsSync(findingsFile)) return { findings: [], parseErrors: [] };
  const findings = [];
  const parseErrors = [];
  fs.readFileSync(findingsFile, "utf8").split(/\r?\n/).forEach((line, index) => {
    if (!line.trim()) return;
    try {
      findings.push(JSON.parse(line));
    } catch (error) {
      parseErrors.push(`line ${index + 1}: ${error.message}`);
    }
  });
  return { findings, parseErrors };
}

function buildRecords(occurrences) {
  const grouped = new Map();
  for (const occurrence of occurrences) {
    if (occurrence.surface === "implementation") continue;
    const ownerKey = occurrence.owner ?? "unknown";
    const canonicalKey = occurrence.canonicalName ?? occurrence.observedName;
    const key = `${ownerKey}\u0000${occurrence.kind}\u0000${canonicalKey}`;
    if (!grouped.has(key)) grouped.set(key, []);
    grouped.get(key).push(occurrence);
  }
  const records = [...grouped.entries()].sort(([left], [right]) => naturalSort(left, right)).map(([, items], index) => {
    const first = items[0];
    const statuses = new Set(items.map((item) => item.status));
    let status = "compliant";
    if (statuses.has("violation")) status = "violation";
    else if (statuses.has("needs-decision")) status = "needs-decision";
    else if (statuses.has("candidate")) status = "candidate";
    else if (statuses.has("justified-exception")) status = "justified-exception";
    else if ([...statuses].every((item) => item === "excluded-context")) status = "excluded-context";
    return {
      id: `API-NAME-${String(index + 1).padStart(6, "0")}`,
      observedName: first.observedName,
      canonicalName: first.canonicalName,
      kind: first.kind,
      visibility: first.visibility,
      normativity: first.normativity,
      canonicalOwner: first.owner,
      namespaceClass: first.namespaceClass,
      styleRule: first.styleRule,
      status,
      occurrenceIds: items.map((item) => item.id),
    };
  });
  return records;
}

function markdownSummary(summary, records, candidates) {
  const bySurface = Object.entries(summary.bySurface).map(([key, value]) => `| ${key} | ${value} |`).join("\n");
  const byStatus = Object.entries(summary.byStatus).map(([key, value]) => `| ${key} | ${value} |`).join("\n");
  return `# API命名・namespace抽出結果\n\n生成日時: ${summary.generatedAt}\n\n## Coverage\n\n- spec文書: ${summary.specDocuments}\n- spec fence: ${summary.specFences}\n- occurrence: ${summary.occurrences}\n- API record: ${summary.records}\n- candidate occurrence: ${summary.candidateOccurrences}\n- legacy occurrence: ${summary.legacyOccurrences}\n- style mismatch occurrence: ${summary.styleMismatchOccurrences}\n\n## Surface\n\n| surface | occurrence |\n| --- | ---: |\n${bySurface}\n\n## Status\n\n| status | occurrence |\n| --- | ---: |\n${byStatus}\n\n## Candidate preview\n\n| occurrence | source | kind | name | namespace | status |\n| --- | --- | --- | --- | --- | --- |\n${candidates.slice(0, 200).map((item) => `| ${item.id} | \`${item.file}:${item.line ?? "-"}\` | ${item.kind} | \`${item.observedName}\` | ${item.namespaceClass} | ${item.status} |`).join("\n")}\n\n## API record preview\n\n| API | kind | canonical owner | name | status |\n| --- | --- | --- | --- | --- |\n${records.slice(0, 200).map((item) => `| ${item.id} | ${item.kind} | ${item.canonicalOwner} | \`${item.canonicalName ?? item.observedName}\` | ${item.status} |`).join("\n")}\n`;
}

const { outputDir, check } = parseArgs(process.argv.slice(2));
const specFiles = chapterPaths(repoRoot).sort(naturalSort);
const { occurrences: specOccurrences, documents } = extractSpecOccurrences(specFiles);

const { rules } = JSON.parse(fs.readFileSync(path.join(repoRoot, "tests/examples/catalog.json"), "utf8"));
const exampleRoots = inputRoots({ rules });
const exampleFiles = exampleRoots.flatMap((root) => walk(path.join(repoRoot, root),
  (file) => file.endsWith(".reml"), new Set(["target", "node_modules"]))).sort(naturalSort);
const guideFiles = walk(path.join(repoRoot, "docs/guides"), (file) => file.endsWith(".md")).sort(naturalSort);
const schemaFiles = schemaPaths(repoRoot).sort(naturalSort);
const implementationFiles = ["compiler", "runtime", "libraries/std", "tools", "dev"].flatMap((root) => walk(
  path.join(repoRoot, root),
  (file) => /\.(?:rs|c|h|mjs|js|ts|py|toml|json)$/.test(file),
  new Set(["target", "node_modules", ".git", "dist"]),
)).sort(naturalSort);

const occurrences = [
  ...specOccurrences,
  ...extractTextSurface(exampleFiles, "example"),
  ...extractTextSurface(guideFiles, "guide"),
  ...extractSchemaFields(schemaFiles),
  ...extractImplementationPaths(implementationFiles),
].sort((left, right) => naturalSort(`${left.surface}\u0000${left.file}\u0000${String(left.line).padStart(8, "0")}\u0000${left.kind}\u0000${left.observedName}`, `${right.surface}\u0000${right.file}\u0000${String(right.line).padStart(8, "0")}\u0000${right.kind}\u0000${right.observedName}`));

occurrences.forEach((item, index) => { item.id = `API-OCC-${String(index + 1).padStart(6, "0")}`; });
const reviewResult = applyReviewedCandidates(occurrences);
const findingResult = loadFindings();
const records = buildRecords(occurrences);
const candidates = occurrences.filter((item) => item.status === "candidate");
const adjudicatedIssues = occurrences.filter((item) => item.status === "needs-decision" || item.status === "violation");
const bySurface = {};
const byStatus = {};
for (const item of occurrences) {
  bySurface[item.surface] = (bySurface[item.surface] ?? 0) + 1;
  byStatus[item.status] = (byStatus[item.status] ?? 0) + 1;
}

const summary = {
  generatedAt: timestamp(),
  baselineHead: "3914f72a4cec6366cc9e0cac7e05ed1fd472b982",
  specDocuments: documents.length,
  specLines: documents.reduce((sum, item) => sum + item.lines, 0),
  specFences: documents.reduce((sum, item) => sum + item.fences, 0),
  exampleFiles: exampleFiles.length,
  guideFiles: guideFiles.length,
  schemaFiles: schemaFiles.length,
  implementationFiles: implementationFiles.length,
  occurrences: occurrences.length,
  records: records.length,
  candidateOccurrences: candidates.length,
  violationOccurrences: adjudicatedIssues.filter((item) => item.status === "violation").length,
  needsDecisionOccurrences: adjudicatedIssues.filter((item) => item.status === "needs-decision").length,
  legacyOccurrences: occurrences.filter((item) => item.namespaceClass === "compat").length,
  styleMismatchOccurrences: occurrences.filter((item) => !item.styleMatches).length,
  bySurface,
  byStatus,
  review: reviewResult,
  formalFindings: findingResult.findings.length,
};

fs.mkdirSync(outputDir, { recursive: true });
fs.writeFileSync(path.join(outputDir, "source-inventory.json"), `${JSON.stringify({ generatedAt: summary.generatedAt, documents, examples: exampleFiles.map(repoRelative), guides: guideFiles.map(repoRelative), schemas: schemaFiles.map(repoRelative) }, null, 2)}\n`);
fs.writeFileSync(path.join(outputDir, "api-occurrences.json"), `${JSON.stringify({ generatedAt: summary.generatedAt, occurrences }, null, 2)}\n`);
fs.writeFileSync(path.join(outputDir, "api-surface-inventory.json"), `${JSON.stringify({ generatedAt: summary.generatedAt, records }, null, 2)}\n`);
fs.writeFileSync(path.join(outputDir, "candidate-occurrences.jsonl"), candidates.map((item) => JSON.stringify(item)).join("\n") + (candidates.length ? "\n" : ""));
fs.writeFileSync(path.join(outputDir, "adjudicated-issues.jsonl"), adjudicatedIssues.map((item) => JSON.stringify(item)).join("\n") + (adjudicatedIssues.length ? "\n" : ""));
fs.writeFileSync(path.join(outputDir, "implementation-occurrences.json"), `${JSON.stringify({ generatedAt: summary.generatedAt, occurrences: occurrences.filter((item) => item.surface === "implementation") }, null, 2)}\n`);
fs.writeFileSync(path.join(outputDir, "summary.json"), `${JSON.stringify(summary, null, 2)}\n`);
fs.writeFileSync(path.join(outputDir, "summary.md"), markdownSummary(summary, records, candidates));

console.log(JSON.stringify(summary, null, 2));

if (check) {
  const failures = [];
  // 総件数だけでは、ある章の欠落を別の章の追加で相殺できてしまう。
  const coverage = JSON.parse(fs.readFileSync(path.join(scriptDir, "document-coverage.json"), "utf8"));
  const current = new Map(documents.map(({ file, fences }) => [file, fences]));
  for (const file of new Set([...current.keys(), ...Object.keys(coverage)])) {
    if (current.get(file) !== coverage[file]) {
      failures.push(`${file}: コードブロック ${current.get(file) ?? "原稿なし"}、記録 ${coverage[file] ?? "未登録"}`);
    }
  }
  const missingFields = occurrences.filter((item) => !item.id || !item.surface || !item.file || !item.observedName || !item.kind || !item.namespaceClass || !item.styleRule || !item.status);
  if (missingFields.length) failures.push(`occurrence required fields missing=${missingFields.length}`);
  if (reviewResult.invalidIds.length) failures.push(`review invalid ids=${reviewResult.invalidIds.length}`);
  if (reviewResult.missingRequired.length) failures.push(`review required fields missing=${reviewResult.missingRequired.length}`);
  if (fs.existsSync(reviewFile) && candidates.length) failures.push(`unreviewed candidates=${candidates.length}`);
  if (findingResult.parseErrors.length) failures.push(`finding JSON parse errors=${findingResult.parseErrors.length}`);
  const findingIds = new Set(findingResult.findings.map((item) => item.id));
  const duplicateFindingIds = findingResult.findings.filter((item, index, all) => all.findIndex((other) => other.id === item.id) !== index);
  if (duplicateFindingIds.length) failures.push(`duplicate finding ids=${duplicateFindingIds.length}`);
  const missingFindingFields = findingResult.findings.filter((item) =>
    !item.id || !item.status || !item.severity || !item.class || !Array.isArray(item.api_ids) || !item.api_ids.length ||
    !item.spec_owner || !Array.isArray(item.source) || !item.source.length || !Array.isArray(item.expected_name) ||
    !item.expected_name.length || !item.proposed_action || !item.verification
  );
  if (missingFindingFields.length) failures.push(`finding required fields missing=${missingFindingFields.length}`);
  const danglingFindingReferences = occurrences.filter((item) => item.review?.findingId && !findingIds.has(item.review.findingId));
  if (danglingFindingReferences.length) failures.push(`dangling finding references=${danglingFindingReferences.length}`);
  const unmappedViolations = occurrences.filter((item) => item.status === "violation" && !item.review?.findingId);
  if (unmappedViolations.length) failures.push(`violations without formal finding=${unmappedViolations.length}`);
  if (!findingResult.findings.length) failures.push("formal findings=0");
  if (failures.length) {
    for (const failure of failures) console.error(`FAIL ${failure}`);
    process.exit(1);
  }
}
