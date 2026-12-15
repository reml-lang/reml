import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { copyFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { basename, dirname, resolve } from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const scriptDirectory = dirname(fileURLToPath(import.meta.url));
const repositoryRoot = resolve(scriptDirectory, "../..");
const [sourceArgument, outputArgument, ...buildOptions] = process.argv.slice(2);
if (!sourceArgument || !outputArgument ||
    !buildOptions.every((arg, index) => index % 2 === 0 ? arg === "--capability" : !arg.startsWith("--")) ||
    buildOptions.length % 2 !== 0) {
  console.error("usage: node package-browser.mjs SOURCE OUTPUT_DIRECTORY [--capability ID ...]");
  process.exit(2);
}

const source = resolve(process.cwd(), sourceArgument);
const output = resolve(process.cwd(), outputArgument);
const runner = resolve(repositoryRoot, "tools/reml/target/debug/reml");
const temporary = mkdtempSync(resolve(tmpdir(), "reml-browser-package-"));

try {
  const result = spawnSync(
    runner,
    [
      "build",
      "--engine",
      "aot",
      "--target",
      "wasm32-unknown-unknown",
      "--entry",
      "reactor",
      "--keep-artifacts",
      temporary,
      ...buildOptions,
      source,
    ],
    { encoding: "utf8" },
  );
  if (result.status !== 0) {
    process.stderr.write(result.stderr);
    process.exit(result.status ?? 1);
  }

  const wasm = readFileSync(resolve(temporary, "module.wasm"));
  const artifact = JSON.parse(readFileSync(resolve(temporary, "manifest.json"), "utf8"));
  const module = new WebAssembly.Module(wasm);
  const imports = WebAssembly.Module.imports(module);
  if (imports.length !== 0) {
    throw new Error(`browser package has ambient imports: ${JSON.stringify(imports)}`);
  }
  const exports = WebAssembly.Module.exports(module).map((entry) => entry.name);
  mkdirSync(output, { recursive: true });
  writeFileSync(resolve(output, "module.wasm"), wasm);
  await copyFile(resolve(scriptDirectory, "loader.mjs"), resolve(output, "loader.mjs"));
  writeFileSync(
    resolve(output, "module.reml-source-map.json"),
    `${JSON.stringify(
      {
        schema: "reml.browser-source-map/2",
        mapping_status: "unknown",
        reason: "backend artifact does not yet publish instruction-to-source spans",
        default: null,
        exports: Object.fromEntries(exports.map((name) => [name, null])),
      },
      null,
      2,
    )}\n`,
  );
  writeFileSync(
    resolve(output, "package.json"),
    `${JSON.stringify(
      {
        schema: "reml.browser-package/1",
        module: "./module.wasm",
        loader: "./loader.mjs",
        source_map: "./module.reml-source-map.json",
        source_map_schema: "reml.browser-source-map/2",
        source: basename(source),
        target: "wasm32-unknown-unknown",
        deployment_profile: "browser",
        imports: [],
        capabilities: [],
        ...(artifact.launch_capability_requirements?.length
          ? { launch_capability_requirements: artifact.launch_capability_requirements } : {}),
      },
      null,
      2,
    )}\n`,
  );
} finally {
  rmSync(temporary, { recursive: true, force: true });
}
