import type { ReferenceListItem } from "@/types";

type PeekReferencesPanelProps = {
  open: boolean;
  references: ReferenceListItem[];
  status: string;
  onSelect: (item: ReferenceListItem) => void | Promise<void>;
  onClose: () => void;
};

export function PeekReferencesPanel({
  open,
  references,
  status,
  onSelect,
  onClose,
}: PeekReferencesPanelProps) {
  if (!open) {
    return null;
  }
  return (
    <section className="peek-references">
      <header>
        <strong>Peek References</strong>
        <span>{status}</span>
        <button type="button" onClick={onClose}>
          Close
        </button>
      </header>
      <div className="peek-references__list">
        {references.length > 0 ? (
          references.map((item) => (
            <button key={item.key} type="button" onClick={() => void onSelect(item)}>
              <span>{item.line}:{item.column}</span>
              <code>{item.path}</code>
            </button>
          ))
        ) : (
          <p>References はありません。</p>
        )}
      </div>
    </section>
  );
}
