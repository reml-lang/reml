import type { WebContents } from "electron";
import { DapClient } from "./dap_client";
import { resolveDebugAdapter } from "./adapter_resolver";
import type {
  DapProtocolMessage,
  DebugBreakpoint,
  DebugBreakpointInput,
  DebugEvent,
  DebugLaunchConfig,
  DebugScope,
  DebugDisassembledInstruction,
  DebugSessionSnapshot,
  DebugSessionState,
  DebugStackFrame,
  DebugVariable,
} from "./debug_types";

type DebugResourceHooks = {
  onAdapterStart?: (process: { pid: number; adapterPath: string; sessionId: string }) => void;
  onAdapterExit?: (process: { pid: number | null; adapterPath?: string; sessionId: string }) => void;
  onDebuggeeStart?: (process: {
    pid: number;
    name?: string;
    targetPath?: string;
    sessionId: string;
  }) => void;
  onDebuggeeExit?: (process: { pid: number | null; sessionId: string }) => void;
};

let debugSessionSequence = 0;

export class DebugSessionManager {
  private client: DapClient | null = null;
  private sessionId = "debug-main";
  private state: DebugSessionState = "idle";
  private adapterPath: string | undefined;
  private adapterId: string | undefined;
  private engine: "aot" | "llvm_jit" | "mir" | undefined;
  private activeThreadId: number | undefined;
  private activeFrame: DebugStackFrame | null = null;
  private webContents: WebContents | null = null;
  private resourceHooks: DebugResourceHooks = {};
  private adapterPid: number | null = null;
  private debuggeePid: number | null = null;

  constructor(webContents?: WebContents) {
    this.webContents = webContents ?? null;
  }

  setWebContents(webContents: WebContents | null) {
    this.webContents = webContents;
  }

  setResourceHooks(hooks: DebugResourceHooks) {
    this.resourceHooks = hooks;
  }

  snapshot(): DebugSessionSnapshot {
    return {
      sessionId: this.sessionId,
      state: this.state,
      adapterPath: this.adapterPath,
      adapterId: this.adapterId,
      engine: this.engine,
      activeThreadId: this.activeThreadId,
      activeFrame: this.activeFrame,
    };
  }

  async start(config: DebugLaunchConfig): Promise<DebugSessionSnapshot> {
    await this.stop();
    this.sessionId = `debug-main-${Date.now()}-${++debugSessionSequence}`;
    this.setState("starting");
    try {
      const engine = config.engine ?? "aot";
      const resolution = await resolveDebugAdapter(engine, config.adapterPath);
      this.adapterPath = resolution.path;
      this.adapterId = resolution.adapterId;
      this.engine = engine;
      for (const warning of resolution.warnings) {
        this.emit({ kind: "output", category: "stderr", text: `${warning}\n` });
      }

      const client = new DapClient();
      this.client = client;
      client.on("event", (message: DapProtocolMessage) => {
        void this.handleDapEvent(message).catch((error: unknown) => {
          const message = error instanceof Error ? error.message : String(error);
          if (this.client) {
            this.emit({ kind: "output", category: "stderr", text: `${message}\n` });
          }
        });
      });
      client.on("output", (text: string) => {
        this.emit({ kind: "output", category: "stderr", text });
      });
      client.on("exit", () => {
        this.clearDebuggeeResource();
        this.resourceHooks.onAdapterExit?.({
          pid: this.adapterPid,
          adapterPath: this.adapterPath,
          sessionId: this.sessionId,
        });
        this.adapterPid = null;
        if (this.state !== "terminated" && this.state !== "idle") {
          this.setState("terminated", "adapter exited");
          this.emit({ kind: "terminated", reason: "adapter exited" });
        }
      });
      client.on("error", (error: Error) => {
        this.setState("failed", error.message);
      });

      client.start(resolution.path, resolution.args);
      this.adapterPid = client.pid();
      if (this.adapterPid != null) {
        this.resourceHooks.onAdapterStart?.({
          pid: this.adapterPid,
          adapterPath: resolution.path,
          sessionId: this.sessionId,
        });
      }
      await client.request("initialize", {
        adapterID: resolution.adapterId,
        clientID: "reml-ide",
        clientName: "Reml IDE",
        locale: "ja-JP",
        pathFormat: "path",
        linesStartAt1: true,
        columnsStartAt1: true,
        supportsVariableType: true,
        supportsVariablePaging: true,
        supportsRunInTerminalRequest: false,
      });

      await client.request("launch", {
        program: config.program,
        cwd: config.cwd || undefined,
        args: config.args ?? [],
        env: config.env ?? {},
        stopOnEntry: config.stopOnEntry ?? false,
        engine,
        profile: config.profile ?? "debug",
        capabilities: config.capabilities ?? [],
        engineOptions: config.engineOptions ?? {},
        timeoutMs: config.timeoutMs,
      });
      for (const [path, breakpoints] of Object.entries(config.breakpoints ?? {})) {
        await this.setBreakpoints(path, breakpoints);
      }
      await client.request("configurationDone", {});
      void this.detectDebuggeeWithLldbCommand();
      this.setState("running");
      return this.snapshot();
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      await this.stop();
      this.setState("failed", message);
      throw new Error(message);
    }
  }

  async stop() {
    const client = this.client;
    this.client = null;
    this.clearDebuggeeResource();
    if (client) {
      const adapterPid = this.adapterPid;
      try {
        await client.request("disconnect", { terminateDebuggee: true }, 3000);
      } catch {
        // Adapter が初期化前に失敗した場合でも process cleanup を優先する。
      }
      client.stop();
      this.resourceHooks.onAdapterExit?.({
        pid: adapterPid,
        adapterPath: this.adapterPath,
        sessionId: this.sessionId,
      });
    }
    this.adapterPid = null;
    this.activeThreadId = undefined;
    this.activeFrame = null;
    this.setState("idle");
  }

  async setBreakpoints(path: string, breakpoints: DebugBreakpointInput[]) {
    const client = this.requireClient();
    const enabledBreakpoints = breakpoints.filter((breakpoint) => breakpoint.enabled !== false);
    const response = await client.request("setBreakpoints", {
      source: { path },
      breakpoints: enabledBreakpoints.map((breakpoint) => ({
          line: breakpoint.line,
          column: breakpoint.column,
          condition: breakpoint.condition,
          logMessage: breakpoint.logMessage,
        })),
    });
    const rawBreakpoints = Array.isArray(response.body?.breakpoints)
      ? response.body.breakpoints
      : [];
    const result = rawBreakpoints.map((item, index): DebugBreakpoint => {
      const raw = item as {
        id?: number;
        line?: number;
        column?: number;
        verified?: boolean;
        message?: string;
      };
      const requested = enabledBreakpoints[index] ?? breakpoints[index];
      return {
        ...requested,
        id: raw.id,
        requestedLine: requested?.line,
        requestedColumn: requested?.column,
        line: raw.line ?? requested?.line ?? 1,
        column: raw.column ?? requested?.column,
        verified: Boolean(raw.verified),
        message: raw.message,
      };
    });
    for (const breakpoint of result) {
      this.emit({
        kind: "breakpoint",
        path,
        line: breakpoint.line,
        requestedLine: breakpoint.requestedLine,
        requestedColumn: breakpoint.requestedColumn,
        verified: breakpoint.verified,
        message: breakpoint.message,
      });
    }
    return { path, breakpoints: result };
  }

  async continue(threadId?: number) {
    const id = threadId ?? this.activeThreadId;
    await this.requireClient().request("continue", { threadId: id });
    this.setState("running");
  }

  async pause(threadId?: number) {
    await this.requireClient().request("pause", { threadId: threadId ?? this.activeThreadId });
  }

  async stepOver(threadId?: number) {
    await this.requireClient().request("next", { threadId: threadId ?? this.activeThreadId });
    this.setState("running");
  }

  async stepInto(threadId?: number) {
    await this.requireClient().request("stepIn", { threadId: threadId ?? this.activeThreadId });
    this.setState("running");
  }

  async stepOut(threadId?: number) {
    await this.requireClient().request("stepOut", { threadId: threadId ?? this.activeThreadId });
    this.setState("running");
  }

  async stackTrace(threadId: number) {
    const response = await this.requireClient().request("stackTrace", { threadId });
    return normalizeStackFrames(response.body?.stackFrames);
  }

  async scopes(frameId: number) {
    const response = await this.requireClient().request("scopes", { frameId });
    return normalizeScopes(response.body?.scopes);
  }

  async variables(variablesReference: number) {
    const response = await this.requireClient().request("variables", { variablesReference });
    return normalizeVariables(response.body?.variables);
  }

  async evaluate(expression: string, frameId?: number, context: "repl" | "watch" = "repl") {
    const response = await this.requireClient().request("evaluate", {
      expression,
      frameId,
      context,
    });
    const body = response.body ?? {};
    return {
      result: typeof body.result === "string" ? body.result : "",
      type: typeof body.type === "string" ? body.type : undefined,
      variablesReference:
        typeof body.variablesReference === "number" ? body.variablesReference : 0,
    };
  }

  async disassemble(frameId?: number, instructionCount = 32, instructionOffset = -16) {
    const frame = this.resolveFrame(frameId);
    const memoryReference = frame?.instructionPointerReference;
    if (!frame) {
      throw new Error("current frame is unavailable.");
    }
    if (!memoryReference) {
      const result = await this.disassembleWithLldbCommand(frame, instructionCount);
      if (result.instructions.length > 0) {
        return result;
      }
      throw new Error("current frame does not provide an instruction pointer reference.");
    }
    const response = await this.requireClient().request("disassemble", {
      memoryReference,
      instructionOffset,
      instructionCount,
      resolveSymbols: true,
    });
    return {
      frameId: frame.id,
      memoryReference,
      instructions: normalizeDisassembledInstructions(response.body?.instructions),
    };
  }

  private async disassembleWithLldbCommand(frame: DebugStackFrame, instructionCount: number) {
    const expressions = [
      `disassemble --frame --count ${instructionCount}`,
      `disassemble -f -c ${instructionCount}`,
    ];
    let lastError: unknown = null;
    for (const expression of expressions) {
      try {
        const result = await this.evaluate(expression, frame.id, "repl");
        const disassembly = parseLldbDisassemblyText(result.result);
        if (disassembly.instructions.length > 0) {
          return {
            frameId: frame.id,
            memoryReference:
              frame.instructionPointerReference ??
              disassembly.currentAddress ??
              disassembly.instructions[0]?.address ??
              "lldb-command",
            instructions: disassembly.instructions,
          };
        }
      } catch (error) {
        lastError = error;
      }
    }
    if (lastError) {
      throw lastError;
    }
    return { frameId: frame.id, memoryReference: frame.instructionPointerReference ?? "lldb-command", instructions: [] };
  }

  private async handleDapEvent(message: DapProtocolMessage) {
    if (message.event === "remlArtifacts") {
      const args = message.body ?? message.arguments ?? {};
      this.emit({
        kind: "artifacts",
        mirPath: typeof args.mirPath === "string" ? args.mirPath : undefined,
        tracePath: typeof args.tracePath === "string" ? args.tracePath : undefined,
      });
      return;
    }
    if (message.event === "output") {
      const args = message.body ?? message.arguments ?? {};
      this.emit({
        kind: "output",
        category: typeof args.category === "string" ? args.category : undefined,
        text: typeof args.output === "string" ? args.output : "",
      });
      return;
    }
    if (message.event === "process") {
      this.trackDebuggeeFromDapProcessEvent(message);
      return;
    }
    if (message.event === "stopped") {
      const args = message.body ?? message.arguments ?? {};
      const threadId = typeof args.threadId === "number" ? args.threadId : undefined;
      this.activeThreadId = threadId;
      this.setState("stopped", typeof args.reason === "string" ? args.reason : "stopped");
      this.emit({
        kind: "stopped",
        reason: typeof args.reason === "string" ? args.reason : "stopped",
        threadId,
      });
      if (threadId !== undefined) {
        const frames = await this.stackTrace(threadId);
        this.activeFrame = frames[0] ?? null;
        this.emit({ kind: "stack", threadId, frames });
        if (this.activeFrame) {
          const scopes = await this.scopes(this.activeFrame.id);
          this.emit({ kind: "scopes", frameId: this.activeFrame.id, scopes });
          const locals = scopes.find((scope) => scope.name.toLowerCase().includes("local"));
          if (locals) {
            const variables = await this.variables(locals.variablesReference);
            this.emit({
              kind: "variables",
              variablesReference: locals.variablesReference,
              variables,
            });
          }
        }
      }
      return;
    }
    if (message.event === "continued") {
      const args = message.body ?? message.arguments ?? {};
      this.setState("running");
      this.emit({
        kind: "continued",
        threadId: typeof args.threadId === "number" ? args.threadId : undefined,
      });
      return;
    }
    if (message.event === "terminated" || message.event === "exited") {
      this.clearDebuggeeResource();
      this.setState("terminated");
      this.emit({ kind: "terminated", reason: message.event });
    }
  }

  private trackDebuggeeFromDapProcessEvent(message: DapProtocolMessage) {
    const args = message.body ?? message.arguments ?? {};
    const pid = typeof args.systemProcessId === "number" ? args.systemProcessId : null;
    if (pid == null || !Number.isFinite(pid) || pid <= 0) {
      return;
    }
    this.trackDebuggeeProcess({
      pid,
      name: typeof args.name === "string" ? args.name : undefined,
      targetPath: typeof args.name === "string" ? args.name : undefined,
    });
  }

  private async detectDebuggeeWithLldbCommand() {
    if (this.debuggeePid != null || !this.client) {
      return;
    }
    const client = this.client;
    try {
      const response = await client.request(
        "evaluate",
        {
          expression: "process status",
          context: "repl",
        },
        2500,
      );
      const result = typeof response.body?.result === "string" ? response.body.result : "";
      const parsed = parseLldbProcessStatus(result);
      if (parsed && this.client === client) {
        this.trackDebuggeeProcess(parsed);
      }
    } catch {
      // Some adapters do not accept LLDB commands at this point; DAP process event remains primary.
    }
  }

  private trackDebuggeeProcess(process: { pid: number; name?: string; targetPath?: string }) {
    if (this.debuggeePid === process.pid) {
      return;
    }
    this.clearDebuggeeResource();
    this.debuggeePid = process.pid;
    this.resourceHooks.onDebuggeeStart?.({
      ...process,
      sessionId: this.sessionId,
    });
  }

  private clearDebuggeeResource() {
    if (this.debuggeePid == null) {
      return;
    }
    const pid = this.debuggeePid;
    this.debuggeePid = null;
    this.resourceHooks.onDebuggeeExit?.({ pid, sessionId: this.sessionId });
  }

  private requireClient() {
    if (!this.client) {
      throw new Error("debug session is not running.");
    }
    return this.client;
  }

  private resolveFrame(frameId?: number) {
    if (frameId === undefined || this.activeFrame?.id === frameId) {
      return this.activeFrame;
    }
    return null;
  }

  private setState(state: DebugSessionState, reason?: string) {
    this.state = state;
    this.emit({ kind: "sessionState", state, reason, message: reason });
  }

  private emit(event: DebugEvent) {
    if (!this.webContents || this.webContents.isDestroyed()) {
      return;
    }
    try {
      this.webContents.send("debug:event", event);
    } catch {
      // Window teardown can race with adapter shutdown during app quit.
    }
  }
}

function parseLldbProcessStatus(text: string): { pid: number; name?: string; targetPath?: string } | null {
  const pidMatch = /(?:Process\s+|pid\s*=\s*)(\d+)/i.exec(text);
  if (!pidMatch) {
    return null;
  }
  const pid = Number(pidMatch[1]);
  if (!Number.isFinite(pid) || pid <= 0) {
    return null;
  }
  const nameMatch = /(?:name|executable)\s*=\s*['"]?([^'",\n]+)['"]?/i.exec(text);
  const name = nameMatch?.[1]?.trim();
  return {
    pid,
    name: name || undefined,
    targetPath: name || undefined,
  };
}

function normalizeStackFrames(value: unknown): DebugStackFrame[] {
  if (!Array.isArray(value)) {
    return [];
  }
  return value.map((item) => {
    const raw = item as {
      id?: number;
      name?: string;
      source?: { path?: string };
      line?: number;
      column?: number;
      instructionPointerReference?: string;
    };
    return {
      id: raw.id ?? 0,
      name: raw.name ?? "<frame>",
      sourcePath: raw.source?.path ?? null,
      line: raw.line ?? 1,
      column: raw.column ?? 1,
      instructionPointerReference: raw.instructionPointerReference,
    };
  });
}

function normalizeScopes(value: unknown): DebugScope[] {
  if (!Array.isArray(value)) {
    return [];
  }
  return value.map((item) => {
    const raw = item as {
      name?: string;
      variablesReference?: number;
      expensive?: boolean;
    };
    return {
      name: raw.name ?? "scope",
      variablesReference: raw.variablesReference ?? 0,
      expensive: raw.expensive,
    };
  });
}

function normalizeDisassembledInstructions(value: unknown): DebugDisassembledInstruction[] {
  if (!Array.isArray(value)) {
    return [];
  }
  return value.map((item) => {
    const raw = item as {
      address?: string;
      instruction?: string;
      symbol?: string;
      location?: string;
      line?: number;
      column?: number;
    };
    return {
      address: raw.address ?? "",
      instruction: raw.instruction ?? "",
      symbol: raw.symbol,
      location: raw.location,
      line: raw.line,
      column: raw.column,
    };
  });
}

type ParsedLldbDisassembly = {
  instructions: DebugDisassembledInstruction[];
  currentAddress?: string;
};

function parseLldbDisassemblyText(text: string): ParsedLldbDisassembly {
  const instructions: DebugDisassembledInstruction[] = [];
  let currentAddress: string | undefined;
  let currentSymbol: string | undefined;

  for (const line of text.split(/\r?\n/)) {
    const parsed = parseLldbDisassemblyLine(line, currentSymbol);
    if (parsed.kind === "symbol") {
      currentSymbol = parsed.symbol;
      continue;
    }
    if (parsed.kind !== "instruction") {
      continue;
    }
    instructions.push(parsed.instruction);
    if (parsed.current) {
      currentAddress = parsed.instruction.address;
    }
  }

  return { instructions, currentAddress };
}

type ParsedLldbLine =
  | { kind: "empty" }
  | { kind: "symbol"; symbol: string }
  | { kind: "instruction"; instruction: DebugDisassembledInstruction; current: boolean };

function parseLldbDisassemblyLine(line: string, currentSymbol?: string): ParsedLldbLine {
  let trimmed = line.trim();
  if (!trimmed) {
    return { kind: "empty" };
  }

  const currentMatch = /^(?:->|=>|\*)\s*(.*)$/.exec(trimmed);
  const current = Boolean(currentMatch);
  if (currentMatch) {
    trimmed = currentMatch[1].trim();
  }

  const addressMatch = /^(0x[0-9a-fA-F]+)\s*(.*)$/.exec(trimmed);
  if (!addressMatch) {
    const symbol = parseLldbDisassemblySymbolHeader(trimmed);
    return symbol ? { kind: "symbol", symbol } : { kind: "empty" };
  }

  const address = addressMatch[1];
  let rest = addressMatch[2].trim();
  if (rest.startsWith(":")) {
    rest = rest.slice(1).trim();
  }

  let symbol = currentSymbol;
  const symbolMatch = /^<([^>]+)>\s*:?\s*(.*)$/.exec(rest);
  if (symbolMatch) {
    const lineSymbol = symbolMatch[1].trim();
    if (!isLldbOffsetSymbol(lineSymbol)) {
      symbol = lineSymbol;
    }
    rest = symbolMatch[2].trim();
  }
  if (rest.startsWith(":")) {
    rest = rest.slice(1).trim();
  }
  if (!rest) {
    return { kind: "empty" };
  }

  return {
    kind: "instruction",
    current,
    instruction: {
      address,
      instruction: rest,
      symbol,
    },
  };
}

function parseLldbDisassemblySymbolHeader(line: string) {
  if (!line.endsWith(":") || line.includes("0x")) {
    return null;
  }
  const symbol = line.slice(0, -1).trim();
  return symbol.length > 0 ? symbol : null;
}

function isLldbOffsetSymbol(symbol: string) {
  return /^\+\d+$/.test(symbol) || /^[+-]0x[0-9a-fA-F]+$/.test(symbol);
}

function normalizeVariables(value: unknown): DebugVariable[] {
  if (!Array.isArray(value)) {
    return [];
  }
  return value.map((item) => {
    const raw = item as {
      name?: string;
      value?: string;
      type?: string;
      variablesReference?: number;
    };
    return {
      name: raw.name ?? "<variable>",
      value: raw.value ?? "",
      type: raw.type,
      variablesReference: raw.variablesReference ?? 0,
    };
  });
}
