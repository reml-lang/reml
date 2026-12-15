import type { WebContents } from "electron";
import { chmodSync, existsSync, statSync } from "node:fs";
import { createRequire } from "node:module";
import { arch, homedir, platform, userInfo } from "node:os";
import { dirname, join } from "node:path";
import * as pty from "node-pty";

const require = createRequire(import.meta.url);

type TerminalSession = {
  id: string;
  ownerId: number;
  process: pty.IPty;
  shell: string;
  cwd: string;
};

type TerminalCreateOptions = {
  cwd?: string | null;
  cols?: number;
  rows?: number;
};

const sessions = new Map<string, TerminalSession>();
const terminalExitListeners = new Set<(event: { id: string; pid: number; cwd: string }) => void>();
let nextTerminalId = 1;

export function createTerminalSession(
  owner: WebContents,
  options: TerminalCreateOptions,
) {
  const cwd = normalizeCwd(options.cwd);
  const shell = defaultShell();
  const id = `terminal-${nextTerminalId++}`;
  const cols = clampDimension(options.cols, 80);
  const rows = clampDimension(options.rows, 24);
  ensureNodePtySpawnHelperExecutable();
  const terminal = pty.spawn(shell.command, shell.args, {
    name: "xterm-256color",
    cols,
    rows,
    cwd,
    env: {
      ...process.env,
      TERM: "xterm-256color",
    },
  });

  const session: TerminalSession = {
    id,
    ownerId: owner.id,
    process: terminal,
    shell: shell.label,
    cwd,
  };
  sessions.set(id, session);

  terminal.onData((data) => {
    if (!owner.isDestroyed()) {
      owner.send("terminal:data", { id, data });
    }
  });
  terminal.onExit((event) => {
    sessions.delete(id);
    for (const listener of terminalExitListeners) {
      listener({ id, pid: terminal.pid, cwd });
    }
    if (!owner.isDestroyed()) {
      owner.send("terminal:exit", {
        id,
        exitCode: event.exitCode,
        signal: event.signal,
      });
    }
  });
  owner.once("destroyed", () => {
    killTerminalSession(id);
  });

  return {
    id,
    shell: shell.label,
    cwd,
    pid: terminal.pid,
  };
}

export function writeTerminalSession(id: string, data: string) {
  const session = sessions.get(id);
  if (!session) {
    return;
  }
  session.process.write(data);
}

export function resizeTerminalSession(id: string, cols: number, rows: number) {
  const session = sessions.get(id);
  if (!session) {
    return;
  }
  session.process.resize(clampDimension(cols, 80), clampDimension(rows, 24));
}

export function killTerminalSession(id: string) {
  const session = sessions.get(id);
  if (!session) {
    return;
  }
  sessions.delete(id);
  try {
    session.process.kill();
  } catch (error) {
    console.warn("[reml-ide] failed to kill terminal session", id, error);
  }
}

export function killTerminalSessionsForWebContents(ownerId: number) {
  for (const session of sessions.values()) {
    if (session.ownerId === ownerId) {
      killTerminalSession(session.id);
    }
  }
}

export function killAllTerminalSessions() {
  for (const session of [...sessions.values()]) {
    killTerminalSession(session.id);
  }
}

export function onTerminalSessionExit(listener: (event: { id: string; pid: number; cwd: string }) => void) {
  terminalExitListeners.add(listener);
  return () => terminalExitListeners.delete(listener);
}

function defaultShell() {
  if (platform() === "win32") {
    const command = process.env.ComSpec ?? "powershell.exe";
    return {
      command,
      args: command.toLowerCase().endsWith("powershell.exe") ? ["-NoLogo"] : [],
      label: command,
    };
  }

  const command = process.env.SHELL || userInfo().shell || "/bin/sh";
  return {
    command,
    args: [] as string[],
    label: command,
  };
}

function normalizeCwd(cwd?: string | null) {
  if (cwd && isDirectory(cwd)) {
    return cwd;
  }
  return homedir();
}

function isDirectory(path: string) {
  try {
    return existsSync(path) && statSync(path).isDirectory();
  } catch {
    return false;
  }
}

function clampDimension(value: number | undefined, fallback: number) {
  if (!Number.isFinite(value) || !value) {
    return fallback;
  }
  return Math.max(2, Math.floor(value));
}

function ensureNodePtySpawnHelperExecutable() {
  if (platform() === "win32") {
    return;
  }

  const packageRoot = dirname(dirname(require.resolve("node-pty/lib/index.js")));
  const candidates = [
    join(packageRoot, "build", "Release", "spawn-helper"),
    join(packageRoot, "build", "Debug", "spawn-helper"),
    join(packageRoot, "prebuilds", `${platform()}-${arch()}`, "spawn-helper"),
  ];
  for (const candidate of candidates) {
    if (!existsSync(candidate)) {
      continue;
    }
    try {
      const mode = statSync(candidate).mode;
      if ((mode & 0o111) === 0) {
        chmodSync(candidate, mode | 0o755);
      }
    } catch (error) {
      console.warn("[reml-ide] failed to chmod node-pty spawn-helper", candidate, error);
    }
  }
}
