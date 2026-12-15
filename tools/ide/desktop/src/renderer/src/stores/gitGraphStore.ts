import { create } from "zustand";

import { gitCommitFiles, gitGraph } from "../electron";
import type { GitCommitFilesResult, GitGraphOptions, GitGraphResult } from "../types";

export type GitGraphLoadStatus = "idle" | "loading" | "ready" | "error";

type GitGraphState = {
  status: GitGraphLoadStatus;
  graph: GitGraphResult | null;
  error: string | null;
  selectedCommitHash: string | null;
  commitFilesStatus: GitGraphLoadStatus;
  commitFiles: GitCommitFilesResult | null;
  commitFilesError: string | null;
  maxCount: number;
  requestSeq: number;
  commitFilesRequestSeq: number;
  loadGraph: (rootPath: string, options?: GitGraphOptions) => Promise<void>;
  loadCommitFiles: (rootPath: string, commitHash: string) => Promise<void>;
  selectCommit: (hash: string | null) => void;
  clear: () => void;
};

export const useGitGraphStore = create<GitGraphState>((set, get) => ({
  status: "idle",
  graph: null,
  error: null,
  selectedCommitHash: null,
  commitFilesStatus: "idle",
  commitFiles: null,
  commitFilesError: null,
  maxCount: 30,
  requestSeq: 0,
  commitFilesRequestSeq: 0,
  loadGraph: async (rootPath, options = {}) => {
    const maxCount = options.maxCount ?? get().maxCount;
    const requestSeq = get().requestSeq + 1;
    set({
      status: "loading",
      error: null,
      maxCount,
      requestSeq,
    });
    try {
      const graph = await gitGraph(rootPath, { ...options, maxCount });
      if (get().requestSeq !== requestSeq) {
        return;
      }
      set((state) => ({
        status: "ready",
        graph,
        error: null,
        selectedCommitHash:
          state.selectedCommitHash && graph.commits.some((commit) => commit.hash === state.selectedCommitHash)
            ? state.selectedCommitHash
            : graph.commits[0]?.hash ?? null,
      }));
    } catch (error) {
      if (get().requestSeq !== requestSeq) {
        return;
      }
      set({
        status: "error",
        graph: null,
        error: error instanceof Error ? error.message : String(error),
        selectedCommitHash: null,
      });
    }
  },
  loadCommitFiles: async (rootPath, commitHash) => {
    const requestSeq = get().commitFilesRequestSeq + 1;
    set({
      commitFilesStatus: "loading",
      commitFiles: null,
      commitFilesError: null,
      commitFilesRequestSeq: requestSeq,
    });
    try {
      const commitFiles = await gitCommitFiles(rootPath, commitHash);
      if (get().commitFilesRequestSeq !== requestSeq) {
        return;
      }
      set({
        commitFilesStatus: "ready",
        commitFiles,
        commitFilesError: null,
      });
    } catch (error) {
      if (get().commitFilesRequestSeq !== requestSeq) {
        return;
      }
      set({
        commitFilesStatus: "error",
        commitFiles: null,
        commitFilesError: error instanceof Error ? error.message : String(error),
      });
    }
  },
  selectCommit: (hash) => {
    if (hash === get().selectedCommitHash) {
      return;
    }
    set({
      selectedCommitHash: hash,
      commitFilesStatus: hash ? "idle" : "idle",
      commitFiles: null,
      commitFilesError: null,
      commitFilesRequestSeq: get().commitFilesRequestSeq + 1,
    });
  },
  clear: () => {
    set((state) => ({
      status: "idle",
      graph: null,
      error: null,
      selectedCommitHash: null,
      commitFilesStatus: "idle",
      commitFiles: null,
      commitFilesError: null,
      requestSeq: state.requestSeq + 1,
      commitFilesRequestSeq: state.commitFilesRequestSeq + 1,
    }));
  },
}));
