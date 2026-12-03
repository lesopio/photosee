import { create } from "zustand";
import { IndexProgressEvent, LibraryStats, MediaItem, MediaQuery } from "../lib/api";

export type NavSection =
  | "timeline"
  | "favorites"
  | "albums"
  | "folders"
  | "categories"
  | "plugins"
  | "settings";

export type ThemeId = "zinc" | "emerald" | "rose" | "dark-zinc" | "catppuccin";

export interface ThemeMeta {
  id: ThemeId;
  name: string;
  mode: "light" | "dark";
  swatches: [string, string, string]; // [bg, surface, accent]
}

export const THEMES: ThemeMeta[] = [
  { id: "zinc", name: "极简纯白", mode: "light", swatches: ["#ffffff", "#f4f4f5", "#18181b"] },
  { id: "emerald", name: "翡翠清雾", mode: "light", swatches: ["#ffffff", "#f1f5f3", "#059669"] },
  { id: "rose", name: "绯红极简", mode: "light", swatches: ["#ffffff", "#f8f2f4", "#e11d48"] },
  { id: "dark-zinc", name: "深空纯黑", mode: "dark", swatches: ["#09090b", "#18181b", "#fafafa"] },
  { id: "catppuccin", name: "Catppuccin", mode: "dark", swatches: ["#1e1e2e", "#313244", "#cba6f7"] },
];

const THEME_STORAGE_KEY = "photosee_theme_v2";

function loadInitialTheme(): ThemeId {
  try {
    const saved = localStorage.getItem(THEME_STORAGE_KEY) as ThemeId | null;
    if (saved && THEMES.some((t) => t.id === saved)) {
      applyThemeToDom(saved);
      return saved;
    }
  } catch {}
  applyThemeToDom("zinc");
  return "zinc";
}

function applyThemeToDom(theme: ThemeId) {
  const meta = THEMES.find((t) => t.id === theme) ?? THEMES[0];
  document.documentElement.setAttribute("data-theme", meta.id);
  document.documentElement.classList.toggle("dark", meta.mode === "dark");
}

export interface ToastItem {
  id: number;
  message: string;
  tone: "info" | "success" | "error";
}

interface AppStore {
  section: NavSection;
  theme: ThemeId;
  tileSize: number;
  query: MediaQuery;
  activeTitle: string;
  stats: LibraryStats | null;
  libraryVersion: number;
  selectedIds: Set<number>;
  lightboxItem: MediaItem | null;
  lightboxIndex: number;
  lightboxTotal: number;
  editingItem: MediaItem | null;
  deleteTargetIds: number[] | null;
  addToAlbumIds: number[] | null;
  indexingProgress: IndexProgressEvent | null;
  indexingPaused: boolean;
  toasts: ToastItem[];

  setSection: (section: NavSection, title?: string, queryPatch?: Partial<MediaQuery>) => void;
  setTheme: (theme: ThemeId) => void;
  cycleTheme: () => void;
  setTileSize: (size: number) => void;
  setQuery: (patch: Partial<MediaQuery>) => void;
  setStats: (stats: LibraryStats) => void;
  bumpLibraryVersion: () => void;
  toggleSelect: (id: number) => void;
  clearSelection: () => void;
  addToSelection: (ids: number[]) => void;
  openLightbox: (item: MediaItem, index: number, total: number) => void;
  closeLightbox: () => void;
  openEditor: (item: MediaItem) => void;
  closeEditor: () => void;
  openDeleteModal: (ids: number[]) => void;
  closeDeleteModal: () => void;
  openAddToAlbumModal: (ids: number[]) => void;
  closeAddToAlbumModal: () => void;
  setIndexingProgress: (ev: IndexProgressEvent | null) => void;
  setIndexingPaused: (paused: boolean) => void;
  pushToast: (message: string, tone?: "info" | "success" | "error") => void;
  dismissToast: (id: number) => void;
}

let toastSeq = 1;

export const useAppStore = create<AppStore>((set, get) => ({
  section: "timeline",
  theme: loadInitialTheme(),
  tileSize: 176,
  query: { mediaType: "all", sortBy: "time", sortAsc: false },
  activeTitle: "时间轴",
  stats: null,
  libraryVersion: 1,
  selectedIds: new Set(),
  lightboxItem: null,
  lightboxIndex: -1,
  lightboxTotal: 0,
  editingItem: null,
  deleteTargetIds: null,
  addToAlbumIds: null,
  indexingProgress: null,
  indexingPaused: false,
  toasts: [],

  setSection: (section, title, queryPatch) =>
    set((state) => {
      const baseQuery: MediaQuery = {
        mediaType: "all",
        sortBy: state.query.sortBy ?? "time",
        sortAsc: state.query.sortAsc,
        search: "",
      };
      if (section === "favorites") {
        baseQuery.favoritesOnly = true;
      }
      const nextQuery = { ...baseQuery, ...queryPatch };
      const defaultTitles: Record<NavSection, string> = {
        timeline: "时间轴",
        favorites: "我的收藏",
        albums: "相册",
        folders: "文件夹",
        categories: "智能分类",
        plugins: "插件市场",
        settings: "设置",
      };
      return {
        section,
        activeTitle: title ?? defaultTitles[section],
        query: nextQuery,
        selectedIds: new Set(),
      };
    }),

  setTheme: (theme) => {
    applyThemeToDom(theme);
    try {
      localStorage.setItem(THEME_STORAGE_KEY, theme);
    } catch {}
    set({ theme });
  },

  cycleTheme: () => {
    const cur = get().theme;
    const idx = THEMES.findIndex((t) => t.id === cur);
    const next = THEMES[(idx + 1) % THEMES.length].id;
    get().setTheme(next);
  },

  setTileSize: (tileSize) => set({ tileSize }),

  setQuery: (patch) =>
    set((state) => ({
      query: { ...state.query, ...patch },
      selectedIds: new Set(),
    })),

  setStats: (stats) => set({ stats }),

  bumpLibraryVersion: () => set((s) => ({ libraryVersion: s.libraryVersion + 1 })),

  toggleSelect: (id) =>
    set((state) => {
      const next = new Set(state.selectedIds);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return { selectedIds: next };
    }),

  clearSelection: () => set({ selectedIds: new Set() }),

  addToSelection: (ids) =>
    set((state) => {
      const next = new Set(state.selectedIds);
      for (const id of ids) next.add(id);
      return { selectedIds: next };
    }),

  openLightbox: (item, index, total) =>
    set({ lightboxItem: item, lightboxIndex: index, lightboxTotal: total }),

  closeLightbox: () => set({ lightboxItem: null, lightboxIndex: -1 }),

  openEditor: (item) => set({ editingItem: item }),
  closeEditor: () => set({ editingItem: null }),

  openDeleteModal: (ids) => set({ deleteTargetIds: ids }),
  closeDeleteModal: () => set({ deleteTargetIds: null }),

  openAddToAlbumModal: (ids) => set({ addToAlbumIds: ids }),
  closeAddToAlbumModal: () => set({ addToAlbumIds: null }),

  setIndexingProgress: (indexingProgress) => set({ indexingProgress }),
  setIndexingPaused: (indexingPaused) => set({ indexingPaused }),

  pushToast: (message, tone = "info") => {
    const id = toastSeq++;
    set((s) => ({ toasts: [...s.toasts, { id, message, tone }] }));
    setTimeout(() => {
      set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) }));
    }, 3200);
  },

  dismissToast: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),
}));
