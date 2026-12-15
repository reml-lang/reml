import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdir, writeFile } from "node:fs/promises";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
const scriptDirectory = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(scriptDirectory, "../../../..");
const sidecar = resolve(repoRoot, "tools/ide/desktop/rust/target/debug/reml_ide_backend");
const reml = resolve(repoRoot, "tools/reml/target/debug/reml");
const source = process.argv[2] ? resolve(process.argv[2]) : resolve(repoRoot, "compiler/frontend/tests/cli_examples/add.reml");

async function execute(engine) {
  const request = {
    protocolVersion: 2,
    id: `differential-${engine}`,
    method: "task.execute",
    params: {
      targetPath: source,
      options: {
        engine,
        profile: "normal",
        capabilities: engine === "llvm_jit" ? ["jit"] : [],
        args: [],
        env: {},
        cwd: repoRoot,
        inheritEnvironment: false,
        engineOptions: engine === "llvm_jit" ? { isolation: "executor" } : {},
      },
    },
  };
  const stdout = await new Promise((resolvePromise, rejectPromise) => {
    const child = spawn(sidecar, [], {
      env: { ...process.env, REML_IDE_REML_BIN: reml },
      stdio: "pipe",
    });
    let output = "";
    let errorOutput = "";
    child.stdout.setEncoding("utf8");
    child.stderr.setEncoding("utf8");
    child.stdout.on("data", (chunk) => { output += chunk; });
    child.stderr.on("data", (chunk) => { errorOutput += chunk; });
    child.on("error", rejectPromise);
    child.on("exit", (code) => code === 0
      ? resolvePromise(output)
      : rejectPromise(new Error(`sidecar exited ${code}: ${errorOutput}`)));
    child.stdin.end(`${JSON.stringify(request)}\n`);
  });
  const response = stdout.trim().split(/\r?\n/).map((line) => JSON.parse(line))
    .find((message) => message.id === request.id);
  assert.equal(response?.ok, true, response?.error ?? `missing response for ${engine}`);
  return response.result.outcome;
}

const outcomes = Object.fromEntries(await Promise.all(
  ["aot", "llvm_jit", "mir"].map(async (engine) => [engine, await execute(engine)]),
));
const semantic = (outcome) => ({
  termination: outcome.termination,
  exit_status: outcome.exit_status,
  stdout: outcome.stdout,
  stderr: outcome.stderr,
  diagnostics: outcome.diagnostics.map(({ code, message }) => ({ code, message })),
});
assert.deepEqual(semantic(outcomes.llvm_jit), semantic(outcomes.aot));
assert.deepEqual(semantic(outcomes.mir), semantic(outcomes.aot));

const reportDirectory = resolve(repoRoot, "reports/build-artifacts/ide-execution-engines");
await mkdir(reportDirectory, { recursive: true });
await writeFile(resolve(reportDirectory, "ide-sidecar-differential-summary.json"), `${JSON.stringify({
  schema: "reml.ide.sidecar-execution-differential/1",
  source,
  engines: Object.fromEntries(Object.entries(outcomes).map(([engine, outcome]) => [engine, semantic(outcome)])),
  divergence_count: 0,
}, null, 2)}\n`);
console.log("IDE sidecar execution differential: divergence_count=0");
