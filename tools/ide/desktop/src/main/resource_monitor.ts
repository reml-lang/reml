import { app, type ProcessMetric } from "electron";
import { execFile } from "node:child_process";
import { platform } from "node:os";
import { promisify } from "node:util";
import type {
  ResourceMetricSource,
  ResourceProcessDescriptor,
  ResourceProcessRole,
  ResourceProcessSummary,
  ResourceSample,
  ResourceSnapshot,
} from "../shared/resourceMonitorModel";

const execFileAsync = promisify(execFile);

type ResourceMonitorOptions = {
  enabled?: boolean;
  includeElectronProcesses?: boolean;
  intervalMs?: number;
  historySamples?: number;
  onSnapshot?: (snapshot: ResourceSnapshot) => void;
  sampler?: ResourceSampler;
};

type ResourceSampler = (descriptor: ResourceProcessDescriptor) => Promise<SampleMetrics>;

type SampleMetrics = {
  cpuPercent: number | null;
  memoryBytes: number | null;
  source: ResourceMetricSource;
  unavailableReason?: string;
};

type RegisteredProcess = ResourceProcessDescriptor & {
  exitedAt?: string;
};

type SummaryAccumulator = ResourceProcessDescriptor & {
  finishedAt?: string;
  maxCpuPercent: number | null;
  totalCpuPercent: number;
  cpuSampleCount: number;
  peakMemoryBytes: number | null;
  lastMemoryBytes: number | null;
  sampleCount: number;
};

export class ResourceMonitor {
  private readonly processes = new Map<string, RegisteredProcess>();
  private readonly summaries = new Map<string, SummaryAccumulator>();
  private readonly sampler: ResourceSampler;
  private enabled: boolean;
  private includeElectronProcesses: boolean;
  private intervalMs: number;
  private historySamples: number;
  private timer: NodeJS.Timeout | null = null;
  private lastSnapshot: ResourceSnapshot = {
    sampledAt: new Date(0).toISOString(),
    enabled: true,
    samples: [],
    summaries: [],
  };
  private onSnapshot?: (snapshot: ResourceSnapshot) => void;

  constructor(options: ResourceMonitorOptions = {}) {
    this.enabled = options.enabled ?? true;
    this.includeElectronProcesses = options.includeElectronProcesses ?? true;
    this.intervalMs = clampInteger(options.intervalMs, 250, 60_000, 1000);
    this.historySamples = clampInteger(options.historySamples, 1, 1000, 60);
    this.onSnapshot = options.onSnapshot;
    this.sampler = options.sampler ?? sampleProcessByPlatform;
    this.lastSnapshot = {
      ...this.lastSnapshot,
      enabled: this.enabled,
    };
  }

  start() {
    if (this.timer || !this.enabled) {
      return;
    }
    this.timer = setInterval(() => {
      void this.sampleNow();
    }, this.intervalMs);
    void this.sampleNow();
  }

  dispose() {
    if (this.timer) {
      clearInterval(this.timer);
      this.timer = null;
    }
  }

  setEnabled(enabled: boolean) {
    this.enabled = enabled;
    if (!enabled) {
      this.dispose();
      this.lastSnapshot = {
        ...this.lastSnapshot,
        sampledAt: new Date().toISOString(),
        enabled,
      };
      this.onSnapshot?.(this.lastSnapshot);
      return this.lastSnapshot;
    }
    this.start();
    return this.lastSnapshot;
  }

  setSamplingInterval(intervalMs: number) {
    this.intervalMs = clampInteger(intervalMs, 250, 60_000, this.intervalMs);
    if (this.timer) {
      this.dispose();
      this.start();
    }
    return this.lastSnapshot;
  }

  setHistorySamples(historySamples: number) {
    this.historySamples = clampInteger(historySamples, 1, 1000, this.historySamples);
    return this.lastSnapshot;
  }

  setIncludeElectronProcesses(includeElectronProcesses: boolean) {
    this.includeElectronProcesses = includeElectronProcesses;
    void this.sampleNow();
    return this.lastSnapshot;
  }

  setSnapshotListener(listener?: (snapshot: ResourceSnapshot) => void) {
    this.onSnapshot = listener;
  }

  registerProcess(descriptor: Omit<ResourceProcessDescriptor, "id" | "startedAt"> & {
    id?: string;
    startedAt?: string;
  }) {
    const startedAt = descriptor.startedAt ?? new Date().toISOString();
    const registered: RegisteredProcess = {
      ...descriptor,
      id: descriptor.id ?? createProcessId(descriptor.role, descriptor.pid, startedAt),
      startedAt,
    };
    this.processes.set(registered.id, registered);
    this.ensureSummary(registered);
    return registered;
  }

  unregisterProcess(id: string, finishedAt = new Date().toISOString()) {
    const process = this.processes.get(id);
    if (!process) {
      return;
    }
    this.processes.delete(id);
    this.finishSummary(id, finishedAt);
  }

  snapshot() {
    return this.lastSnapshot;
  }

  history() {
    return summariesToList(this.summaries, this.historySamples);
  }

  async sampleNow() {
    const sampledAt = new Date().toISOString();
    if (!this.enabled) {
      this.lastSnapshot = {
        sampledAt,
        enabled: false,
        samples: [],
        summaries: this.history(),
      };
      this.onSnapshot?.(this.lastSnapshot);
      return this.lastSnapshot;
    }

    const samples: ResourceSample[] = [];
    if (this.includeElectronProcesses) {
      samples.push(...this.sampleElectronProcesses(sampledAt));
    }

    for (const descriptor of this.processes.values()) {
      const sample = await this.sampleRegisteredProcess(descriptor, sampledAt);
      samples.push(sample);
    }

    this.lastSnapshot = {
      sampledAt,
      enabled: true,
      samples,
      summaries: this.history(),
    };
    this.onSnapshot?.(this.lastSnapshot);
    return this.lastSnapshot;
  }

  private sampleElectronProcesses(sampledAt: string) {
    return app.getAppMetrics().map((metric) => {
      const descriptor = descriptorFromElectronMetric(metric);
      const sample: ResourceSample = {
        ...descriptor,
        sampledAt,
        cpuPercent: finiteOrNull(metric.cpu.percentCPUUsage),
        memoryBytes: kilobytesToBytes(metric.memory.workingSetSize),
        peakMemoryBytes: kilobytesToBytes(metric.memory.peakWorkingSetSize),
        source: "electron",
        state: "running",
      };
      this.updateSummary(sample);
      return sample;
    });
  }

  private async sampleRegisteredProcess(
    descriptor: RegisteredProcess,
    sampledAt: string,
  ): Promise<ResourceSample> {
    const metrics = await this.sampler(descriptor);
    const sample: ResourceSample = {
      ...descriptor,
      sampledAt,
      cpuPercent: metrics.cpuPercent,
      memoryBytes: metrics.memoryBytes,
      peakMemoryBytes: metrics.memoryBytes,
      source: metrics.source,
      state: metrics.unavailableReason ? "unavailable" : "running",
      unavailableReason: metrics.unavailableReason,
    };
    this.updateSummary(sample);
    if (sample.state !== "running") {
      this.finishSummary(descriptor.id, sampledAt);
    }
    return sample;
  }

  private ensureSummary(descriptor: ResourceProcessDescriptor) {
    if (this.summaries.has(descriptor.id)) {
      return;
    }
    this.summaries.set(descriptor.id, {
      ...descriptor,
      maxCpuPercent: null,
      totalCpuPercent: 0,
      cpuSampleCount: 0,
      peakMemoryBytes: null,
      lastMemoryBytes: null,
      sampleCount: 0,
    });
    trimSummaries(this.summaries, this.historySamples);
  }

  private updateSummary(sample: ResourceSample) {
    this.ensureSummary(sample);
    const summary = this.summaries.get(sample.id);
    if (!summary) {
      return;
    }
    summary.sampleCount += 1;
    if (sample.cpuPercent !== null) {
      summary.maxCpuPercent =
        summary.maxCpuPercent === null
          ? sample.cpuPercent
          : Math.max(summary.maxCpuPercent, sample.cpuPercent);
      summary.totalCpuPercent += sample.cpuPercent;
      summary.cpuSampleCount += 1;
    }
    if (sample.memoryBytes !== null) {
      summary.lastMemoryBytes = sample.memoryBytes;
      summary.peakMemoryBytes =
        summary.peakMemoryBytes === null
          ? sample.memoryBytes
          : Math.max(summary.peakMemoryBytes, sample.memoryBytes);
    }
    if (sample.state !== "running") {
      summary.finishedAt = sample.sampledAt;
    }
  }

  private finishSummary(id: string, finishedAt: string) {
    const summary = this.summaries.get(id);
    if (summary) {
      summary.finishedAt = finishedAt;
    }
  }
}

async function sampleProcessByPlatform(
  descriptor: ResourceProcessDescriptor,
): Promise<SampleMetrics> {
  if (platform() === "win32") {
    return sampleProcessExistsOnly(descriptor);
  }
  return sampleProcessWithPs(descriptor);
}

async function sampleProcessExistsOnly(
  descriptor: ResourceProcessDescriptor,
): Promise<SampleMetrics> {
  try {
    process.kill(descriptor.pid, 0);
    return {
      cpuPercent: null,
      memoryBytes: null,
      source: "powershell",
    };
  } catch (error) {
    return {
      cpuPercent: null,
      memoryBytes: null,
      source: "powershell",
      unavailableReason: error instanceof Error ? error.message : String(error),
    };
  }
}

async function sampleProcessWithPs(
  descriptor: ResourceProcessDescriptor,
): Promise<SampleMetrics> {
  try {
    const { stdout } = await execFileAsync("ps", [
      "-o",
      "pid=,ppid=,pcpu=,rss=,comm=",
      "-p",
      String(descriptor.pid),
    ]);
    const line = stdout.trim().split(/\r?\n/).find(Boolean);
    if (!line) {
      return {
        cpuPercent: null,
        memoryBytes: null,
        source: "ps",
        unavailableReason: "process is not listed by ps",
      };
    }
    const parsed = parsePsLine(line);
    return {
      cpuPercent: parsed.cpuPercent,
      memoryBytes: parsed.rssKilobytes === null ? null : kilobytesToBytes(parsed.rssKilobytes),
      source: "ps",
    };
  } catch (error) {
    return {
      cpuPercent: null,
      memoryBytes: null,
      source: "ps",
      unavailableReason: error instanceof Error ? error.message : String(error),
    };
  }
}

function parsePsLine(line: string) {
  const match = /^\s*(\d+)\s+(\d+)\s+([0-9.]+)\s+(\d+)\s*(.*)$/.exec(line);
  if (!match) {
    return {
      cpuPercent: null,
      rssKilobytes: null,
    };
  }
  return {
    cpuPercent: Number(match[3]),
    rssKilobytes: Number(match[4]),
  };
}

function descriptorFromElectronMetric(metric: ProcessMetric): ResourceProcessDescriptor {
  const role = roleFromElectronMetric(metric);
  const startedAt = new Date(metric.creationTime || Date.now()).toISOString();
  return {
    id: createProcessId(role, metric.pid, startedAt),
    role,
    pid: metric.pid,
    label: electronMetricLabel(metric),
    startedAt,
  };
}

function roleFromElectronMetric(metric: ProcessMetric): ResourceProcessRole {
  if (metric.type === "Browser") {
    return "ide-main";
  }
  if (metric.type === "Tab") {
    return "ide-renderer";
  }
  if (metric.type === "GPU") {
    return "ide-gpu";
  }
  return "ide-utility";
}

function electronMetricLabel(metric: ProcessMetric) {
  if (metric.name) {
    return metric.name;
  }
  if (metric.serviceName) {
    return metric.serviceName;
  }
  return metric.type;
}

function summariesToList(
  summaries: Map<string, SummaryAccumulator>,
  limit: number,
): ResourceProcessSummary[] {
  return [...summaries.values()]
    .sort((a, b) => b.startedAt.localeCompare(a.startedAt))
    .slice(0, limit)
    .map((summary) => ({
      id: summary.id,
      role: summary.role,
      pid: summary.pid,
      label: summary.label,
      runId: summary.runId,
      targetPath: summary.targetPath,
      parentId: summary.parentId,
      startedAt: summary.startedAt,
      finishedAt: summary.finishedAt,
      maxCpuPercent: summary.maxCpuPercent,
      averageCpuPercent:
        summary.cpuSampleCount > 0
          ? summary.totalCpuPercent / summary.cpuSampleCount
          : null,
      peakMemoryBytes: summary.peakMemoryBytes,
      lastMemoryBytes: summary.lastMemoryBytes,
      sampleCount: summary.sampleCount,
    }));
}

function trimSummaries(summaries: Map<string, SummaryAccumulator>, limit: number) {
  const entries = [...summaries.entries()].sort((a, b) =>
    b[1].startedAt.localeCompare(a[1].startedAt),
  );
  for (const [id] of entries.slice(limit)) {
    summaries.delete(id);
  }
}

function createProcessId(role: ResourceProcessRole, pid: number, startedAt: string) {
  return `${role}:${pid}:${startedAt}`;
}

function kilobytesToBytes(value: number | undefined) {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    return null;
  }
  return Math.max(0, Math.round(value * 1024));
}

function finiteOrNull(value: number | undefined) {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

function clampInteger(value: unknown, min: number, max: number, fallback: number) {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    return fallback;
  }
  return Math.max(min, Math.min(max, Math.round(value)));
}
