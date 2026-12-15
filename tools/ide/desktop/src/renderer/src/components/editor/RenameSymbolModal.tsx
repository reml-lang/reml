import type { NormalizedWorkspaceEdit } from "@/lib/workspaceEdit";
import { useEffect, useRef, useState } from "react";

export type RenamePreview = {
  newName: string;
  workspaceEdits: NormalizedWorkspaceEdit[];
  dirtyPaths: string[];
  editCount: number;
  sourceSummary?: string | null;
};

type RenameSymbolModalProps = {
  open: boolean;
  loading: boolean;
  error?: string | null;
  preview?: RenamePreview | null;
  labels: RenameSymbolModalLabels;
  onCancel: () => void;
  onPreview: (newName: string) => void | Promise<void>;
  onApply: () => void | Promise<void>;
};

export type RenameSymbolModalLabels = {
  title: string;
  close: string;
  newSymbolName: string;
  preview: string;
  summary: (fileCount: number, editCount: number) => string;
  newName: (name: string) => string;
  dirtyWarning: string;
  cancel: string;
  apply: string;
};

export function RenameSymbolModal({
  open,
  loading,
  error,
  preview,
  labels,
  onCancel,
  onPreview,
  onApply,
}: RenameSymbolModalProps) {
  const [value, setValue] = useState("");
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!open) {
      setValue("");
      return;
    }
    window.setTimeout(() => inputRef.current?.focus(), 0);
  }, [open]);

  if (!open) {
    return null;
  }

  return (
    <div className="settings-modal-overlay" role="presentation" onClick={onCancel}>
      <section
        className="rename-modal"
        role="dialog"
        aria-modal="true"
        aria-label={labels.title}
        onClick={(event) => event.stopPropagation()}
      >
        <header className="rename-modal__header">
          <h2>{labels.title}</h2>
          <button type="button" onClick={onCancel}>{labels.close}</button>
        </header>
        <form
          className="rename-modal__form"
          onSubmit={(event) => {
            event.preventDefault();
            if (value.trim()) {
              void onPreview(value.trim());
            }
          }}
        >
          <input
            ref={inputRef}
            value={value}
            onChange={(event) => setValue(event.target.value)}
            placeholder={labels.newSymbolName}
            aria-label={labels.newSymbolName}
          />
          <button type="submit" disabled={!value.trim() || loading}>
            {labels.preview}
          </button>
        </form>
        {error ? <p className="rename-modal__error">{error}</p> : null}
        {preview ? (
          <div className="rename-modal__preview">
            <div className="rename-modal__summary">
              <strong>{labels.summary(preview.workspaceEdits.length, preview.editCount)}</strong>
              <span>{labels.newName(preview.newName)}</span>
            </div>
            {preview.sourceSummary ? (
              <p className="rename-modal__warning">{preview.sourceSummary}</p>
            ) : null}
            {preview.dirtyPaths.length > 0 ? (
              <p className="rename-modal__warning">
                {labels.dirtyWarning}
              </p>
            ) : null}
            <div className="rename-modal__files">
              {preview.workspaceEdits.map((item) => (
                <div key={item.path} className="rename-modal__file">
                  <strong>{item.path}</strong>
                  <span>{item.edits.length} edits</span>
                </div>
              ))}
            </div>
            <div className="rename-modal__actions">
              <button type="button" onClick={onCancel}>{labels.cancel}</button>
              <button type="button" onClick={() => void onApply()} disabled={loading}>
                {labels.apply}
              </button>
            </div>
          </div>
        ) : null}
      </section>
    </div>
  );
}
