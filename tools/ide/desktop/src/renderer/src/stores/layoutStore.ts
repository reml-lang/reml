import { create } from "zustand";
import { persist } from "zustand/middleware";
import { migrateLegacyPersistKeys } from "./persistMigration";

type LayoutState = {
  explorerSize: number;
  rightSize: number;
  bottomSize: number;
  leftSidebarOpen: boolean;
  rightSidebarOpen: boolean;
  setExplorerSize: (size: number) => void;
  setRightSize: (size: number) => void;
  setBottomSize: (size: number) => void;
  setLeftSidebarOpen: (open: boolean) => void;
  setRightSidebarOpen: (open: boolean) => void;
  resetLayout: () => void;
};

const DEFAULT_EXPLORER_SIZE = 18;
const DEFAULT_RIGHT_SIZE = 22;
const DEFAULT_BOTTOM_SIZE = 28;
const SIZE_EPSILON = 0.01;

migrateLegacyPersistKeys();

export const useLayoutStore = create<LayoutState>()(
  persist(
    (set) => ({
      explorerSize: DEFAULT_EXPLORER_SIZE,
      rightSize: DEFAULT_RIGHT_SIZE,
      bottomSize: DEFAULT_BOTTOM_SIZE,
      leftSidebarOpen: true,
      rightSidebarOpen: true,
      setExplorerSize: (size) =>
        set((state) => {
          const explorerSize = normalizeSize(size, 12, 32);
          return sameSize(state.explorerSize, explorerSize) ? state : { explorerSize };
        }),
      setRightSize: (size) =>
        set((state) => {
          const rightSize = normalizeSize(size, 16, 32);
          return sameSize(state.rightSize, rightSize) ? state : { rightSize };
        }),
      setBottomSize: (size) =>
        set((state) => {
          const bottomSize = normalizeSize(size, 16, 55);
          return sameSize(state.bottomSize, bottomSize) ? state : { bottomSize };
        }),
      setLeftSidebarOpen: (leftSidebarOpen) =>
        set((state) =>
          state.leftSidebarOpen === leftSidebarOpen ? state : { leftSidebarOpen },
        ),
      setRightSidebarOpen: (rightSidebarOpen) =>
        set((state) =>
          state.rightSidebarOpen === rightSidebarOpen ? state : { rightSidebarOpen },
        ),
      resetLayout: () =>
        set({
          explorerSize: DEFAULT_EXPLORER_SIZE,
          rightSize: DEFAULT_RIGHT_SIZE,
          bottomSize: DEFAULT_BOTTOM_SIZE,
          leftSidebarOpen: true,
          rightSidebarOpen: true,
        }),
    }),
    {
      name: "reml-ide-layout",
    },
  ),
);

function normalizeSize(value: number, min: number, max: number) {
  const clamped = Math.min(max, Math.max(min, value));
  return Math.round(clamped * 100) / 100;
}

function sameSize(left: number, right: number) {
  return Math.abs(left - right) < SIZE_EPSILON;
}
