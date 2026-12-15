import { create } from "zustand";

export type ToastLevel = "info" | "success" | "warning" | "error";

export type ToastEntry = {
  id: string;
  level: ToastLevel;
  title: string;
  detail?: string;
  createdAtUnixMs: number;
};

type ToastStore = {
  toasts: ToastEntry[];
  addToast: (toast: Omit<ToastEntry, "id" | "createdAtUnixMs">) => string;
  dismissToast: (id: string) => void;
};

export const useToastStore = create<ToastStore>((set) => ({
  toasts: [],
  addToast: (toast) => {
    const id = `${Date.now()}-${Math.random().toString(36).slice(2)}`;
    set((state) => ({
      toasts: [
        ...state.toasts,
        {
          ...toast,
          id,
          createdAtUnixMs: Date.now(),
        },
      ].slice(-5),
    }));
    return id;
  },
  dismissToast: (id) =>
    set((state) => ({
      toasts: state.toasts.filter((toast) => toast.id !== id),
    })),
}));
