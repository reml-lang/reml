import { create } from "zustand";
import type { DebugBreakpoint, DebugBreakpointInput } from "../types";

export type StoredBreakpoint = DebugBreakpointInput & {
  id: string;
  verified?: boolean;
  message?: string;
  adjustedLine?: number;
  adjustedColumn?: number;
};

type BreakpointStore = {
  breakpointsByPath: Record<string, StoredBreakpoint[]>;
  toggleBreakpoint: (path: string, line: number) => void;
  removeBreakpoint: (path: string, breakpointId: string) => void;
  clearBreakpoints: (path?: string) => void;
  setBreakpointEnabled: (path: string, breakpointId: string, enabled: boolean) => void;
  setBreakpointVerification: (path: string, breakpoints: DebugBreakpoint[]) => void;
  clearWorkspaceBreakpoints: () => void;
  inputsByPath: () => Record<string, DebugBreakpointInput[]>;
};

export const useBreakpointStore = create<BreakpointStore>((set, get) => ({
  breakpointsByPath: {},
  toggleBreakpoint: (path, line) =>
    set((state) => {
      const current = state.breakpointsByPath[path] ?? [];
      const existing = current.find((breakpoint) => breakpoint.line === line);
      const next = existing
        ? current.filter((breakpoint) => breakpoint.line !== line)
        : [
            ...current,
            {
              id: `${path}:${line}`,
              line,
              enabled: true,
            },
          ].sort((a, b) => a.line - b.line);
      return {
        breakpointsByPath: updatePathBreakpoints(state.breakpointsByPath, path, next),
      };
    }),
  removeBreakpoint: (path, breakpointId) =>
    set((state) => ({
      breakpointsByPath: updatePathBreakpoints(
        state.breakpointsByPath,
        path,
        (state.breakpointsByPath[path] ?? []).filter((breakpoint) => breakpoint.id !== breakpointId),
      ),
    })),
  clearBreakpoints: (path) =>
    set((state) => {
      if (!path) {
        return { breakpointsByPath: {} };
      }
      return {
        breakpointsByPath: updatePathBreakpoints(state.breakpointsByPath, path, []),
      };
    }),
  setBreakpointEnabled: (path, breakpointId, enabled) =>
    set((state) => ({
      breakpointsByPath: updatePathBreakpoints(
        state.breakpointsByPath,
        path,
        (state.breakpointsByPath[path] ?? []).map((breakpoint) =>
          breakpoint.id === breakpointId
            ? {
                ...breakpoint,
                enabled,
                verified: enabled ? breakpoint.verified : undefined,
                message: enabled ? breakpoint.message : undefined,
                adjustedLine: enabled ? breakpoint.adjustedLine : undefined,
                adjustedColumn: enabled ? breakpoint.adjustedColumn : undefined,
              }
            : breakpoint,
        ),
      ),
    })),
  setBreakpointVerification: (path, breakpoints) =>
    set((state) => {
      const current = state.breakpointsByPath[path] ?? [];
      return {
        breakpointsByPath: updatePathBreakpoints(
          state.breakpointsByPath,
          path,
          current.map((breakpoint) => {
            if (breakpoint.enabled === false) {
              return breakpoint;
            }
            const verified = breakpoints.find(
              (item) => (item.requestedLine ?? item.line) === breakpoint.line,
            );
            const adjusted =
              verified && verified.line !== breakpoint.line
                ? `adjusted to ${verified.line}${verified.column ? `:${verified.column}` : ""}`
                : undefined;
            return verified
              ? {
                  ...breakpoint,
                  verified: verified.verified,
                  message: verified.message ?? adjusted,
                  id: verified.id ? String(verified.id) : breakpoint.id,
                  adjustedLine: verified.line,
                  adjustedColumn: verified.column,
              }
              : breakpoint;
          }),
        ),
      };
    }),
  clearWorkspaceBreakpoints: () => set({ breakpointsByPath: {} }),
  inputsByPath: () => {
    const result: Record<string, DebugBreakpointInput[]> = {};
    for (const [path, breakpoints] of Object.entries(get().breakpointsByPath)) {
      const enabledBreakpoints = breakpoints.filter((breakpoint) => breakpoint.enabled !== false);
      if (enabledBreakpoints.length === 0) {
        continue;
      }
      result[path] = enabledBreakpoints.map(({ line, column, condition, logMessage, enabled }) => ({
        line,
        column,
        condition,
        logMessage,
        enabled,
        }));
    }
    return result;
  },
}));

function updatePathBreakpoints(
  breakpointsByPath: Record<string, StoredBreakpoint[]>,
  path: string,
  breakpoints: StoredBreakpoint[],
) {
  const next = { ...breakpointsByPath };
  if (breakpoints.length === 0) {
    delete next[path];
  } else {
    next[path] = breakpoints;
  }
  return next;
}
