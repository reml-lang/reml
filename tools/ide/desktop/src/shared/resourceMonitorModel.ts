export type ResourceProcessRole =
  | "ide-main"
  | "ide-renderer"
  | "ide-gpu"
  | "ide-utility"
  | "rust-backend"
  | "lsp"
  | "terminal"
  | "lldb-dap"
  | "debuggee"
  | "run-target"
  | "build-stage";

export type ResourceProcessState = "running" | "exited" | "unavailable";

export type ResourceMetricSource =
  | "electron"
  | "ps"
  | "procfs"
  | "powershell"
  | "mock";

export type ResourceProcessDescriptor = {
  id: string;
  role: ResourceProcessRole;
  pid: number;
  label: string;
  runId?: string;
  targetPath?: string;
  parentId?: string;
  startedAt: string;
};

export type ResourceSample = ResourceProcessDescriptor & {
  sampledAt: string;
  cpuPercent: number | null;
  memoryBytes: number | null;
  peakMemoryBytes: number | null;
  source: ResourceMetricSource;
  state: ResourceProcessState;
  unavailableReason?: string;
};

export type ResourceProcessSummary = ResourceProcessDescriptor & {
  finishedAt?: string;
  maxCpuPercent: number | null;
  averageCpuPercent: number | null;
  peakMemoryBytes: number | null;
  lastMemoryBytes: number | null;
  sampleCount: number;
};

export type ResourceUsageSummary = {
  maxCpuPercent: number | null;
  averageCpuPercent: number | null;
  peakMemoryBytes: number | null;
  lastMemoryBytes: number | null;
  sampleCount: number;
};

export type ResourceSnapshot = {
  sampledAt: string;
  enabled: boolean;
  samples: ResourceSample[];
  summaries: ResourceProcessSummary[];
};
