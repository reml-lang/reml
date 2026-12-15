import { access } from "node:fs/promises";
import { constants } from "node:fs";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { app } from "electron";
import { resolve } from "node:path";
import { resolveLldbDapPath } from "./lldb_adapter";

const execFileAsync = promisify(execFile);

export type DebugAdapterResolution = {
  path: string;
  args: string[];
  adapterId: "lldb" | "reml-mir";
  engine: "aot" | "mir";
  warnings: string[];
};

export async function resolveDebugAdapter(
  engine: "aot" | "llvm_jit" | "mir",
  configuredPath?: string | null,
): Promise<DebugAdapterResolution> {
  if (engine === "llvm_jit") {
    throw new Error("LLVM JIT Debugは未supportです。AOTまたはMIRを明示的に選択してください。");
  }
  if (engine === "aot") {
    const resolution = await resolveLldbDapPath(configuredPath);
    return { ...resolution, args: [], adapterId: "lldb", engine: "aot" };
  }

  const executable = process.platform === "win32" ? "reml_mir_dap.exe" : "reml_mir_dap";
  const candidates = [
    configuredPath?.trim(),
    process.env.REML_IDE_TOOLCHAIN_ROOT ? resolve(process.env.REML_IDE_TOOLCHAIN_ROOT, "bin", executable) : null,
    resolve(process.resourcesPath, "reml-toolchain", "bin", executable),
    resolve(app.getAppPath(), "../../../tools/reml/target/debug", executable),
    resolve(app.getAppPath(), "../../../../tools/reml/target/debug", executable),
  ].filter((value): value is string => Boolean(value));
  for (const path of candidates) {
    if (await canExecute(path)) {
      return { path, args: [], adapterId: "reml-mir", engine: "mir", warnings: [] };
    }
  }
  try {
    const { stdout } = await execFileAsync(process.platform === "win32" ? "where" : "which", [executable], { timeout: 3000 });
    const path = stdout.trim().split(/\r?\n/)[0];
    if (path && await canExecute(path)) {
      return { path, args: [], adapterId: "reml-mir", engine: "mir", warnings: [] };
    }
  } catch {
    // fail-closed message below contains the remediation.
  }
  throw new Error("reml_mir_dap が見つかりません。bundled toolchainを修復するかadapter pathを設定してください。");
}

async function canExecute(path: string) {
  try {
    await access(path, constants.X_OK);
    return true;
  } catch {
    return false;
  }
}
