#!/usr/bin/env node

import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { execFileSync } from "node:child_process";

const repositoryRoot = path.resolve(import.meta.dirname, "../../..");
const policyPath = path.join(import.meta.dirname, "policy.json");
const policy = JSON.parse(fs.readFileSync(policyPath, "utf8"));
const toRepoPath = (file) => path.relative(repositoryRoot, file).split(path.sep).join("/");

function trackedFiles() {
  const output = execFileSync("git", ["ls-files", "-z"], {
    cwd: repositoryRoot,
    encoding: "utf8",
    maxBuffer: 16 * 1024 * 1024,
  });
  return output.split("\0").filter(Boolean).filter((file) => fs.existsSync(path.join(repositoryRoot, file)));
}

function checkLargeFiles(files) {
  const findings = [];
  const largeFiles = files
    .map((file) => ({ file, bytes: fs.statSync(path.join(repositoryRoot, file)).size }))
    .filter(({ bytes }) => bytes >= policy.largeFileThresholdBytes);
  for (const asset of largeFiles) {
    const groups = policy.largeAssetGroups.filter((group) => asset.file.startsWith(group.pathPrefix));
    if (groups.length !== 1) findings.push({ kind: "large-file-unregistered", ...asset });
  }
  for (const group of policy.largeAssetGroups) {
    for (const field of ["pathPrefix", "owner", "purpose", "retention"]) {
      if (typeof group[field] !== "string" || group[field].trim() === "") {
        findings.push({ kind: "large-asset-policy-incomplete", pathPrefix: group.pathPrefix ?? "", field });
      }
    }
    const matches = largeFiles.filter(({ file }) => file.startsWith(group.pathPrefix));
    if (matches.length > group.maxFiles) {
      findings.push({
        kind: "large-asset-group-growth",
        pathPrefix: group.pathPrefix,
        actualFiles: matches.length,
        maxFiles: group.maxFiles,
      });
    }
  }
  return { largeFiles, findings };
}

function workflowFiles() {
  const root = path.join(repositoryRoot, ".github/workflows");
  return fs.readdirSync(root)
    .filter((name) => name.endsWith(".yml") || name.endsWith(".yaml"))
    .map((name) => path.join(root, name));
}

function workflowCandidates(source) {
  const candidates = [];
  for (const line of source.split(/\r?\n/)) {
    const workingDirectory = line.match(/^\s*working-directory:\s*["']?([^"'#\s]+)["']?/);
    if (workingDirectory) candidates.push(workingDirectory[1]);
    const localAction = line.match(/^\s*-?\s*uses:\s*["']?(\.\/[^"'#\s]+)["']?/);
    if (localAction) candidates.push(localAction[1].slice(2));
    // xtask の効果試験は制御分野の規則を名前で選ぶ。実ファイルの参照は通常どおり検査する。
    const pathLine = line.replace(/\bcargo xtask test spec\/effects(?=\s|$)/g, "cargo xtask test spec/control/effects.md");
    for (const match of pathLine.matchAll(/(?:^|[\s"'(=])((?:compiler|tests|docs|examples|spec|dev|runtime|tools|libraries)\/[A-Za-z0-9_.\/*?-]+)/g)) {
      candidates.push(match[1].replace(/[),:]+$/, ""));
    }
  }
  return [...new Set(candidates)];
}

function checkWorkflowPaths() {
  const findings = [];
  let checkedPaths = 0;
  for (const workflow of workflowFiles()) {
    const source = fs.readFileSync(workflow, "utf8");
    for (const candidate of workflowCandidates(source)) {
      if (candidate.includes("${{")) continue;
      if (candidate.endsWith("-")) continue;
      if (policy.generatedWorkflowPrefixes.some((prefix) => candidate.startsWith(prefix))) continue;
      checkedPaths += 1;
      // ディレクトリ全体の指定では target 等まで再帰探索しない。
      const pattern = candidate.replace(/\/\*\*$/, "");
      const exists = /[*?]/.test(pattern)
        ? fs.globSync(pattern, { cwd: repositoryRoot }).length > 0
        : fs.existsSync(path.join(repositoryRoot, pattern));
      if (!exists) {
        findings.push({ kind: "workflow-local-path-missing", workflow: toRepoPath(workflow), path: candidate });
      }
    }
  }
  return { checkedPaths, findings };
}

const files = trackedFiles();
const large = checkLargeFiles(files);
const workflows = checkWorkflowPaths();
const findings = [...large.findings, ...workflows.findings];
const summary = {
  schemaVersion: "reml.repository-hygiene-report/1",
  trackedFiles: files.length,
  largeFileThresholdBytes: policy.largeFileThresholdBytes,
  registeredLargeFiles: large.largeFiles.length,
  workflowPathsChecked: workflows.checkedPaths,
  findings,
};
process.stdout.write(`${JSON.stringify(summary, null, 2)}\n`);
if (findings.length > 0) process.exitCode = 1;
