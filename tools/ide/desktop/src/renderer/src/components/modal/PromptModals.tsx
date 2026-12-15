export type ConfirmDialogState = {
  title: string;
  detail?: string;
  confirmLabel?: string;
  cancelLabel?: string;
  danger?: boolean;
};

export type TextInputDialogState = {
  title: string;
  initialValue?: string;
  placeholder?: string;
  confirmLabel?: string;
};

type ConfirmDialogProps = ConfirmDialogState & {
  open: boolean;
  onCancel: () => void;
  onConfirm: () => void;
};

type TextInputDialogProps = TextInputDialogState & {
  open: boolean;
  onCancel: () => void;
  onSubmit: (value: string) => void;
};

export function ConfirmDialog({
  open,
  title,
  detail,
  confirmLabel = "Confirm",
  cancelLabel = "Cancel",
  danger = false,
  onCancel,
  onConfirm,
}: ConfirmDialogProps) {
  if (!open) {
    return null;
  }

  return (
    <div className="settings-modal-overlay" role="presentation" onClick={onCancel}>
      <section
        className="prompt-modal"
        role="dialog"
        aria-modal="true"
        aria-label={title}
        onClick={(event) => event.stopPropagation()}
      >
        <h2>{title}</h2>
        {detail ? <p>{detail}</p> : null}
        <div className="prompt-modal__actions">
          <button type="button" onClick={onCancel}>{cancelLabel}</button>
          <button
            type="button"
            className={danger ? "prompt-modal__danger" : undefined}
            onClick={onConfirm}
          >
            {confirmLabel}
          </button>
        </div>
      </section>
    </div>
  );
}

export function TextInputDialog({
  open,
  title,
  initialValue = "",
  placeholder,
  confirmLabel = "OK",
  onCancel,
  onSubmit,
}: TextInputDialogProps) {
  if (!open) {
    return null;
  }

  return (
    <div className="settings-modal-overlay" role="presentation" onClick={onCancel}>
      <section
        className="prompt-modal"
        role="dialog"
        aria-modal="true"
        aria-label={title}
        onClick={(event) => event.stopPropagation()}
      >
        <h2>{title}</h2>
        <form
          className="prompt-modal__form"
          onSubmit={(event) => {
            event.preventDefault();
            const form = event.currentTarget;
            const input = form.elements.namedItem("value");
            const value = input instanceof HTMLInputElement ? input.value.trim() : "";
            if (value) {
              onSubmit(value);
            }
          }}
        >
          <input
            name="value"
            autoFocus
            defaultValue={initialValue}
            placeholder={placeholder}
            aria-label={title}
          />
          <div className="prompt-modal__actions">
            <button type="button" onClick={onCancel}>Cancel</button>
            <button type="submit">{confirmLabel}</button>
          </div>
        </form>
      </section>
    </div>
  );
}
