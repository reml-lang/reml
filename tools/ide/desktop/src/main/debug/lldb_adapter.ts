import { access } from "node:fs/promises";
import { constants } from "node:fs";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { app } from "electron";

const execFileAsync = promisify(execFile);

export type LldbAdapterResolution = {
  path: string;
  source: string;
  warnings: string[];
};

export async function resolveLldbDapPath(
  configuredPath?: string | null,
): Promise<LldbAdapterResolution> {
  const warnings: string[] = [];
  const candidates: Array<{ source: string; resolve: () => Promise<string | null> }> = [
    {
      source: "settings",
      resolve: async () => configuredPath?.trim() || null,
    },
    {
      source: "bundled",
      resolve: async () => `${process.resourcesPath}/reml-toolchain/bin/lldb-dap`,
    },
    {
      source: "xcrun",
      resolve: async () => {
        try {
          const { stdout } = await execFileAsync("xcrun", ["-f", "lldb-dap"], {
            timeout: 3000,
          });
          return stdout.trim() || null;
        } catch (error) {
          warnings.push(`xcrun lldb-dap lookup failed: ${String(error)}`);
          return null;
        }
      },
    },
    {
      source: "path",
      resolve: async () => {
        try {
          const { stdout } = await execFileAsync("which", ["lldb-dap"], {
            timeout: 3000,
          });
          return stdout.trim() || null;
        } catch (error) {
          warnings.push(`PATH lldb-dap lookup failed: ${String(error)}`);
          return null;
        }
      },
    },
    {
      source: "path-legacy",
      resolve: async () => {
        try {
          const { stdout } = await execFileAsync("which", ["lldb-vscode"], {
            timeout: 3000,
          });
          const path = stdout.trim();
          if (path) {
            warnings.push("lldb-vscode fallback is deprecated; prefer lldb-dap.");
          }
          return path || null;
        } catch {
          return null;
        }
      },
    },
  ];

  for (const candidate of candidates) {
    const path = await candidate.resolve();
    if (!path) {
      continue;
    }
    if (await canExecute(path)) {
      return { path, source: candidate.source, warnings };
    }
    warnings.push(`${candidate.source} candidate is not executable: ${path}`);
  }

  throw new Error(
    [
      "lldb-dap が見つかりません。",
      "Xcode Command Line Tools または LLVM lldb-dap をインストールするか、debug.lldbDapPath 設定で adapter path を指定してください。",
      `userData=${app.getPath("userData")}`,
      ...warnings,
    ].join("\n"),
  );
}

async function canExecute(path: string) {
  try {
    await access(path, constants.X_OK);
    return true;
  } catch {
    return false;
  }
}
