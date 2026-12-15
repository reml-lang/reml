import { create } from "zustand";
import {
  resourceSetEnabled,
  resourceSetHistorySamples,
  resourceSetSamplingInterval,
  resourceSetTrackDebugProcesses,
  resourceSetTrackIdeProcesses,
  resourceSetTrackRunProcesses,
  resourceSetTrackTerminalProcesses,
  resourceSnapshot,
} from "../electron";
import type { ResourceSnapshot } from "../../../shared/resourceMonitorModel";

type ResourceMonitorStatus = "idle" | "loading" | "ready" | "error";

type ResourceMonitorState = {
  snapshot: ResourceSnapshot;
  status: ResourceMonitorStatus;
  error: string | null;
  loadSnapshot: () => Promise<void>;
  applySnapshot: (snapshot: ResourceSnapshot) => void;
  setEnabled: (enabled: boolean) => Promise<void>;
  setSamplingInterval: (intervalMs: number) => Promise<void>;
  setHistorySamples: (historySamples: number) => Promise<void>;
  setTrackIdeProcesses: (enabled: boolean) => Promise<void>;
  setTrackTerminalProcesses: (enabled: boolean) => Promise<void>;
  setTrackDebugProcesses: (enabled: boolean) => Promise<void>;
  setTrackRunProcesses: (enabled: boolean) => Promise<void>;
};

export const EMPTY_RESOURCE_SNAPSHOT: ResourceSnapshot = {
  sampledAt: new Date(0).toISOString(),
  enabled: true,
  samples: [],
  summaries: [],
};

export const useResourceMonitorStore = create<ResourceMonitorState>((set) => ({
  snapshot: EMPTY_RESOURCE_SNAPSHOT,
  status: "idle",
  error: null,
  loadSnapshot: async () => {
    set({ status: "loading", error: null });
    try {
      const snapshot = await resourceSnapshot();
      set({ snapshot, status: "ready" });
    } catch (error) {
      set({ status: "error", error: String(error) });
    }
  },
  applySnapshot: (snapshot) => {
    set({ snapshot, status: "ready", error: null });
  },
  setEnabled: async (enabled) => {
    try {
      const snapshot = await resourceSetEnabled(enabled);
      set({ snapshot, status: "ready", error: null });
    } catch (error) {
      set({ status: "error", error: String(error) });
    }
  },
  setSamplingInterval: async (intervalMs) => {
    try {
      const snapshot = await resourceSetSamplingInterval(intervalMs);
      set({ snapshot, status: "ready", error: null });
    } catch (error) {
      set({ status: "error", error: String(error) });
    }
  },
  setHistorySamples: async (historySamples) => {
    try {
      const snapshot = await resourceSetHistorySamples(historySamples);
      set({ snapshot, status: "ready", error: null });
    } catch (error) {
      set({ status: "error", error: String(error) });
    }
  },
  setTrackIdeProcesses: async (enabled) => {
    try {
      const snapshot = await resourceSetTrackIdeProcesses(enabled);
      set({ snapshot, status: "ready", error: null });
    } catch (error) {
      set({ status: "error", error: String(error) });
    }
  },
  setTrackTerminalProcesses: async (enabled) => {
    try {
      const snapshot = await resourceSetTrackTerminalProcesses(enabled);
      set({ snapshot, status: "ready", error: null });
    } catch (error) {
      set({ status: "error", error: String(error) });
    }
  },
  setTrackDebugProcesses: async (enabled) => {
    try {
      const snapshot = await resourceSetTrackDebugProcesses(enabled);
      set({ snapshot, status: "ready", error: null });
    } catch (error) {
      set({ status: "error", error: String(error) });
    }
  },
  setTrackRunProcesses: async (enabled) => {
    try {
      const snapshot = await resourceSetTrackRunProcesses(enabled);
      set({ snapshot, status: "ready", error: null });
    } catch (error) {
      set({ status: "error", error: String(error) });
    }
  },
}));
