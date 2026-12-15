import type { NormalizedWorkspaceEdit } from "@/lib/workspaceEdit";

export type CodeActionPreviewItem = {
  title: string;
  actionKind?: string | null;
  sourcePath?: string | null;
  action: unknown;
  workspaceEdits: NormalizedWorkspaceEdit[];
  command?: { command: string; arguments: unknown[] } | null;
};

type CodeActionModalProps = {
  open: boolean;
  problemMessage?: string | null;
  items: CodeActionPreviewItem[];
  selectedIndex: number;
  labels: CodeActionModalLabels;
  onSelect: (index: number) => void;
  onCancel: () => void;
  onApply: () => void | Promise<void>;
  onApplyAll: () => void | Promise<void>;
  onPreviewWorkspaceAll: () => void | Promise<void>;
};

export type CodeActionModalLabels = {
  title: string;
  close: string;
  codeActions: string;
  files: (count: number) => string;
  edits: (count: number) => string;
  command: string;
  kind: string;
  source: string;
  noTextEditsCommand: string;
  noActionSelected: string;
  cancel: string;
  fixAllMatching: string;
  previewWorkspaceFixes: string;
  apply: string;
};

export function CodeActionModal({
  open,
  problemMessage,
  items,
  selectedIndex,
  labels,
  onSelect,
  onCancel,
  onApply,
  onApplyAll,
  onPreviewWorkspaceAll,
}: CodeActionModalProps) {
  if (!open) {
    return null;
  }

  const selected = items[selectedIndex] ?? null;
  const matchingCount = selected
    ? items.filter((item) => item.title === selected.title).length
    : 0;
  const editCount =
    selected?.workspaceEdits.reduce((total, item) => total + item.edits.length, 0) ?? 0;

  return (
    <div className="settings-modal-overlay" role="presentation" onClick={onCancel}>
      <section
        className="code-action-modal"
        role="dialog"
        aria-modal="true"
        aria-label={labels.title}
        onClick={(event) => event.stopPropagation()}
      >
        <header className="code-action-modal__header">
          <h2>{labels.title}</h2>
          <button type="button" onClick={onCancel}>{labels.close}</button>
        </header>
        {problemMessage ? <p className="code-action-modal__problem">{problemMessage}</p> : null}
        <div className="code-action-modal__body">
          <div className="code-action-modal__list" role="listbox" aria-label={labels.codeActions}>
            {items.map((item, index) => (
              <button
                key={`${item.title}-${index}`}
                type="button"
                className={`code-action-modal__item${index === selectedIndex ? " code-action-modal__item--active" : ""}`}
                onClick={() => onSelect(index)}
              >
                <strong>{item.title}</strong>
                <span>
                  {labels.files(item.workspaceEdits.length)}
                  {item.command ? ` / ${labels.command}` : ""}
                  {item.sourcePath ? ` / ${basename(item.sourcePath)}` : ""}
                </span>
              </button>
            ))}
          </div>
          <div className="code-action-modal__preview">
            {selected ? (
              <>
                <div className="code-action-modal__summary">
                  <strong>{selected.title}</strong>
                  <span>{labels.files(selected.workspaceEdits.length)} / {labels.edits(editCount)}</span>
                </div>
                {selected.actionKind || selected.sourcePath ? (
                  <p className="code-action-modal__command">
                    {selected.actionKind ? `${labels.kind}: ${selected.actionKind}` : ""}
                    {selected.actionKind && selected.sourcePath ? " / " : ""}
                    {selected.sourcePath ? `${labels.source}: ${selected.sourcePath}` : ""}
                  </p>
                ) : null}
                {selected.workspaceEdits.length > 0 ? (
                  <div className="code-action-modal__files">
                    {selected.workspaceEdits.map((item) => (
                      <div key={item.path} className="code-action-modal__file">
                        <strong>{item.path}</strong>
                        <span>{labels.edits(item.edits.length)}</span>
                      </div>
                    ))}
                  </div>
                ) : (
                  <p>{labels.noTextEditsCommand}</p>
                )}
                {selected.command ? (
                  <p className="code-action-modal__command">{labels.command}: {selected.command.command}</p>
                ) : null}
              </>
            ) : (
              <p>{labels.noActionSelected}</p>
            )}
          </div>
        </div>
        <div className="code-action-modal__actions">
          <button type="button" onClick={onCancel}>{labels.cancel}</button>
          <button
            type="button"
            onClick={() => void onApplyAll()}
            disabled={!selected || matchingCount < 2}
          >
            {labels.fixAllMatching}
          </button>
          <button type="button" onClick={() => void onPreviewWorkspaceAll()} disabled={!selected}>
            {labels.previewWorkspaceFixes}
          </button>
          <button type="button" onClick={() => void onApply()} disabled={!selected}>
            {labels.apply}
          </button>
        </div>
      </section>
    </div>
  );
}

function basename(path: string) {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
}
