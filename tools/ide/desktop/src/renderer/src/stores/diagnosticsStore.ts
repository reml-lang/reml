import { create } from "zustand";
import type {
  DiagnosticOwnerState,
  LspDiagnosticItem,
  LspDiagnosticsEvent,
  ProblemSource,
} from "../types";

type DiagnosticsState = {
  diagnosticsByUri: Record<string, LspDiagnosticItem[]>;
  stateByUri: Record<string, DiagnosticOwnerState>;
  status: string;
  replaceDiagnostics: (events: LspDiagnosticsEvent[]) => void;
  markPathStale: (path: string, source?: ProblemSource) => void;
  markSourceStale: (source: ProblemSource) => void;
  clearAll: () => void;
  removePath: (path: string) => void;
  removePathTree: (path: string) => void;
  renamePath: (oldPath: string, newPath: string) => void;
  renamePathTree: (oldPath: string, newPath: string) => void;
  setStatus: (status: string) => void;
};

export const useDiagnosticsStore = create<DiagnosticsState>((set) => ({
  diagnosticsByUri: {},
  stateByUri: {},
  status: "診断待機中",
  replaceDiagnostics: (events) => {
    set((state) => {
      const nextDiagnostics = { ...state.diagnosticsByUri };
      const nextState = { ...state.stateByUri };
      const updatedAt = nowIsoString();
      for (const event of events) {
        nextDiagnostics[event.uri] = Array.isArray(event.diagnostics)
          ? event.diagnostics
          : [];
        nextState[event.uri] = {
          source: "lsp",
          owner: event.uri,
          freshness: event.diagnostics.length > 0 ? "fresh" : "cleared",
          updatedAt,
          generation: event.version ?? (state.stateByUri[event.uri]?.generation ?? 0) + 1,
        };
      }
      return {
        diagnosticsByUri: nextDiagnostics,
        stateByUri: nextState,
        status:
          events.length > 0 ? `診断更新: ${events.length} イベント` : state.status,
      };
    });
  },
  markPathStale: (path, source = "lsp") => {
    set((state) => {
      const uri = pathToFileUri(path);
      const current = state.stateByUri[uri];
      if (!current || current.source !== source || current.freshness === "stale") {
        return state;
      }
      return {
        stateByUri: {
          ...state.stateByUri,
          [uri]: {
            ...current,
            freshness: "stale",
            updatedAt: nowIsoString(),
          },
        },
        status: `診断 stale: ${path}`,
      };
    });
  },
  markSourceStale: (source) => {
    set((state) => {
      const updatedAt = nowIsoString();
      const nextState = Object.fromEntries(
        Object.entries(state.stateByUri).map(([uri, item]) => [
          uri,
          item.source === source && item.freshness === "fresh"
            ? { ...item, freshness: "stale" as const, updatedAt }
            : item,
        ]),
      );
      return {
        stateByUri: nextState,
        status: `${source} 診断を stale 化`,
      };
    });
  },
  clearAll: () => {
    set({
      diagnosticsByUri: {},
      stateByUri: {},
      status: "診断クリア: workspace",
    });
  },
  removePath: (path) => {
    set((state) => {
      const nextDiagnostics = { ...state.diagnosticsByUri };
      const nextState = { ...state.stateByUri };
      const uri = pathToFileUri(path);
      delete nextDiagnostics[uri];
      delete nextState[uri];
      return {
        diagnosticsByUri: nextDiagnostics,
        stateByUri: nextState,
        status: `診断クリア: ${path}`,
      };
    });
  },
  removePathTree: (path) => {
    set((state) => {
      const prefix = pathToFileUri(path).replace(/\/+$/, "");
      const nextDiagnostics = { ...state.diagnosticsByUri };
      const nextState = { ...state.stateByUri };
      for (const uri of Object.keys(nextDiagnostics)) {
        if (uri === prefix || uri.startsWith(`${prefix}/`)) {
          delete nextDiagnostics[uri];
          delete nextState[uri];
        }
      }
      return {
        diagnosticsByUri: nextDiagnostics,
        stateByUri: nextState,
        status: `診断クリア: ${path}`,
      };
    });
  },
  renamePath: (oldPath, newPath) => {
    set((state) => {
      const oldUri = pathToFileUri(oldPath);
      const newUri = pathToFileUri(newPath);
      const nextDiagnostics = { ...state.diagnosticsByUri };
      const nextState = { ...state.stateByUri };
      if (nextDiagnostics[oldUri]) {
        nextDiagnostics[newUri] = nextDiagnostics[oldUri];
        delete nextDiagnostics[oldUri];
      }
      if (nextState[oldUri]) {
        nextState[newUri] = { ...nextState[oldUri], owner: newUri };
        delete nextState[oldUri];
      }
      return { diagnosticsByUri: nextDiagnostics, stateByUri: nextState };
    });
  },
  renamePathTree: (oldPath, newPath) => {
    set((state) => {
      const oldPrefix = pathToFileUri(oldPath).replace(/\/+$/, "");
      const newPrefix = pathToFileUri(newPath).replace(/\/+$/, "");
      const nextDiagnostics: Record<string, LspDiagnosticItem[]> = {};
      const nextState: Record<string, DiagnosticOwnerState> = {};
      for (const [uri, diagnostics] of Object.entries(state.diagnosticsByUri)) {
        if (uri === oldPrefix || uri.startsWith(`${oldPrefix}/`)) {
          nextDiagnostics[`${newPrefix}${uri.slice(oldPrefix.length)}`] = diagnostics;
        } else {
          nextDiagnostics[uri] = diagnostics;
        }
      }
      for (const [uri, item] of Object.entries(state.stateByUri)) {
        if (uri === oldPrefix || uri.startsWith(`${oldPrefix}/`)) {
          const nextUri = `${newPrefix}${uri.slice(oldPrefix.length)}`;
          nextState[nextUri] = { ...item, owner: nextUri };
        } else {
          nextState[uri] = item;
        }
      }
      return { diagnosticsByUri: nextDiagnostics, stateByUri: nextState };
    });
  },
  setStatus: (status) => {
    set({ status });
  },
}));

function pathToFileUri(path: string) {
  return `file://${path}`;
}

function nowIsoString() {
  return new Date().toISOString();
}
