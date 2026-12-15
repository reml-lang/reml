#!/usr/bin/env node

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { japaneseSource, sourceKey } from "../readme.mjs";
import { githubSlug } from "../docs_link_integrity/heading.mjs";
import { chapterPaths, languageSpecDirectory, referenceChapters, referenceDirectory } from "./document_paths.mjs";

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(scriptDir, "../../..");
const indexPaths = [languageSpecDirectory, referenceDirectory].map((directory) => `${directory}/README.md`);
const references = referenceChapters(repoRoot);
const chapterName = (file) => references.get(file) ?? file;

function usage() {
  console.error("usage: node dev/scripts/spec_audit/audit.mjs [--output-dir <path>] [--check]");
}

function parseArgs(argv) {
  let outputDir = null;
  let check = false;
  for (let i = 0; i < argv.length; i += 1) {
    if (argv[i] === "--output-dir") {
      if (!argv[i + 1]) {
        usage();
        process.exit(2);
      }
      outputDir = path.resolve(repoRoot, argv[i + 1]);
      i += 1;
    } else if (argv[i] === "--check") {
      check = true;
    } else {
      usage();
      process.exit(2);
    }
  }
  return { outputDir, check };
}

function relativeRepo(filePath) {
  return path.relative(repoRoot, filePath).split(path.sep).join("/");
}

function naturalSort(left, right) {
  return left.localeCompare(right, "en", { numeric: true });
}

function headingAnchor(raw, occurrences) {
  const base = githubSlug(raw);
  const count = occurrences.get(base) ?? 0;
  occurrences.set(base, count + 1);
  return count === 0 ? base : `${base}-${count}`;
}

function scanMarkdown(filePath) {
  const text = fs.readFileSync(japaneseSource(filePath), "utf8");
  const lines = text.split(/\r?\n/);
  const headings = [];
  const anchors = new Set();
  const anchorOccurrences = new Map();
  const metadata = [];
  const fences = [];
  const links = [];
  let inFence = false;
  let fenceMarker = null;

  lines.forEach((line, index) => {
    const lineNumber = index + 1;
    const fenceMatch = line.match(/^\s*(```+|~~~+)\s*([^\s`]*)/);
    if (fenceMatch) {
      const marker = fenceMatch[1][0];
      if (!inFence) {
        inFence = true;
        fenceMarker = marker;
        fences.push({ line: lineNumber, language: fenceMatch[2] || "" });
      } else if (marker === fenceMarker) {
        inFence = false;
        fenceMarker = null;
      }
      return;
    }
    if (inFence) return;

    for (const match of line.matchAll(/<(?:a|span)\s+(?:name|id)=["']([^"']+)["']/g)) {
      anchors.add(match[1]);
    }

    const headingMatch = line.match(/^(#{1,6})\s+(.+?)\s*#*\s*$/);
    if (headingMatch) {
      const explicitAnchorMatch = headingMatch[2].match(/\s+\{#([^}]+)\}\s*$/);
      const heading = explicitAnchorMatch
        ? headingMatch[2].slice(0, explicitAnchorMatch.index).trim()
        : headingMatch[2];
      const anchor = headingAnchor(heading, anchorOccurrences);
      headings.push({ level: headingMatch[1].length, text: heading, anchor, line: lineNumber });
      anchors.add(anchor);
      if (explicitAnchorMatch) anchors.add(explicitAnchorMatch[1]);
    }

    const metadataMatch = line.match(/^\|\s*([^|]+?)\s*\|\s*([^|]+?)\s*\|\s*$/);
    if (metadataMatch && !/^[-: ]+$/.test(metadataMatch[1])) {
      metadata.push({ key: metadataMatch[1].trim(), value: metadataMatch[2].trim(), line: lineNumber });
    }

    const linkPattern = /!?\[([^\]]*)\]\(([^)]+)\)/g;
    for (const match of line.matchAll(linkPattern)) {
      let target = match[2].trim();
      if (target.startsWith("<")) {
        const closing = target.indexOf(">");
        target = closing >= 0 ? target.slice(1, closing) : target.slice(1);
      } else {
        target = target.split(/\s+["']/)[0];
      }
      links.push({ label: match[1], target, line: lineNumber });
    }
  });

  return {
    file: relativeRepo(filePath),
    lines: lines.length - (text.endsWith("\n") ? 1 : 0),
    title: headings.find((heading) => heading.level === 1)?.text ?? null,
    topLevelHeadingCount: headings.filter((heading) => heading.level === 1).length,
    headings,
    anchors,
    metadata,
    fences,
    links,
  };
}

function splitTarget(target) {
  const hashIndex = target.indexOf("#");
  if (hashIndex === -1) return { filePart: target, fragment: "" };
  return { filePart: target.slice(0, hashIndex), fragment: target.slice(hashIndex + 1) };
}

function safeDecode(value) {
  try {
    return decodeURIComponent(value);
  } catch {
    return value;
  }
}

function findingCandidate(sequence, severity, findingClass, source, summary, evidence) {
  return {
    id: `SPEC-CONSIST-CAND-${String(sequence).padStart(4, "0")}`,
    status: "candidate",
    severity,
    class: findingClass,
    "owner-domain": "documentation-structure",
    source,
    summary,
    evidence,
    "expected-owner": null,
    "proposed-action": "triage",
    verification: "node dev/scripts/spec_audit/audit.mjs --check",
  };
}

function ownerCandidate(file) {
  const basename = path.basename(chapterName(file));
  const owners = {
    "README.md": "仕様目次・ナビゲーション",
    "reml-ecosystem-analysis.md": "非規範のエコシステム分析（配置要判断）",
    "overview.md": "Reml 全体 overview",
    "project-purpose.md": "プロジェクト目的・全体判断原則",
    "glossary.md": "仕様横断用語",
    "code-style-guide.md": "Reml コードスタイル",
    "0-4-documentation-comments.md": "ドキュメントコメント",
    "stdlib-selection-and-layering.md": "stdlib 選定・層・命名原則",
    "source-text.md": "字句・ソース位置",
    "modules.md": "モジュール・名前解決",
    "values-and-types.md": "値・型",
    "text-and-unicode.md": "Unicode 文字モデル",
    "expressions.md": "式・評価",
    "patterns.md": "パターン・網羅性",
    "type-inference.md": "型推論",
    "traits.md": "トレイト",
    "bindings-and-ownership.md": "束縛・所有権",
    "failure-and-cleanup.md": "失敗と後始末",
    "effects.md": "効果・権限",
    "suspended-computation.md": "非同期・ジェネレータ",
    "attributes.md": "属性契約",
    "comptime.md": "コンパイル時評価",
    "native-interop.md": "ネイティブ連携",
    "tests.md": "第一級テスト",
    "dsl.md": "DSL の公開と拡張",
    "grammar.md": "形式文法",
    "language-implementation.md": "処理系と成果物の契約",
    "language-api-context.md": "標準 API と実行契約の補足",
    "stdlib-overview.md": "stdlib 章構造・移行地図",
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
    "internal.md": "internal 実装層",
    "ecosystem-overview.md": "エコシステム overview",
    "3-0-ecosystem-integration-plan.md": "エコシステム統合計画（規範性要判断）",
    "package-manager-cli.md": "package manager CLI",
    "registry-distribution.md": "registry・配布",
    "developer-toolchain.md": "開発者 toolchain",
    "community-content.md": "community content",
    "roadmap-metrics.md": "roadmap・metrics",
    "risk-governance.md": "risk・governance",
    "official-plugins-overview.md": "公式 plugin overview",
    "system-plugin.md": "System Capability plugin",
    "process-plugin.md": "Process Capability plugin",
    "memory-plugin.md": "Memory Capability plugin",
    "signal-plugin.md": "Signal Capability plugin",
    "hardware-plugin.md": "Hardware Capability plugin",
    "realtime-plugin.md": "RealTime Capability plugin",
    "core-parse-plugin.md": "Parse plugin 固有契約",
    "extension-plugin-runtime.md": "拡張 plugin 共通 runtime 契約",
  };
  return owners[basename] ?? "未定";
}

function documentRole(document) {
  const page = chapterName(document.file);
  const basename = path.basename(page);
  if (basename === "README.md") return "index";
  if (basename === "reml-ecosystem-analysis.md") return "analysis";
  if (basename.endsWith("overview.md")) return "overview";
  if (basename.includes("integration-plan")) return "plan-in-spec";
  if (basename === "internal.md") return "internal-spec";
  if (page.startsWith(`${referenceDirectory}/ecosystem/`) || page.startsWith(`${referenceDirectory}/plugins/`)) return "draft-family";
  if (page.startsWith(`${referenceDirectory}/project/`) || basename === "stdlib-selection-and-layering.md" || basename === "0-4-documentation-comments.md") return "policy/reference";
  return "specification";
}

function renderInventory(result) {
  const lines = [
    "# 言語仕様書・参照資料の文書台帳",
    "",
    `生成日時: ${result.generatedAt}`,
    `対象: \`${result.scope}\``,
    "",
    "本台帳の `owner 候補` は監査開始時の routing であり、正準性の確定結果ではない。`machine-scanned` は構造抽出が完了したことだけを示し、意味監査完了を意味しない。",
    "",
    "| 監査 ID | 文書 | 役割 | status 宣言 | owner 候補 | 行 | `reml` 例 | リンク | 状態 |",
    "| --- | --- | --- | --- | --- | ---: | ---: | ---: | --- |",
  ];
  result.documents.forEach((document, index) => {
    const status = document.statusDeclarations.length > 0
      ? [...new Set(document.statusDeclarations.map((entry) => entry.value))].join(" / ")
      : "未宣言";
    const remlFences = document.fences.filter((fence) => fence.language === "reml").length;
    lines.push(
      `| SPEC-DOC-${String(index + 1).padStart(3, "0")} | \`${document.file}\` | ${documentRole(document)} | ${status.replaceAll("|", "\\|")} | ${ownerCandidate(document.file)} | ${document.lines} | ${remlFences} | ${document.links.length} | machine-scanned |`,
    );
  });
  lines.push(
    "",
    "## 集計",
    "",
    `- 文書: ${result.summary.documents} / 49`,
    `- 総行数: ${result.summary.lines}`,
    `- \`reml\` コードブロック: ${result.documents.reduce((sum, document) => sum + document.fences.filter((fence) => fence.language === "reml").length, 0)}`,
    `- metadata 上の status 未宣言文書: ${result.documents.filter((document) => document.statusDeclarations.length === 0).length}`,
    "- 意味監査状態: 0 / 49 audited（Phase 2 以降で更新）",
    "",
  );
  return `${lines.join("\n")}\n`;
}

function renderSummary(result) {
  const statuses = new Map();
  const languages = new Map();
  for (const document of result.documents) {
    for (const row of document.metadata.filter((entry) => entry.key === "ステータス")) {
      statuses.set(row.value, (statuses.get(row.value) ?? 0) + 1);
    }
    for (const fence of document.fences) {
      languages.set(fence.language || "(none)", (languages.get(fence.language || "(none)") ?? 0) + 1);
    }
  }

  const lines = [
    "# 言語仕様書・参照資料の機械監査",
    "",
    `生成日時: ${result.generatedAt}`,
    `基準ディレクトリ: \`${result.scope}\``,
    "",
    "## 集計",
    "",
    "| 項目 | 件数 |",
    "| --- | ---: |",
    `| 文書 | ${result.summary.documents} |`,
    `| 総行数 | ${result.summary.lines} |`,
    `| 見出し | ${result.summary.headings} |`,
    `| コードブロック | ${result.summary.fences} |`,
    `| Markdown リンク | ${result.summary.links} |`,
    `| 内部リンク | ${result.summary.internalLinks} |`,
    `| 参照先なし | ${result.summary.missingTargets} |`,
    `| アンカー不一致 | ${result.summary.missingAnchors} |`,
    `| 個人環境の絶対パス | ${result.summary.nonportableAbsoluteLinks} |`,
    `| README 未掲載の本文系文書 | ${result.summary.readmeOmissions} |`,
    `| 重複章番号 | ${result.summary.duplicateChapterPrefixes} |`,
    `| Finding 候補 | ${result.findingCandidates.length} |`,
    "",
    "## ステータス宣言",
    "",
    "| 値 | 箇所数 |",
    "| --- | ---: |",
    ...[...statuses.entries()].sort((a, b) => naturalSort(a[0], b[0])).map(([value, count]) => `| ${value} | ${count} |`),
    "",
    "## コードブロック言語",
    "",
    "| 言語 | 開始 fence 数 |",
    "| --- | ---: |",
    ...[...languages.entries()].sort((a, b) => b[1] - a[1]).map(([value, count]) => `| ${value} | ${count} |`),
    "",
    "## Finding 候補",
    "",
    "この一覧は自動抽出候補であり、人手 triage 後に正式な `findings.jsonl` へ昇格する。",
    "",
    "| ID | 優先度 | 分類 | 発生箇所 | 要約 |",
    "| --- | --- | --- | --- | --- |",
    ...result.findingCandidates.map((finding) => `| ${finding.id} | ${finding.severity} | ${finding.class} | \`${finding.source}\` | ${finding.summary.replaceAll("|", "\\|")} |`),
    "",
  ];
  return `${lines.join("\n")}\n`;
}

const { outputDir, check } = parseArgs(process.argv.slice(2));
const files = [
  ...chapterPaths(repoRoot),
  ...indexPaths.map((file) => path.join(repoRoot, file)),
].sort(naturalSort);

const documents = files.map(scanMarkdown);
const documentByAbsolutePath = new Map(
  documents.map((document) => [path.resolve(repoRoot, document.file), document]),
);
const linkResults = [];
const candidates = [];
let candidateSequence = 1;

for (const document of documents) {
  const sourceAbsolute = path.resolve(repoRoot, document.file);
  for (const link of document.links) {
    const target = link.target;
    if (/^(https?:|mailto:|tel:)/i.test(target)) {
      linkResults.push({ ...link, source: document.file, kind: "external", valid: true });
      continue;
    }

    const { filePart, fragment } = splitTarget(target);
    const decodedFilePart = safeDecode(filePart);
    const isAbsolute = path.isAbsolute(decodedFilePart);
    const targetAbsolute = decodedFilePart
      ? isAbsolute
        ? path.resolve(decodedFilePart)
        : path.resolve(path.dirname(sourceAbsolute), decodedFilePart)
      : sourceAbsolute;
    const exists = fs.existsSync(targetAbsolute);
    let anchorValid = true;
    if (exists && fragment) {
      const targetDocument = documentByAbsolutePath.get(sourceKey(targetAbsolute));
      if (targetDocument) anchorValid = targetDocument.anchors.has(safeDecode(fragment).toLowerCase());
    }

    const result = {
      ...link,
      source: document.file,
      kind: isAbsolute ? "absolute-internal" : "relative-internal",
      resolvedTarget: relativeRepo(targetAbsolute),
      exists,
      anchorValid,
      valid: exists && anchorValid && !isAbsolute,
    };
    linkResults.push(result);

    const source = `${document.file}:${link.line}`;
    if (!exists) {
      candidates.push(
        findingCandidate(candidateSequence, "P2", "stale-reference", source, `参照先 \`${target}\` が存在しない`, result),
      );
      candidateSequence += 1;
    } else if (!anchorValid) {
      candidates.push(
        findingCandidate(candidateSequence, "P2", "stale-reference", source, `アンカー \`${target}\` が参照先に存在しない`, result),
      );
      candidateSequence += 1;
    }
    if (isAbsolute) {
      candidates.push(
        findingCandidate(candidateSequence, "P2", "nonportable-reference", source, `個人環境の絶対パス \`${target}\` を参照している`, result),
      );
      candidateSequence += 1;
    }
  }
}

for (const indexPath of indexPaths) {
  const directory = path.dirname(indexPath);
  const index = documents.find((document) => document.file === indexPath);
  const linkedFiles = new Set(index.links.map((link) =>
    sourceKey(path.posix.join(directory, safeDecode(splitTarget(link.target).filePart)))
  ));
  const chapters = documents.filter((document) =>
    chapterName(document.file).startsWith(`${directory}/`) && document.file !== indexPath
  );
  for (const chapter of chapters) {
    if (linkedFiles.has(chapter.file)) continue;
    candidates.push(findingCandidate(
      candidateSequence,
      "P2",
      "omission",
      indexPath,
      `本文系文書 \`${chapter.file}\` が目次に掲載されていない`,
      { missingDocument: chapter.file },
    ));
    candidateSequence += 1;
  }
}

const chapterGroups = new Map();
for (const document of documents) {
  const basename = path.basename(document.file);
  const match = basename.match(/^(\d+-\d+)-/);
  if (!match) continue;
  const group = chapterGroups.get(match[1]) ?? [];
  group.push(document.file);
  chapterGroups.set(match[1], group);
}
for (const [prefix, files] of chapterGroups.entries()) {
  if (files.length < 2) continue;
  candidates.push(
    findingCandidate(
      candidateSequence,
      "P2",
      "ambiguity",
      files.join(", "),
      `章番号 \`${prefix}\` が ${files.length} 文書で重複している`,
      { prefix, files },
    ),
  );
  candidateSequence += 1;
}

const summary = {
  documents: documents.length,
  lines: documents.reduce((sum, document) => sum + document.lines, 0),
  headings: documents.reduce((sum, document) => sum + document.headings.length, 0),
  fences: documents.reduce((sum, document) => sum + document.fences.length, 0),
  links: linkResults.length,
  internalLinks: linkResults.filter((link) => link.kind !== "external").length,
  missingTargets: linkResults.filter((link) => link.kind !== "external" && !link.exists).length,
  missingAnchors: linkResults.filter((link) => link.exists && !link.anchorValid).length,
  nonportableAbsoluteLinks: linkResults.filter((link) => link.kind === "absolute-internal").length,
  readmeOmissions: candidates.filter((finding) => finding.class === "omission").length,
  duplicateChapterPrefixes: [...chapterGroups.values()].filter((files) => files.length > 1).length,
};

const serializableDocuments = documents.map(({ anchors, ...document }) => ({
  ...document,
  statusDeclarations: document.metadata.filter((entry) => entry.key === "ステータス"),
  canonicalNameDeclarations: document.metadata.filter((entry) => entry.key === "正準名"),
  dependencyDeclarations: document.metadata.filter((entry) => entry.key === "依存モジュール"),
  crossReferenceDeclarations: document.metadata.filter((entry) => entry.key === "相互参照"),
}));

const result = {
  generatedAt: process.env.SOURCE_DATE_EPOCH
    ? new Date(Number(process.env.SOURCE_DATE_EPOCH) * 1000).toISOString()
    : new Date().toISOString(),
  scope: "言語仕様書と参照資料の目次・本文",
  summary,
  documents: serializableDocuments,
  links: linkResults,
  findingCandidates: candidates,
};

if (outputDir) {
  fs.mkdirSync(outputDir, { recursive: true });
  fs.writeFileSync(path.join(outputDir, "inventory.json"), `${JSON.stringify({ generatedAt: result.generatedAt, scope: result.scope, summary, documents: serializableDocuments }, null, 2)}\n`);
  fs.writeFileSync(path.join(outputDir, "links.json"), `${JSON.stringify({ generatedAt: result.generatedAt, links: linkResults }, null, 2)}\n`);
  fs.writeFileSync(path.join(outputDir, "finding-candidates.jsonl"), `${candidates.map((candidate) => JSON.stringify(candidate)).join("\n")}\n`);
  fs.writeFileSync(path.join(outputDir, "summary.md"), renderSummary(result));
  fs.writeFileSync(path.join(outputDir, "document-inventory.md"), renderInventory(result));
}

console.log(JSON.stringify(summary, null, 2));
if (check && candidates.length > 0) process.exitCode = 1;
