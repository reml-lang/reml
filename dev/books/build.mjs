#!/usr/bin/env node

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const kind = process.argv[2];
const write = process.argv.includes("--write");
if (!["programming", "compiler"].includes(kind)) {
  throw new Error("usage: node dev/books/build.mjs programming|compiler [--write]");
}

function volumeFiles(book, count) {
  const dir = path.join(repoRoot, "docs", "books", book, "volumes");
  const files = fs.readdirSync(dir).filter((name) => name.endsWith(".md")).sort();
  if (files.length !== count) throw new Error(`${book}: expected ${count} volumes, found ${files.length}`);
  for (const [index, name] of files.entries()) {
    const expected = `V${String(index + 1).padStart(2, "0")}-`;
    if (!name.startsWith(expected)) throw new Error(`${book}: expected ${expected}, found ${name}`);
  }
  return files.map((name) => ({ id: name.slice(0, 3), source: fs.readFileSync(path.join(dir, name), "utf8") }));
}

const parts = new Map([
  [1, ["I", "ソースからコンパイラ全体を見渡す", "短いReml sourceを共有MIRまで運び、repository、crate、契約、build境界を読みます。一つの値がどのownerからどのconsumerへ渡るかを軸に、後続の詳細を置く全体地図を作ります。"]],
  [3, ["II", "フロントエンド――文字列を意味へ変える", "UTF-8 sourceからtoken、AST/CST、diagnostic、LSP projectionまでを扱います。成功した構文木だけでなく、byte span、回復、部分結果、表示形式を同じ入力から追います。"]],
  [6, ["III", "型・意味論・共有MIR", "ASTへ型を与え、trait、effect、capability、stageを解決し、共有MIRへloweringして実行する流れを読みます。型検査成功、MIR publishability、実行時安全性を別の判定として扱います。"]],
  [10, ["IV", "実行系とLLVM backend", "共有MIRを実行するengineの選択と、LLVM IR、object、runtime linkへの変換を読みます。生成物だけでなく、target、外部tool、ABI、verification、publish gateの失敗経路も追います。"]],
  [12, ["V", "Runtimeと標準ライブラリの信頼境界", "runtime coreからcollection、text、I/O、numericへ進みます。標準関数を一覧ではなく、ownership、capability、effect、diagnostic、ABI projectionを伴う実行経路として読みます。"]],
  [17, ["VI", "Parser runtime・埋め込みDSL・言語ツール", "parser combinator、embedded DSL、operator/plugin/FFI、Actor、GC、object、VM、runtime LSP、test DSLを扱います。保存state、座標、callback、foreign handle、test oracleから保証範囲を閉じます。"]],
]);

const bridges = [
  "短いsourceを道案内にして、lexerから共有MIRまでを一度歩きます。詳細巻で迷ったときに戻れる座標軸を作ります。",
  "一本の変換をrepository全体へ広げ、値の流れとCargo/build境界を重ねて実装ownerを見分けます。",
  "全体地図から入力の最初の表現へ戻り、UTF-8 byteからspanとtokenが作られる過程を読みます。",
  "位置付きtokenを受け取るparserへ進み、AST/CST、precedence、回復、部分結果を追います。",
  "parse結果を人間とtoolへ伝えるdiagnostic、CLI、JSON、LSP projectionを読みます。",
  "構文へ型を与える過程へ進み、型表現、scheme、constraint、substitution、reportを追います。",
  "基本型推論をtrait、effect、capability、stageまで広げ、static annotationとruntime authorityを分けます。",
  "typed nodeを共有MIRとwire contractへ固定し、producerとconsumerの両側から読みます。",
  "共有MIRを直接消費するinterpreterで、preflight、frame、resource、debug outcomeを追います。",
  "一つのengineからexecution orchestrationへ視野を広げ、cacheとartifact公開も実行契約として読みます。",
  "LLVM backendへ入り、target layout、lowering、verification、runtime linkを公開可能性の順に追います。",
  "runtime symbolの反対側へ立ち、raw ABI、embedding、capability、audit、plugin、platformを読みます。",
  "runtime共通契約をcollectionとdata/schemaへ適用し、共有、可変、lazy、collectorの時間モデルを分けます。",
  "data表現からtextへ進み、byte、scalar、grapheme、format、regex、documentationを読みます。",
  "文字列がpath、stream、clockへ渡る地点で、resource lifetime、platform差、監査を追います。",
  "外界の値を計算へ戻し、有限精度、domain、空入力、overflow、ABI差を式の正しさと分けます。",
  "状態遷移が密なparser runtimeで、Reply、memo、CST、embedded、operator、plugin、FFIを接続します。",
  "最後にDSL実行機構とtoolingを読み、保存field、callback、graph、diagnostic、test oracleで保証を閉じます。",
];

function normalizeBody(source) {
  const stripped = source.replace(/^---\n[\s\S]*?\n---\n+/, "");
  const lines = stripped.split(/\r?\n/);
  let removedTitle = false;
  let nestedMajor = false;
  const output = [];
  for (const line of lines) {
    const match = /^(#{1,6})\s+(.+)$/.exec(line);
    if (!match) { output.push(line); continue; }
    let level = match[1].length;
    if (level === 1 && !removedTitle) { removedTitle = true; continue; }
    if (level === 1) { nestedMajor = true; level = 2; }
    else if (nestedMajor && level < 6) level += 1;
    output.push(`${"#".repeat(level)} ${match[2]}`);
  }
  return output.join("\n").trim();
}

const frontMatter = `---\ntitle: "Reml コンパイラ・ソースコード完全解説"\nsubtitle: "Rust実装を入口・状態・所有権・失敗経路から読む Static Traits v1 edition"\nauthor: "Reml Project"\ndate: "2026-08-29"\nlang: "ja-JP"\nrevision_plan: "RCBR"\n---\n\n`;
const intro = `# はじめに {#book-introduction .book-introduction}\n\n本書はRemlの機能を短く一覧する本ではありません。読者が実際のRust sourceを開き、入口、型、owner、分岐、状態更新、失敗出口、testの保証範囲を自力で追跡できるようになることを目的とします。\n\n全18巻は単独でも読める分冊として受理しました。合本では六部へ配置し、部の中心課題と巻間の接続を追加します。文字量の倍率は目標にも上限にもせず、理解に必要な説明を残し、重複と履歴順の割込みを整理しました。\n\n## 読み方\n\n通読する場合は第I部で最小縦断とrepository境界をつかみ、第II部以降で変換段階を深掘りします。特定の障害を調べる場合は各巻の診断手順や変更演習から入り、明示されたpath、symbol、testへ戻ります。testの成功は、異なるplatform、feature、foreign host、compiled end-to-end経路へ自動的には一般化しません。\n\n## 表記と証拠\n\n英語の型名、関数名、field名、diagnostic codeはsource検索のため原綴りを保持します。確認済みsource事実、testが支持する範囲、設計上の推論、未確認事項を分け、旧editionは保持したまま本改稿版の証拠を別に登録します。\n`;
const compilerTitles = [
  "Reml sourceから共有MIRまで",
  "repository・crate・contracts・build境界",
  "source・span・token・lexer",
  "parser・AST/CST・recovery",
  "diagnostic・output・LSP",
  "type representation・constraint・inference",
  "trait・effect・capability・stage・typed semantics",
  "typed semantics・MIR lowering・wire contract",
  "MIR interpreter・resource/debug state",
  "execution orchestration・cache・AOT/ORC/Wasm/WASI",
  "LLVM integration・type/control lowering・verification/link",
  "runtime core・embedding・capability・audit・config/plugin/platform",
  "runtime stdlib collections・data/schema・prelude iteration/collectors",
  "runtime stdlib text・Unicode・format/regex・documentation",
  "runtime stdlib IO・path・time",
  "runtime stdlib numeric・statistics・finance",
  "runtime stdlib parse・embedded parser・operator/plugin/FFI",
  "runtime DSL・embedded LSP・test DSL"
];

function buildCompiler() {
  const volumes = volumeFiles("compiler", 18);
  const chunks = [frontMatter, intro];
  for (const [index, volume] of volumes.entries()) {
    const order = index + 1;
    const part = parts.get(order);
    if (part) chunks.push(`\n\n# 第${part[0]}部　${part[1]} {#part-${part[0].toLowerCase()} .part-title}\n\n${part[2]}\n`);
    const body = normalizeBody(volume.source);
    chunks.push(`\n\n# 第${order}巻　${compilerTitles[index]} {#volume-${volume.id.toLowerCase()} .volume-title}\n\n## この巻への接続 {.volume-bridge}\n\n${bridges[index]}\n\n${body.trim()}\n`);
  }
  return chunks.join("").trimEnd() + "\n";
}

const partAt = new Map([["V01", "第I部　Remlを始める"], ["V04", "第II部　型とデータで正しさを組み立てる"], ["V08", "第III部　実用プログラムを運用可能にする"], ["V12", "第IV部　言語を作り別環境へ運ぶ"], ["V15", "第V部　設計・測定・公開判断を統合する"]]);
const programmingIntro = [`---
title: "Remlプログラミング"
subtitle: "基礎から熟達へ — Static Traits v1 edition"
author: "Reml Project"
date: "2026-08-29"
lang: "ja-JP"
---

# 本書について

この合本は、読みやすさ改稿を完了したV01〜V15の正本を巻順に収録し、Static Traits v1のpublic MIR/AOT実行、依存package artifact、alias、cache、LSP境界をV04へ反映した版です。教材の証拠範囲は\`docs/books/programming/examples/manifest.csv\`の\`evidence_scope\`を正本とし、V15のarchitecture、bounded measurement、release verificationはcompanion evidenceへ接続します。選定したMIR/AOT実行の成功を、JIT、trait object、GAT、依存packageのinherent impl、一般性能、production配布へ広げません。
`];

function titleOf(source, fallback) {
  return source.match(/^#\s+(.+)$/m)?.[1].replace(/\s+\{[^}]+\}\s*$/, "") ?? fallback;
}

function transform(source, volumeId) {
  if (source.startsWith("---\n")) {
    const end = source.indexOf("\n---\n", 4);
    if (end >= 0) source = source.slice(end + 5);
  }
  let first = true;
  let fenced = false;
  return source.split(/\r?\n/).flatMap((line) => {
    if (/^\s*```/.test(line)) fenced = !fenced;
    if (fenced) return [line];
    if (first && /^#\s+/.test(line)) { first = false; return []; }
    if (/^#{1,5}\s+/.test(line)) line = `#${line}`;
    return [line.replace(/\{#([^}]+)\}/g, `{#rpdeh-${volumeId.toLowerCase()}-$1}`)
      .replace(/\(#([^)]+)\)/g, `(#rpdeh-${volumeId.toLowerCase()}-$1)`)];
  }).join("\n").trim();
}

function buildProgramming() {
  const volumes = volumeFiles("programming", 15);
  const body = [...programmingIntro];
  for (const [index, volume] of volumes.entries()) {
    const part = partAt.get(volume.id);
    if (part) body.push(`<div class="page-break"></div>\n\n# ${part}`);
    body.push(
      `<div class="page-break"></div>\n\n# 第${index + 1}章　${titleOf(volume.source, volume.id)} {#rpdeh-${volume.id.toLowerCase()}}`,
      transform(volume.source, volume.id),
    );
  }
  body.push(`<div class="page-break"></div>

# 証拠範囲と次版

\`pure-model\`、\`frontend-contract\`、\`public-execution\`、\`host-tested\`、\`integrated\`は成功の広さではなく、何をどのownerが観測したかを表します。実装、schema、CLI、engine availabilityが変わった場合は、fixtureとcompanion evidenceを再実行してから該当巻のcurrent claimを更新します。`);
  return `${body.join("\n\n").trim()}\n`;
}

const output = kind === "compiler" ? buildCompiler() : buildProgramming();
const outputPath = path.join(repoRoot, "docs", "books", kind, "book.md");
if (write) fs.writeFileSync(outputPath, output);
else if (!fs.existsSync(outputPath) || fs.readFileSync(outputPath, "utf8") !== output) {
  throw new Error(`${kind}: book.md differs from generated text; run with --write`);
}
console.log(JSON.stringify({ book: kind, path: path.relative(repoRoot, outputPath), bytes: Buffer.byteLength(output), mode: write ? "write" : "check" }));
