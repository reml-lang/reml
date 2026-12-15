import { create } from "zustand";
import type {
  DebugEvent,
  DebugScope,
  DebugSessionSnapshot,
  DebugSessionState,
  DebugStackFrame,
  DebugVariable,
} from "../types";

type DebugSessionStore = {
  state: DebugSessionState;
  sessionId?: string;
  adapterPath?: string;
  adapterId?: string;
  engine?: "aot" | "llvm_jit" | "mir";
  mirPath?: string;
  tracePath?: string;
  message?: string;
  activeThreadId?: number;
  activeFrame: DebugStackFrame | null;
  stackFrames: DebugStackFrame[];
  scopes: DebugScope[];
  variables: DebugVariable[];
  scopesByFrameId: Record<number, DebugScope[]>;
  variablesByReference: Record<number, DebugVariable[]>;
  expandedVariableReferences: Record<number, boolean>;
  output: string[];
  setActiveFrame: (frame: DebugStackFrame | null) => void;
  setVariableExpanded: (variablesReference: number, expanded: boolean) => void;
  applySnapshot: (snapshot: DebugSessionSnapshot) => void;
  ingestEvent: (event: DebugEvent) => void;
  clear: () => void;
};

export const useDebugSessionStore = create<DebugSessionStore>((set) => ({
  state: "idle",
  activeFrame: null,
  stackFrames: [],
  scopes: [],
  variables: [],
  scopesByFrameId: {},
  variablesByReference: {},
  expandedVariableReferences: {},
  output: [],
  setActiveFrame: (frame) => set({ activeFrame: frame }),
  setVariableExpanded: (variablesReference, expanded) =>
    set((state) => ({
      expandedVariableReferences: {
        ...state.expandedVariableReferences,
        [variablesReference]: expanded,
      },
    })),
  applySnapshot: (snapshot) =>
    set({
      state: snapshot.state,
      sessionId: snapshot.sessionId,
      adapterPath: snapshot.adapterPath,
      adapterId: snapshot.adapterId,
      engine: snapshot.engine,
      message: snapshot.message,
      activeThreadId: snapshot.activeThreadId,
      activeFrame: snapshot.activeFrame ?? null,
    }),
  ingestEvent: (event) =>
    set((state) => {
      if (event.kind === "sessionState") {
        return {
          state: event.state,
          message: event.message ?? event.reason,
        };
      }
      if (event.kind === "output") {
        return {
          output: [...state.output.slice(-300), event.text],
        };
      }
      if (event.kind === "artifacts") {
        return {
          mirPath: event.mirPath ?? state.mirPath,
          tracePath: event.tracePath ?? state.tracePath,
        };
      }
      if (event.kind === "stopped") {
        return {
          state: "stopped",
          message: event.reason,
          activeThreadId: event.threadId,
        };
      }
      if (event.kind === "continued") {
        return {
          state: "running",
          activeThreadId: event.threadId ?? state.activeThreadId,
          activeFrame: null,
          stackFrames: [],
          scopes: [],
          variables: [],
          scopesByFrameId: {},
          variablesByReference: {},
          expandedVariableReferences: {},
        };
      }
      if (event.kind === "terminated") {
        return {
          state: "terminated",
          message: event.reason,
          activeFrame: null,
          stackFrames: [],
          scopes: [],
          variables: [],
          scopesByFrameId: {},
          variablesByReference: {},
          expandedVariableReferences: {},
        };
      }
      if (event.kind === "stack") {
        return {
          activeThreadId: event.threadId,
          stackFrames: event.frames,
          activeFrame: event.frames[0] ?? null,
        };
      }
      if (event.kind === "scopes") {
        return {
          scopes: event.scopes,
          scopesByFrameId: {
            ...state.scopesByFrameId,
            [event.frameId]: event.scopes,
          },
        };
      }
      if (event.kind === "variables") {
        return {
          variables: event.variables,
          variablesByReference: {
            ...state.variablesByReference,
            [event.variablesReference]: event.variables,
          },
        };
      }
      return state;
    }),
  clear: () =>
    set({
      state: "idle",
      sessionId: undefined,
      adapterPath: undefined,
      adapterId: undefined,
      engine: undefined,
      mirPath: undefined,
      tracePath: undefined,
      message: undefined,
      activeThreadId: undefined,
      activeFrame: null,
      stackFrames: [],
      scopes: [],
      variables: [],
      scopesByFrameId: {},
      variablesByReference: {},
      expandedVariableReferences: {},
      output: [],
    }),
}));
