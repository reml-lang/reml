export type DebugSessionState =
  | "idle"
  | "starting"
  | "running"
  | "stopped"
  | "terminated"
  | "failed";

export type DebugBreakpointInput = {
  line: number;
  column?: number;
  condition?: string;
  logMessage?: string;
  enabled?: boolean;
};

export type DebugBreakpoint = DebugBreakpointInput & {
  id?: number;
  requestedLine?: number;
  requestedColumn?: number;
  verified: boolean;
  message?: string;
};

export type DebugLaunchConfig = {
  program: string;
  engine?: "aot" | "llvm_jit" | "mir";
  profile?: "normal" | "deterministic" | "debug" | "const";
  capabilities?: string[];
  engineOptions?: Record<string, unknown>;
  timeoutMs?: number;
  adapterPath?: string | null;
  cwd?: string | null;
  args?: string[];
  env?: Record<string, string>;
  stopOnEntry?: boolean;
  breakpoints?: Record<string, DebugBreakpointInput[]>;
};

export type DebugStackFrame = {
  id: number;
  name: string;
  sourcePath?: string | null;
  line: number;
  column: number;
  instructionPointerReference?: string;
};

export type DebugScope = {
  name: string;
  variablesReference: number;
  expensive?: boolean;
};

export type DebugVariable = {
  name: string;
  value: string;
  type?: string;
  variablesReference: number;
};

export type DebugEvaluateResult = {
  result: string;
  type?: string;
  variablesReference: number;
};

export type DebugDisassembledInstruction = {
  address: string;
  instruction: string;
  symbol?: string;
  location?: string;
  line?: number;
  column?: number;
};

export type DebugDisassembleResult = {
  frameId: number;
  memoryReference: string;
  instructions: DebugDisassembledInstruction[];
};

export type DebugArtifactLocationPreview = {
  status: "matched" | "nearest" | "missing" | "unknown";
  detail: string;
  path?: string;
  lineIndex?: number;
  lineIndexes?: number[];
  exact?: boolean;
};

export type DebugSessionSnapshot = {
  sessionId: string;
  state: DebugSessionState;
  adapterPath?: string;
  adapterId?: string;
  engine?: "aot" | "llvm_jit" | "mir";
  message?: string;
  activeThreadId?: number;
  activeFrame?: DebugStackFrame | null;
};

export type DebugEvent =
  | { kind: "sessionState"; state: DebugSessionState; reason?: string; message?: string }
  | { kind: "output"; category?: string; text: string }
  | { kind: "stopped"; reason: string; threadId?: number }
  | { kind: "continued"; threadId?: number }
  | { kind: "terminated"; reason?: string }
  | { kind: "artifacts"; mirPath?: string; tracePath?: string }
  | {
      kind: "breakpoint";
      path?: string;
      line?: number;
      requestedLine?: number;
      requestedColumn?: number;
      verified: boolean;
      message?: string;
    }
  | { kind: "stack"; threadId: number; frames: DebugStackFrame[] }
  | { kind: "scopes"; frameId: number; scopes: DebugScope[] }
  | { kind: "variables"; variablesReference: number; variables: DebugVariable[] };

export type DapProtocolMessage = {
  seq: number;
  type: "request" | "response" | "event";
  command?: string;
  event?: string;
  request_seq?: number;
  success?: boolean;
  message?: string;
  arguments?: Record<string, unknown>;
  body?: Record<string, unknown>;
};
