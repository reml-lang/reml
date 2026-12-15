import { useMemo, useState, type ReactNode } from "react";
import type {
  LspDocumentSymbolItem,
  ReferenceListItem,
} from "@/types";
import type {
  WorkspaceHealthActionId,
  WorkspaceHealthItem,
  WorkspaceHealthStatus,
} from "../workspace/WorkspaceWelcome";
import type {
  ResourceProcessRole,
  ResourceSnapshot,
} from "../../../../shared/resourceMonitorModel";

type RightSidebarProps = {
  workspaceStatus: string;
  rootPath: string | null;
  workspacePath: string;
  problemsCount: number;
  diagnosticsStatus: string;
  commandPaletteOpen: boolean;
  layoutLabel: string;
  activePath: string | null;
  editorSelection: string;
  editorStatus: string;
  activeDirty: boolean | null;
  symbolPath: string | null;
  symbols: LspDocumentSymbolItem[];
  referenceStatus: string;
  references: ReferenceListItem[];
  healthItems: WorkspaceHealthItem[];
  resourceSnapshot: ResourceSnapshot;
  resourceWarningCpuPercent: number;
  resourceWarningMemoryMb: number;
  healthTitle: string;
  healthStatusLabels: Record<WorkspaceHealthStatus, string>;
  labels: RightSidebarLabels;
  onRefreshSymbols: () => void;
  onSelectSymbol: (path: string, line: number, column: number) => void | Promise<void>;
  onRefreshReferences: () => void;
  onSelectReference: (item: ReferenceListItem) => void | Promise<void>;
  onHealthAction: (actionId: WorkspaceHealthActionId) => void | Promise<void>;
};

export type RightSidebarLabels = {
  workspace: string;
  workspaceNotSelected: string;
  workspaceInputEmpty: string;
  editor: string;
  editorNoFile: string;
  file: string;
  selection: string;
  status: string;
  root: string;
  input: string;
  dirty: string;
  dirtyYes: string;
  dirtyNo: string;
  notAvailable: string;
  outline: string;
  refresh: string;
  outlineSummary: (count: number) => string;
  outlineEmptyWithFile: string;
  outlineEmptyNoFile: string;
  references: string;
  referencesSummary: (count: number) => string;
  findReferences: string;
  diagnostics: string;
  problems: string;
  problemsSummary: (count: number) => string;
  palette: string;
  paletteOpen: string;
  paletteClosed: string;
  layout: string;
  healthIssues: (count: number) => string;
  healthOk: string;
  resourceMonitor: string;
  resourceDisabled: string;
  resourceProcessesSummary: (count: number) => string;
  resourceWarningsSummary: (warnings: number, total: number) => string;
  resourcePid: string;
  resourceRole: string;
  resourceCpu: string;
  resourceMemory: string;
  resourcePeakMemory: string;
  resourceState: string;
  resourceWarning: string;
  resourceRoleFilter: string;
  resourceAllRoles: string;
};

export function RightSidebar({
  workspaceStatus,
  rootPath,
  workspacePath,
  problemsCount,
  diagnosticsStatus,
  commandPaletteOpen,
  layoutLabel,
  activePath,
  editorSelection,
  editorStatus,
  activeDirty,
  symbolPath,
  symbols,
  referenceStatus,
  references,
  healthItems,
  resourceSnapshot,
  resourceWarningCpuPercent,
  resourceWarningMemoryMb,
  healthTitle,
  healthStatusLabels,
  labels,
  onRefreshSymbols,
  onSelectSymbol,
  onRefreshReferences,
  onSelectReference,
  onHealthAction,
}: RightSidebarProps) {
  return (
    <div className="sidebar-body">
      <SidebarSection title={labels.workspace} summary={rootPath ? basename(rootPath) : labels.workspaceNotSelected} defaultOpen>
        <div className="sidebar-section__body">
          <InfoRow label={labels.status} value={workspaceStatus} />
          <InfoRow label={labels.root} value={rootPath ?? labels.workspaceNotSelected} />
          <InfoRow label={labels.input} value={workspacePath || labels.workspaceInputEmpty} />
        </div>
      </SidebarSection>
      <HealthSection
        title={healthTitle}
        items={healthItems}
        statusLabels={healthStatusLabels}
        labels={labels}
        onAction={onHealthAction}
      />
      <ResourceMonitorSection
        snapshot={resourceSnapshot}
        warningCpuPercent={resourceWarningCpuPercent}
        warningMemoryMb={resourceWarningMemoryMb}
        labels={labels}
      />
      <SidebarSection title={labels.editor} summary={activePath ? basename(activePath) : labels.editorNoFile} defaultOpen>
        <div className="sidebar-section__body">
          <InfoRow label={labels.file} value={activePath ?? labels.workspaceNotSelected} />
          <InfoRow label={labels.selection} value={editorSelection} />
          <InfoRow label={labels.status} value={editorStatus} />
          <InfoRow
            label={labels.dirty}
            value={activeDirty == null ? labels.notAvailable : activeDirty ? labels.dirtyYes : labels.dirtyNo}
          />
        </div>
      </SidebarSection>
      <OutlineSection
        activePath={activePath}
        symbolPath={symbolPath}
        symbols={symbols}
        labels={labels}
        onRefresh={onRefreshSymbols}
        onSelectSymbol={onSelectSymbol}
      />
      <ReferencesSection
        status={referenceStatus}
        references={references}
        labels={labels}
        onRefresh={onRefreshReferences}
        onSelectReference={onSelectReference}
      />
      <SidebarSection title={labels.diagnostics} summary={labels.problemsSummary(problemsCount)}>
        <div className="sidebar-section__body">
          <InfoRow label={labels.problems} value={String(problemsCount)} />
          <InfoRow label={labels.status} value={diagnosticsStatus} />
          <InfoRow label={labels.palette} value={commandPaletteOpen ? labels.paletteOpen : labels.paletteClosed} />
          <InfoRow label={labels.layout} value={layoutLabel} />
        </div>
      </SidebarSection>
    </div>
  );
}

function ResourceMonitorSection({
  snapshot,
  warningCpuPercent,
  warningMemoryMb,
  labels,
}: {
  snapshot: ResourceSnapshot;
  warningCpuPercent: number;
  warningMemoryMb: number;
  labels: RightSidebarLabels;
}) {
  const roles = useMemo(
    () => Array.from(new Set(snapshot.samples.map((sample) => sample.role))).sort(),
    [snapshot.samples],
  );
  const [roleFilter, setRoleFilter] = useState<ResourceProcessRole | "all">("all");
  const effectiveRoleFilter =
    roleFilter === "all" || roles.includes(roleFilter) ? roleFilter : "all";
  const warningMemoryBytes = warningMemoryMb * 1024 * 1024;
  const warningCount = snapshot.samples.filter((sample) =>
    isResourceSampleWarning(sample, warningCpuPercent, warningMemoryBytes),
  ).length;
  const samples = snapshot.samples
    .filter((sample) => effectiveRoleFilter === "all" || sample.role === effectiveRoleFilter)
    .sort((left, right) => {
      const leftWarning = isResourceSampleWarning(left, warningCpuPercent, warningMemoryBytes);
      const rightWarning = isResourceSampleWarning(right, warningCpuPercent, warningMemoryBytes);
      if (leftWarning !== rightWarning) {
        return leftWarning ? -1 : 1;
      }
      return left.label.localeCompare(right.label);
    })
    .slice(0, 6);
  return (
    <SidebarSection
      title={labels.resourceMonitor}
      summary={
        snapshot.enabled
          ? warningCount > 0
            ? labels.resourceWarningsSummary(warningCount, snapshot.samples.length)
            : labels.resourceProcessesSummary(snapshot.samples.length)
          : labels.resourceDisabled
      }
      defaultOpen={warningCount > 0}
    >
      <div className="sidebar-section__body">
        {!snapshot.enabled ? (
          <div className="sidebar-empty-state">{labels.resourceDisabled}</div>
        ) : samples.length === 0 ? (
          <>
            <ResourceRoleFilter
              roles={roles}
              value={effectiveRoleFilter}
              labels={labels}
              onChange={setRoleFilter}
            />
            <div className="sidebar-empty-state">{labels.notAvailable}</div>
          </>
        ) : (
          <>
            <ResourceRoleFilter
              roles={roles}
              value={effectiveRoleFilter}
              labels={labels}
              onChange={setRoleFilter}
            />
            <div className="resource-monitor-list">
              {samples.map((sample) => {
                const warning = isResourceSampleWarning(sample, warningCpuPercent, warningMemoryBytes);
                return (
                  <div className={`resource-monitor-item${warning ? " resource-monitor-item--warning" : ""}`} key={sample.id}>
                    <div className="resource-monitor-item__header">
                      <strong title={sample.label}>{sample.label}</strong>
                      <span>{warning ? labels.resourceWarning : sample.role}</span>
                    </div>
                    <InfoRow label={labels.resourcePid} value={String(sample.pid)} />
                    <InfoRow label={labels.resourceCpu} value={formatCpu(sample.cpuPercent)} />
                    <InfoRow label={labels.resourceMemory} value={formatBytes(sample.memoryBytes)} />
                    <InfoRow label={labels.resourcePeakMemory} value={formatBytes(sample.peakMemoryBytes)} />
                    <InfoRow label={labels.resourceState} value={sample.state} />
                  </div>
                );
              })}
            </div>
          </>
        )}
      </div>
    </SidebarSection>
  );
}

function isResourceSampleWarning(
  sample: ResourceSnapshot["samples"][number],
  warningCpuPercent: number,
  warningMemoryBytes: number,
) {
  return (
    (sample.cpuPercent != null && sample.cpuPercent >= warningCpuPercent) ||
    (sample.memoryBytes != null && sample.memoryBytes >= warningMemoryBytes)
  );
}

function ResourceRoleFilter({
  roles,
  value,
  labels,
  onChange,
}: {
  roles: ResourceProcessRole[];
  value: ResourceProcessRole | "all";
  labels: RightSidebarLabels;
  onChange: (value: ResourceProcessRole | "all") => void;
}) {
  if (roles.length <= 1) {
    return null;
  }
  return (
    <div className="resource-monitor-filter">
      <label>
        <span>{labels.resourceRoleFilter}</span>
        <select
          value={value}
          onChange={(event) => onChange(event.currentTarget.value as ResourceProcessRole | "all")}
        >
          <option value="all">{labels.resourceAllRoles}</option>
          {roles.map((role) => (
            <option value={role} key={role}>
              {role}
            </option>
          ))}
        </select>
      </label>
    </div>
  );
}

function SidebarSection({
  title,
  summary,
  defaultOpen = false,
  children,
}: {
  title: string;
  summary?: string;
  defaultOpen?: boolean;
  children: ReactNode;
}) {
  return (
    <details className="sidebar-section" open={defaultOpen}>
      <summary className="sidebar-section__header">
        <h2>{title}</h2>
        {summary ? <span className="sidebar-section__summary">{summary}</span> : null}
      </summary>
      {children}
    </details>
  );
}

function InfoRow({ label, value }: { label: string; value: string }) {
  return (
    <div className="info-row">
      <span className="info-row__label">{label}</span>
      <span className="info-row__value">{value}</span>
    </div>
  );
}

function HealthSection({
  title,
  items,
  statusLabels,
  labels,
  onAction,
}: {
  title: string;
  items: WorkspaceHealthItem[];
  statusLabels: Record<WorkspaceHealthStatus, string>;
  labels: RightSidebarLabels;
  onAction: (actionId: WorkspaceHealthActionId) => void | Promise<void>;
}) {
  const issueCount = items.filter((item) => item.status === "warning" || item.status === "error").length;
  return (
    <SidebarSection title={title} summary={issueCount ? labels.healthIssues(issueCount) : labels.healthOk} defaultOpen>
      <div className="sidebar-health">
        {items.map((item) => (
          <div className="sidebar-health__row" key={item.id}>
            <span
              className={`sidebar-health__state sidebar-health__state--${item.status}`}
              title={statusLabels[item.status]}
              aria-label={statusLabels[item.status]}
            />
            <span className="sidebar-health__label">{item.label}</span>
            <span className="sidebar-health__detail" title={item.detail}>
              {item.detail}
            </span>
            {item.actionId && item.actionLabel ? (
              <button
                type="button"
                aria-label={`${item.label}: ${item.actionLabel}`}
                onClick={() => void onAction(item.actionId!)}
              >
                {item.actionLabel}
              </button>
            ) : null}
          </div>
        ))}
      </div>
    </SidebarSection>
  );
}

function OutlineSection({
  activePath,
  symbolPath,
  symbols,
  labels,
  onRefresh,
  onSelectSymbol,
}: {
  activePath: string | null;
  symbolPath: string | null;
  symbols: LspDocumentSymbolItem[];
  labels: RightSidebarLabels;
  onRefresh: () => void;
  onSelectSymbol: (path: string, line: number, column: number) => void | Promise<void>;
}) {
  const canUseSymbols = Boolean(activePath);
  return (
    <SidebarSection title={labels.outline} summary={symbols.length ? labels.outlineSummary(symbols.length) : undefined} defaultOpen>
      <div className="sidebar-section__body">
        <div className="sidebar-section__toolbar">
          <button
            type="button"
            className="sidebar-section__action"
            onClick={onRefresh}
            disabled={!canUseSymbols}
          >
            {labels.refresh}
          </button>
        </div>
        {symbols.length > 0 && symbolPath ? (
          <ul className="outline-list">
            {symbols.map((symbol, index) => (
              <OutlineSymbolItem
                key={`${symbol.name}-${symbol.selectionRange.start.line}-${index}`}
                symbol={symbol}
                path={symbolPath}
                depth={0}
                onSelectSymbol={onSelectSymbol}
              />
            ))}
          </ul>
        ) : (
          <div className="sidebar-empty-state">
            {canUseSymbols ? labels.outlineEmptyWithFile : labels.outlineEmptyNoFile}
          </div>
        )}
      </div>
    </SidebarSection>
  );
}

function OutlineSymbolItem({
  symbol,
  path,
  depth,
  onSelectSymbol,
}: {
  symbol: LspDocumentSymbolItem;
  path: string;
  depth: number;
  onSelectSymbol: (path: string, line: number, column: number) => void | Promise<void>;
}) {
  const line = symbol.selectionRange.start.line + 1;
  const column = symbol.selectionRange.start.character + 1;
  return (
    <li>
      <button
        type="button"
        className="outline-item"
        style={{ paddingLeft: 10 + depth * 12 }}
        onClick={() => void onSelectSymbol(path, line, column)}
      >
        <span className="outline-item__name">{symbol.name}</span>
        <span className="outline-item__meta">
          {line}:{column}
        </span>
      </button>
      {symbol.children.length > 0 ? (
        <ul className="outline-list">
          {symbol.children.map((child, index) => (
            <OutlineSymbolItem
              key={`${child.name}-${child.selectionRange.start.line}-${index}`}
              symbol={child}
              path={path}
              depth={depth + 1}
              onSelectSymbol={onSelectSymbol}
            />
          ))}
        </ul>
      ) : null}
    </li>
  );
}

function ReferencesSection({
  status,
  references,
  labels,
  onRefresh,
  onSelectReference,
}: {
  status: string;
  references: ReferenceListItem[];
  labels: RightSidebarLabels;
  onRefresh: () => void;
  onSelectReference: (item: ReferenceListItem) => void | Promise<void>;
}) {
  return (
    <SidebarSection title={labels.references} summary={references.length ? labels.referencesSummary(references.length) : undefined}>
      <div className="sidebar-section__body">
        <div className="sidebar-section__toolbar">
          <button type="button" className="sidebar-section__action" onClick={onRefresh}>
            {labels.findReferences}
          </button>
        </div>
        <div className="sidebar-empty-state">{status}</div>
        {references.length > 0 ? (
          <ul className="references-list">
            {references.map((reference) => (
              <li key={reference.key}>
                <button
                  type="button"
                  className="reference-item"
                  onClick={() => void onSelectReference(reference)}
                >
                  <span className="reference-item__path">{basename(reference.path)}</span>
                  <span className="reference-item__meta">
                    {reference.line}:{reference.column}
                  </span>
                  <span className="reference-item__fullpath">{reference.path}</span>
                </button>
              </li>
            ))}
          </ul>
        ) : null}
      </div>
    </SidebarSection>
  );
}

function basename(path: string) {
  const normalized = path.replace(/\/+$/, "");
  const parts = normalized.split("/");
  return parts[parts.length - 1] || normalized;
}

function formatCpu(value: number | null) {
  if (value == null || !Number.isFinite(value)) {
    return "-";
  }
  return `${value.toFixed(value >= 10 ? 0 : 1)}%`;
}

function formatBytes(value: number | null) {
  if (value == null || !Number.isFinite(value)) {
    return "-";
  }
  const mib = value / 1024 / 1024;
  if (mib < 1024) {
    return `${mib.toFixed(mib >= 100 ? 0 : 1)} MiB`;
  }
  const gib = mib / 1024;
  return `${gib.toFixed(gib >= 10 ? 1 : 2)} GiB`;
}
