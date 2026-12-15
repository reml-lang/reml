#!/usr/bin/env node

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { githubSlug } from "./heading.mjs";

const repositoryRoot = path.resolve(import.meta.dirname, "../../..");
const args = process.argv.slice(2);
const outputIndex = args.indexOf("--output-dir");
const outputDir = path.resolve(
  repositoryRoot,
  outputIndex >= 0
    ? args[outputIndex + 1]
    : "reports/docs-link-integrity/20260722",
);
const check = args.includes("--check");
const fixRepoAbsolute = args.includes("--fix-repo-absolute");
const generatedAt = new Date(
  Number(process.env.SOURCE_DATE_EPOCH || Math.floor(Date.now() / 1000)) * 1000,
).toISOString();

const natural = (left, right) => left.localeCompare(right, "en", { numeric: true });
const relative = (file) => path.relative(repositoryRoot, file).split(path.sep).join("/");

// Git のあるコピーでは未追跡の作業も含める。削除済みのパスは検査対象に戻さない。
const hasGit = fs.existsSync(path.join(repositoryRoot, ".git"));
function markdownFiles() {
  if (hasGit) {
    const names = execFileSync("git", [
      "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--", ":(icase)*.md",
    ], { cwd: repositoryRoot, encoding: "utf8", maxBuffer: 32 * 1024 * 1024 });
    return [...new Set(names.split("\0").filter(Boolean))];
  }
  // Git 情報のない配布ソースや単体試験でも同じ検査を使う。
  const files = [];
  function visit(root) {
    for (const entry of fs.readdirSync(root, { withFileTypes: true })) {
      const file = path.join(root, entry.name);
      if (entry.isDirectory()) {
        if (![".git", "target", "node_modules", ".astro", "dist", "reports"].includes(entry.name)) visit(file);
      } else if (entry.isFile() && /\.md$/i.test(entry.name)) {
        files.push(relative(file));
      }
    }
  }
  visit(repositoryRoot);
  return files;
}

function exclusion(file) {
  if (file.startsWith("libraries/native/libraries/")) return "同期元の原稿。cargo xtask native-sources check でツリーを照合";
  if (file === "runtime/third_party/proc_macro_crate/README.md" ||
      file === "tools/ide/native/third_party/yyjson/README.md") return "外部資料。更新時に取り込み元の版・許諾・内容を照合";
  if (/^docs\/books\/(compiler|programming)\/(volumes\/|book\.md$)/.test(file)) {
    return "書籍本文。合本時に node dev/books/check.mjs で Pandoc の見出しを照合";
  }
  if (file.startsWith("docs/reference/.stdlib-api-reference-")) return "API の比較用生成物。公開用の原稿を検査";
  if (/^docs\/site\/generator\/(node_modules|dist|\.astro)\//.test(file)) return "サイトの依存・生成物。npm run build で照合";
  return null;
}

const activeFiles = [];
const excludedFiles = [];
for (const name of markdownFiles().sort(natural)) {
  const file = path.join(repositoryRoot, name);
  const reason = fs.lstatSync(file, { throwIfNoEntry: false })?.isFile()
    ? exclusion(name)
    : "作業ツリーに通常ファイルなし（削除済みまたはリンク）";
  if (reason) excludedFiles.push({ file: name, reason });
  else activeFiles.push(file);
}

function stripFencedCode(source) {
  const lines = source.split(/\r?\n/);
  let fence = null;
  return lines.map((line) => {
    const match = line.match(/^\s*(`{3,}|~{3,})/);
    if (match) {
      const marker = match[1][0];
      if (fence === null) fence = marker;
      else if (fence === marker) fence = null;
      return "";
    }
    return fence === null ? line : "";
  }).join("\n");
}

function lineAt(source, index) {
  return source.slice(0, index).split(/\r?\n/).length;
}

function normalizeDestination(raw) {
  let value = raw.trim();
  if (value.startsWith("<") && value.includes(">")) {
    value = value.slice(1, value.indexOf(">"));
  } else {
    value = value.split(/\s+["']/)[0];
  }
  try {
    return decodeURIComponent(value);
  } catch {
    return value;
  }
}

function extractLinks(file) {
  const original = fs.readFileSync(file, "utf8");
  const source = stripFencedCode(original).replace(/`[^`\n]*`/g, "");
  const links = [];
  const inline = /!?\[[^\]\n]*\]\(([^)\n]+)\)/g;
  for (const match of source.matchAll(inline)) {
    links.push({ destination: normalizeDestination(match[1]), line: lineAt(source, match.index) });
  }
  const definitions = /^\s*\[(?!\^)[^\]\n]+\]:\s*(?:<([^>]+)>|(\S+))/gm;
  for (const match of source.matchAll(definitions)) {
    const destination = match[1] ?? match[2];
    if (!destination.startsWith("[")) {
      links.push({ destination: normalizeDestination(destination), line: lineAt(source, match.index) });
    }
  }
  const html = /\b(?:href|src)\s*=\s*["']([^"']+)["']/g;
  for (const match of source.matchAll(html)) {
    links.push({ destination: normalizeDestination(match[1]), line: lineAt(source, match.index) });
  }
  return links;
}

const checkoutPrefix = repositoryRoot.split(path.sep).join("/") + "/";

function rewriteRepoAbsoluteLinks(file) {
  const source = fs.readFileSync(file, "utf8");
  // 本文や外部 URL の一部に同じ文字列があっても置き換えない。
  const pattern = /(\]\(\s*<?|^\s{0,3}\[[^\]\n]+\]:\s*<?|\b(?:href|src)\s*=\s*["'])([^\s)>"']+)/gm;
  const rewritten = source.replace(pattern, (full, opening, destination) => {
    if (!destination.startsWith(checkoutPrefix)) return full;
    const [targetPart, fragment] = destination.split("#", 2);
    const rel = relative(targetPart);
    if (rel === ".." || rel.startsWith("../") || path.isAbsolute(rel)) return full;
    let target = path.relative(path.dirname(file), targetPart);
    if (target === "") target = path.basename(file);
    target = target.split(path.sep).join("/");
    return opening + (fragment === undefined ? target : `${target}#${fragment}`);
  });
  if (rewritten !== source) fs.writeFileSync(file, rewritten);
  return rewritten !== source;
}

if (fixRepoAbsolute) {
  let rewrittenFiles = 0;
  for (const file of activeFiles) {
    if (rewriteRepoAbsoluteLinks(file)) rewrittenFiles += 1;
  }
  process.stdout.write(`${JSON.stringify({ rewrittenFiles })}\n`);
}

const anchorCache = new Map();
function anchorsFor(file) {
  if (anchorCache.has(file)) return anchorCache.get(file);
  const source = stripFencedCode(fs.readFileSync(file, "utf8"));
  const anchors = new Set();
  const counts = new Map();
  for (const line of source.split(/\r?\n/)) {
    const heading = line.match(/^\s{0,3}#{1,6}\s+(.+?)\s*#*\s*$/);
    if (heading) {
      const explicit = heading[1].match(/\s*\{#([^}]+)\}\s*$/);
      if (explicit) anchors.add(explicit[1]);
      const headingText = heading[1].replace(/\s*\{#[^}]+\}\s*$/, "");
      const base = githubSlug(headingText);
      const count = counts.get(base) ?? 0;
      counts.set(base, count + 1);
      anchors.add(count === 0 ? base : `${base}-${count}`);
    }
    for (const match of line.matchAll(/<(?:a|span)\s+(?:name|id)=["']([^"']+)["']/g)) {
      anchors.add(match[1]);
    }
  }
  anchorCache.set(file, anchors);
  return anchors;
}

function hasExactCase(file) {
  const absolute = path.resolve(file);
  const rel = path.relative(repositoryRoot, absolute);
  if (rel.startsWith("..")) return fs.existsSync(absolute);
  let current = repositoryRoot;
  for (const segment of rel.split(path.sep).filter(Boolean)) {
    if (!fs.existsSync(current)) return false;
    const names = fs.readdirSync(current);
    if (!names.includes(segment)) return false;
    current = path.join(current, segment);
  }
  return true;
}

function classify(file, link, scope) {
  const destination = link.destination;
  if (
    destination === "" ||
    /^(?:https?:|mailto:|tel:|data:|javascript:)/i.test(destination)
  ) return null;
  if (destination.startsWith(checkoutPrefix) || /^\/(?:Users|home|Volumes)\//.test(destination) || /^[A-Za-z]:[\\/]/.test(destination)) {
    return { scope, file: relative(file), line: link.line, destination, status: "absolute-local-path" };
  }
  const [targetPart, fragmentRaw] = destination.split("#", 2);
  const target = targetPart === ""
    ? file
    : targetPart.startsWith("/")
      ? path.resolve(repositoryRoot, `.${targetPart}`)
      : path.resolve(path.dirname(file), targetPart);
  const repoRelativeTarget = relative(target);
  if (repoRelativeTarget === ".." || repoRelativeTarget.startsWith("../") || path.isAbsolute(repoRelativeTarget)) {
    return { scope, file: relative(file), line: link.line, destination, status: "outside-repository" };
  }
  if (!fs.existsSync(target)) {
    return { scope, file: relative(file), line: link.line, destination, status: "missing-target" };
  }
  if (!hasExactCase(target)) {
    return { scope, file: relative(file), line: link.line, destination, status: "case-mismatch" };
  }
  if (fragmentRaw && fs.statSync(target).isFile() && target.endsWith(".md")) {
    const fragment = normalizeDestination(fragmentRaw).toLowerCase();
    if (!anchorsFor(target).has(fragment)) {
      return { scope, file: relative(file), line: link.line, destination, status: "missing-anchor" };
    }
  }
  return null;
}

function audit(files, scope) {
  const findings = [];
  let links = 0;
  for (const file of files) {
    for (const link of extractLinks(file)) {
      links += 1;
      const finding = classify(file, link, scope);
      if (finding) findings.push(finding);
    }
  }
  return { files: files.length, links, findings };
}

const active = audit(activeFiles, "active");
const report = {
  schemaVersion: "reml.docs-link-integrity/2",
  generatedAt,
  policy: {
    activeRoots: ["**/*.md"],
    discovery: hasGit ? "git ls-files --cached --others --exclude-standard" : "配布ソースの走査",
    externalLinksChecked: false,
    activeFindingsFailCheck: true,
  },
  counts: {
    activeFiles: active.files,
    activeLinks: active.links,
    activeFindings: active.findings.length,
  },
  activeFiles: activeFiles.map(relative),
  excludedFiles,
  activeFindings: active.findings,
};

fs.mkdirSync(outputDir, { recursive: true });
fs.writeFileSync(path.join(outputDir, "link-integrity.json"), `${JSON.stringify(report, null, 2)}\n`);
fs.writeFileSync(
  path.join(outputDir, "summary.json"),
  `${JSON.stringify({ schemaVersion: report.schemaVersion, generatedAt, policy: report.policy, counts: report.counts }, null, 2)}\n`,
);
process.stdout.write(`${JSON.stringify(report.counts)}\n`);
if (check && active.findings.length > 0) process.exitCode = 1;
