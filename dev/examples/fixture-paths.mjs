// 保存・比較する診断だけを対象にする。利用者に返す CLI 出力には適用しない。
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const fields = new Set([
  "args", "inputs", "file", "path", "cli.input", "command", "program", "cli.program",
  "cli_command", "cli.command_line", "pipeline.id", "uri", "path_or_uri",
]);

export function portableFixture(data, repo = root, target = process.env.CARGO_TARGET_DIR) {
  const bases = new Map();
  function addBase(base, replacement) {
    if (!base) return;
    const abs = path.resolve(base);
    if (abs === path.parse(abs).root) return;
    bases.set(abs, replacement);
    if (fs.existsSync(abs)) bases.set(fs.realpathSync(abs), replacement);
  }
  addBase(repo, "");
  addBase(path.join(repo, "compiler/frontend/target"), "compiler/frontend/target/");
  if (target && path.resolve(target) !== path.resolve(repo)) {
    addBase(target, "compiler/frontend/target/");
  }
  const mappings = [...bases].sort(([a], [b]) => b.length - a.length);
  function visit(value, field) {
    if (Array.isArray(value)) return value.map((item) => visit(item, field));
    if (value && typeof value === "object") {
      return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, visit(v, k)]));
    }
    if (typeof value !== "string" || !fields.has(field)) return value;
    for (const [base, replacement] of mappings) {
      const uriBase = pathToFileURL(base).href;
      if (value.startsWith(uriBase + "/")) {
        value = "file:///workspace/" + replacement + value.slice(uriBase.length + 1);
      }
      const dslBase = "dsl://" + base + path.sep;
      if (value.startsWith(dslBase)) {
        value = "dsl:///workspace/" + replacement + value.slice(dslBase.length).split(path.sep).join("/");
      }
      if (value.startsWith(base + path.sep)) {
        value = replacement + value.slice(base.length + 1).split(path.sep).join("/");
      }
      if (field === "cli_command" || field === "cli.command_line") {
        value = value.replaceAll(" " + base + path.sep, " " + replacement);
      }
    }
    // 配布用の配置から起動したときは Cargo の出力先と一致しない。
    if (["command", "program", "cli.program", "cli_command", "cli.command_line"].includes(field)) {
      const exe = process.env.REML_FRONTEND;
      if (exe && path.isAbsolute(exe) && (value === exe || value.startsWith(exe + " "))) {
        return path.basename(exe) + value.slice(exe.length);
      }
    }
    return value;
  }
  return visit(data, "");
}

// 監査出力にはコンパイラの警告も混じるため、JSON のレコードだけを取り出す。
if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [diag, out, audit, log] = process.argv.slice(2);
  if (diag === "--stdin") {
    const input = JSON.parse(fs.readFileSync(0, "utf8"));
    process.stdout.write(JSON.stringify(portableFixture(input)) + "\n");
  } else {
    if (!log) throw new Error("--stdin または診断と監査の入出力4パスを指定してください");
    const result = portableFixture(JSON.parse(fs.readFileSync(diag, "utf8")));
    const records = [];
    for (const line of fs.readFileSync(audit, "utf8").split(/\r?\n/)) {
      if (!line.trim().startsWith("{")) continue;
      records.push(JSON.stringify(portableFixture(JSON.parse(line))));
    }
    if (!records.length) throw new Error("監査ログの JSON 行が見つかりません");
    fs.writeFileSync(out, JSON.stringify(result, null, 2) + "\n");
    fs.writeFileSync(log, records.join("\n") + "\n");
  }
}
