#!/usr/bin/env node
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { spawn } from "node:child_process";

const timeoutMs = 20000;

async function main() {
const workspace = await mkdtemp(join(tmpdir(), "reml-ide-dap-smoke-"));

try {
  const lldbDap = await resolveCommand("xcrun", ["-f", "lldb-dap"]).catch(() =>
    resolveCommand("which", ["lldb-dap"]),
  );
  const clang = await resolveCommand("xcrun", ["-f", "clang"]).catch(() =>
    resolveCommand("which", ["clang"]),
  );
  const sdkPath = await resolveCommand("xcrun", ["--show-sdk-path"]).catch(() => "");
  const sourcePath = join(workspace, "debug_smoke.c");
  const programPath = join(workspace, "debug_smoke");
  await writeFile(
    sourcePath,
    [
      "int main(void) {",
      "  int value = 42;",
      "  return value == 42 ? 0 : 1;",
      "}",
      "",
    ].join("\n"),
    "utf8",
  );
  await run(clang, [
    "-g",
    "-O0",
    ...(sdkPath ? ["-isysroot", sdkPath] : []),
    sourcePath,
    "-o",
    programPath,
  ]);

  const client = new DapSmokeClient(lldbDap);
  await client.start();
  await client.request("initialize", {
    adapterID: "lldb",
    clientID: "reml-ide-smoke",
    clientName: "Reml IDE DAP Smoke",
    locale: "ja-JP",
    pathFormat: "path",
    linesStartAt1: true,
    columnsStartAt1: true,
    supportsVariableType: true,
    supportsRunInTerminalRequest: false,
  });
  try {
    await client.request("launch", {
      program: programPath,
      cwd: workspace,
      args: [],
      stopOnEntry: false,
    });
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    await client.request("disconnect", { terminateDebuggee: true }, 5000).catch(() => undefined);
    client.stop();
    if (isLaunchEnvironmentUnavailable(message)) {
      console.log(
        JSON.stringify(
          {
            ok: true,
            launchAvailable: false,
            reason: message,
            lldbDap,
            clang,
            sdkPath,
          },
          null,
          2,
        ),
      );
      return;
    }
    throw error;
  }
  const breakpointResponse = await client.request("setBreakpoints", {
    source: { path: sourcePath },
    breakpoints: [{ line: 2 }],
  });
  const breakpoints = breakpointResponse.body?.breakpoints ?? [];
  if (!Array.isArray(breakpoints) || !breakpoints.some((breakpoint) => breakpoint.verified)) {
    throw new Error(`breakpoint was not verified: ${JSON.stringify(breakpointResponse.body)}`);
  }
  await client.request("configurationDone", {});

  const stopped = await client.waitForEvent("stopped");
  const threadId = stopped.body?.threadId ?? stopped.arguments?.threadId;
  if (typeof threadId !== "number") {
    throw new Error(`stopped event did not include threadId: ${JSON.stringify(stopped)}`);
  }
  const stackTrace = await client.request("stackTrace", { threadId });
  const frames = stackTrace.body?.stackFrames ?? [];
  if (!Array.isArray(frames) || frames.length === 0) {
    throw new Error(`stackTrace returned no frames: ${JSON.stringify(stackTrace.body)}`);
  }
  const frameId = frames[0].id;
  const scopes = await client.request("scopes", { frameId });
  const scopeItems = scopes.body?.scopes ?? [];
  if (!Array.isArray(scopeItems) || scopeItems.length === 0) {
    throw new Error(`scopes returned no items: ${JSON.stringify(scopes.body)}`);
  }
  const localScope = scopeItems.find((scope) => /local/i.test(scope.name)) ?? scopeItems[0];
  const variables = await client.request("variables", {
    variablesReference: localScope.variablesReference,
  });
  const variableItems = variables.body?.variables ?? [];
  if (!Array.isArray(variableItems) || !variableItems.some((variable) => variable.name === "value")) {
    throw new Error(`variables did not include local value: ${JSON.stringify(variables.body)}`);
  }

  await client.request("disconnect", { terminateDebuggee: true }, 5000).catch(() => undefined);
  client.stop();
  console.log(
    JSON.stringify(
      {
        ok: true,
        launchAvailable: true,
        lldbDap,
        clang,
        sdkPath,
        sourcePath,
        programPath,
        stoppedReason: stopped.body?.reason ?? stopped.arguments?.reason,
        topFrame: frames[0].name,
        variableCount: variableItems.length,
      },
      null,
      2,
    ),
  );
} finally {
  await rm(workspace, { recursive: true, force: true });
}

function isLaunchEnvironmentUnavailable(message) {
  return /no such process|unable to locate debugserver|not allowed to attach/i.test(message);
}
}

function resolveCommand(command, args) {
  return new Promise((resolve, reject) => {
    const child = spawn(command, args, { stdio: ["ignore", "pipe", "pipe"] });
    let stdout = "";
    let stderr = "";
    child.stdout.on("data", (chunk) => {
      stdout += chunk.toString("utf8");
    });
    child.stderr.on("data", (chunk) => {
      stderr += chunk.toString("utf8");
    });
    child.on("error", reject);
    child.on("exit", (code) => {
      if (code === 0 && stdout.trim()) {
        resolve(stdout.trim());
      } else {
        reject(new Error(`${command} ${args.join(" ")} failed: ${stderr}`));
      }
    });
  });
}

function run(command, args) {
  return new Promise((resolve, reject) => {
    const child = spawn(command, args, { stdio: ["ignore", "pipe", "pipe"] });
    let stderr = "";
    child.stderr.on("data", (chunk) => {
      stderr += chunk.toString("utf8");
    });
    child.on("error", reject);
    child.on("exit", (code) => {
      if (code === 0) {
        resolve();
      } else {
        reject(new Error(`${command} failed with ${code}: ${stderr}`));
      }
    });
  });
}

class DapSmokeClient {
  constructor(adapterPath) {
    this.adapterPath = adapterPath;
    this.buffer = Buffer.alloc(0);
    this.nextSeq = 1;
    this.pending = new Map();
    this.events = [];
    this.eventWaiters = new Map();
  }

  start() {
    this.child = spawn(this.adapterPath, [], { stdio: ["pipe", "pipe", "pipe"] });
    this.child.stdout.on("data", (chunk) => this.handleData(chunk));
    this.child.stderr.on("data", (chunk) => process.stderr.write(chunk));
    this.child.on("exit", (code, signal) => {
      for (const pending of this.pending.values()) {
        pending.reject(new Error(`adapter exited: code=${code} signal=${signal}`));
      }
      this.pending.clear();
    });
  }

  request(command, args = {}, requestTimeoutMs = timeoutMs) {
    const seq = this.nextSeq++;
    const payload = JSON.stringify({
      seq,
      type: "request",
      command,
      arguments: args,
    });
    const message = `Content-Length: ${Buffer.byteLength(payload, "utf8")}\r\n\r\n${payload}`;
    const response = new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(seq);
        reject(new Error(`DAP request timed out: ${command}`));
      }, requestTimeoutMs);
      this.pending.set(seq, { resolve, reject, timer });
    });
    this.child.stdin.write(message);
    return response.then((value) => {
      if (value.success === false) {
        throw new Error(value.message || `${command} failed`);
      }
      return value;
    });
  }

  waitForEvent(eventName) {
    const existing = this.events.find((event) => event.event === eventName);
    if (existing) {
      return Promise.resolve(existing);
    }
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        reject(new Error(`DAP event timed out: ${eventName}`));
      }, timeoutMs);
      const waiters = this.eventWaiters.get(eventName) ?? [];
      waiters.push((event) => {
        clearTimeout(timer);
        resolve(event);
      });
      this.eventWaiters.set(eventName, waiters);
    });
  }

  stop() {
    this.child?.kill();
  }

  handleData(chunk) {
    this.buffer = Buffer.concat([this.buffer, chunk]);
    while (true) {
      const headerEnd = this.buffer.indexOf("\r\n\r\n");
      if (headerEnd < 0) {
        return;
      }
      const header = this.buffer.subarray(0, headerEnd).toString("utf8");
      const match = /^Content-Length:\s*(\d+)/im.exec(header);
      if (!match) {
        throw new Error(`invalid DAP header: ${header}`);
      }
      const length = Number(match[1]);
      const start = headerEnd + 4;
      const end = start + length;
      if (this.buffer.length < end) {
        return;
      }
      const message = JSON.parse(this.buffer.subarray(start, end).toString("utf8"));
      this.buffer = this.buffer.subarray(end);
      this.handleMessage(message);
    }
  }

  handleMessage(message) {
    if (message.type === "response") {
      const pending = this.pending.get(message.request_seq);
      if (!pending) {
        return;
      }
      this.pending.delete(message.request_seq);
      clearTimeout(pending.timer);
      pending.resolve(message);
      return;
    }
    if (message.type === "event") {
      this.events.push(message);
      const waiters = this.eventWaiters.get(message.event) ?? [];
      this.eventWaiters.delete(message.event);
      for (const waiter of waiters) {
        waiter(message);
      }
    }
  }
}

await main();
