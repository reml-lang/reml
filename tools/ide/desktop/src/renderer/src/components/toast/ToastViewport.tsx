import { useEffect } from "react";
import type { ToastEntry } from "@/stores/toastStore";

type ToastViewportProps = {
  toasts: ToastEntry[];
  onDismiss: (id: string) => void;
};

export function ToastViewport({ toasts, onDismiss }: ToastViewportProps) {
  if (toasts.length === 0) {
    return null;
  }

  return (
    <div className="toast-viewport" aria-live="polite" aria-relevant="additions removals">
      {toasts.map((toast) => (
        <ToastCard key={toast.id} toast={toast} onDismiss={onDismiss} />
      ))}
    </div>
  );
}

function ToastCard({
  toast,
  onDismiss,
}: {
  toast: ToastEntry;
  onDismiss: (id: string) => void;
}) {
  useEffect(() => {
    const timer = window.setTimeout(() => onDismiss(toast.id), 5200);
    return () => window.clearTimeout(timer);
  }, [onDismiss, toast.id]);

  return (
    <section className={`toast-card toast-card--${toast.level}`}>
      <div className="toast-card__body">
        <strong>{toast.title}</strong>
        {toast.detail ? <span>{toast.detail}</span> : null}
      </div>
      <button type="button" className="toast-card__close" onClick={() => onDismiss(toast.id)}>
        Close
      </button>
    </section>
  );
}
