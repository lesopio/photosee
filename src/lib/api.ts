import { invoke } from "@tauri-apps/api/core";

export type MediaType = "image" | "video" | "raw";

export interface MediaTag {
  id: number;
  name: string;
  category: string;
  source: string;
  confidence: number;
}

export interface MediaItem {
  id: number;
  folderId: number;
  path: string;
  filename: string;
  ext: string;
  mediaType: MediaType;
  fileSize: number;
  mtime: number;
  takenAt: number;
  dateBucket: string;
  width: number;
  height: number;
  durationMs: number;
  orientation: number;
  cameraMake?: string | null;
  cameraModel?: string | null;
  iso?: number | null;
  aperture?: string | null;
  shutterSpeed?: string | null;
  focalLength?: string | null;
  rating: number;
  isFavorite: boolean;
  note: string;
  thumbStatus: number;
  thumbHash: string;
  tags: MediaTag[];
}

export interface TimelineBucket {
  date: string;
  yearMonth: string;
  count: number;
  startIndex: number;
}

export interface MediaQuery {
  search?: string;
  mediaType?: string;
  favoritesOnly?: boolean;
  albumId?: number;
  folderId?: number;
  tagId?: number;
  tagName?: string;
  minRating?: number;
  sortBy?: "time" | "size";
  sortAsc?: boolean;
}

export interface WatchedFolder {
  id: number;
  path: string;
  name: string;
  enabled: boolean;
  lastScannedAt?: number | null;
  itemCount: number;
}

export interface Album {
  id: number;
  name: string;
  description: string;
  coverMediaId?: number | null;
  itemCount: number;
  createdAt: number;
  updatedAt: number;
}

export interface CategorySummary {
  tagId: number;
  name: string;
  category: string;
  source: string;
  itemCount: number;
  coverMediaId?: number | null;
}

export interface LibraryStats {
  totalItems: number;
  imageCount: number;
  videoCount: number;
  rawCount: number;
  favoriteCount: number;
  albumCount: number;
  folderCount: number;
  thumbsReady: number;
}

export interface MetadataUpdate {
  rating?: number;
  isFavorite?: boolean;
  note?: string;
  takenAt?: number;
  tags?: string[];
}

export interface ImageEditParams {
  rotateDeg: number;
  flipH: boolean;
  flipV: boolean;
  cropX: number;
  cropY: number;
  cropW: number;
  cropH: number;
  brightness: number;
  contrast: number;
  saturation: number;
  temperature: number;
  overwrite: boolean;
}

export interface IndexProgressEvent {
  phase: string;
  folderPath: string;
  scanned: number;
  inserted: number;
  updated: number;
  skipped: number;
  thumbsDone: number;
  thumbsTotal: number;
}

export interface ConfigField {
  key: string;
  label: string;
  fieldType: string;
  defaultValue: unknown;
  description?: string | null;
}

export interface PluginManifest {
  id: string;
  name: string;
  version: string;
  author: string;
  description: string;
  kind: string;
  runtime: string;
  entry?: string | null;
  capabilities: string[];
  configSchema: ConfigField[];
}

export interface InstalledPluginInfo {
  manifest: PluginManifest;
  enabled: boolean;
  isBuiltin: boolean;
  installDir: string;
  config: Record<string, unknown>;
  installedAt: number;
  lastRunAt?: number | null;
}

export interface MarketplaceCatalogItem {
  id: string;
  name: string;
  version: string;
  author: string;
  description: string;
  kind: string;
  capabilities: string[];
  status: string;
  protocolHint: string;
}

export interface ClassificationRunResult {
  pluginId: string;
  processed: number;
  tagged: number;
  durationMs: number;
}

export interface VlcStatusInfo {
  available: boolean;
  path?: string | null;
}

export interface PlayerBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface VlcPlaybackState {
  available: boolean;
  isPlaying: boolean;
  positionMs: number;
  durationMs: number;
  volume: number;
  muted: boolean;
  rate: number;
  currentPath?: string | null;
  /** 0 Idle, 1 Opening, 2 Buffering, 3 Playing, 4 Paused, 5 Stopped, 6 Ended, 7 Error */
  state: number;
  ended: boolean;
  error: boolean;
}

// Serialize lifecycle-sensitive libVLC calls (play/stop/hide/bounds) so a late `stop`
// from the previous item can never kill playback of the next one.
let vlcChain: Promise<unknown> = Promise.resolve();
function vlcQueued<T>(fn: () => Promise<T>): Promise<T> {
  const run = vlcChain.then(fn, fn);
  vlcChain = run.catch(() => {});
  return run;
}

export function thumbUrl(
  mediaId: number,
  size: "sm" | "md" = "sm",
  cacheKey: string | number = 0
): string {
  return `http://thumb.localhost/${mediaId}?size=${size}&v=${cacheKey}`;
}

export function mediaUrl(mediaId: number, cacheKey: string | number = 0): string {
  return `http://media.localhost/${mediaId}?v=${cacheKey}`;
}

export const api = {
  // Folders & indexing
  listFolders: () => invoke<WatchedFolder[]>("list_folders"),
  importFolder: (path: string) => invoke<WatchedFolder>("import_folder", { path }),
  rescanFolder: (folderId: number) => invoke<void>("rescan_folder", { folderId }),
  removeFolder: (folderId: number) => invoke<void>("remove_folder", { folderId }),
  setIndexingPaused: (paused: boolean) => invoke<void>("set_indexing_paused", { paused }),
  getIndexingPaused: () => invoke<boolean>("get_indexing_paused"),

  // Media & timeline
  getLibraryStats: () => invoke<LibraryStats>("get_library_stats"),
  getTimelineBuckets: (query: MediaQuery) =>
    invoke<TimelineBucket[]>("get_timeline_buckets", { query }),
  getMediaSlice: (query: MediaQuery, offset: number, limit: number) =>
    invoke<MediaItem[]>("get_media_slice", { query, offset, limit }),
  getMediaDetail: (mediaId: number) => invoke<MediaItem | null>("get_media_detail", { mediaId }),
  updateMediaMetadata: (mediaId: number, update: MetadataUpdate) =>
    invoke<MediaItem>("update_media_metadata", { mediaId, update }),
  deleteMedia: (mediaIds: number[], mode: "recycle" | "library") =>
    invoke<number>("delete_media", { mediaIds, mode }),
  copyMediaClipboard: (mediaIds: number[]) =>
    invoke<void>("copy_media_clipboard", { mediaIds }),
  applyImageEdit: (mediaId: number, params: ImageEditParams) =>
    invoke<MediaItem>("apply_image_edit", { mediaId, params }),
  revealInExplorer: (path: string) => invoke<void>("reveal_in_explorer", { path }),

  // Albums
  listAlbums: () => invoke<Album[]>("list_albums"),
  createAlbum: (name: string, description = "") =>
    invoke<Album>("create_album", { name, description }),
  renameAlbum: (albumId: number, name: string, description = "") =>
    invoke<void>("rename_album", { albumId, name, description }),
  deleteAlbum: (albumId: number) => invoke<void>("delete_album", { albumId }),
  addToAlbum: (albumId: number, mediaIds: number[]) =>
    invoke<number>("add_to_album", { albumId, mediaIds }),
  removeFromAlbum: (albumId: number, mediaIds: number[]) =>
    invoke<number>("remove_from_album", { albumId, mediaIds }),
  getMediaAlbums: (mediaId: number) => invoke<number[]>("get_media_albums", { mediaId }),

  // Categories & plugins
  listCategories: () => invoke<CategorySummary[]>("list_categories"),
  listInstalledPlugins: () => invoke<InstalledPluginInfo[]>("list_installed_plugins"),
  listMarketplaceCatalog: () => invoke<MarketplaceCatalogItem[]>("list_marketplace_catalog"),
  installLocalPlugin: (path: string) =>
    invoke<InstalledPluginInfo>("install_local_plugin", { path }),
  setPluginEnabled: (pluginId: string, enabled: boolean) =>
    invoke<void>("set_plugin_enabled", { pluginId, enabled }),
  updatePluginConfig: (pluginId: string, config: Record<string, unknown>) =>
    invoke<void>("update_plugin_config", { pluginId, config }),
  uninstallPlugin: (pluginId: string) => invoke<void>("uninstall_plugin", { pluginId }),
  runClassifierPlugin: (pluginId: string, albumId?: number) =>
    invoke<ClassificationRunResult>("run_classifier_plugin", { pluginId, albumId }),

  // libVLC video
  vlcStatus: () => invoke<VlcStatusInfo>("vlc_status"),
  vlcPlay: (path: string, bounds: PlayerBounds) =>
    vlcQueued(() => invoke<void>("vlc_play", { path, bounds })),
  vlcSetBounds: (bounds: PlayerBounds, visible: boolean) =>
    vlcQueued(() => invoke<void>("vlc_set_bounds", { bounds, visible })),
  vlcHide: () => vlcQueued(() => invoke<void>("vlc_hide")),
  vlcSetPause: (paused: boolean) => invoke<void>("vlc_set_pause", { paused }),
  vlcStop: () => vlcQueued(() => invoke<void>("vlc_stop")),
  vlcSeek: (positionMs: number) => invoke<void>("vlc_seek", { positionMs }),
  vlcSetVolume: (volume: number) => invoke<void>("vlc_set_volume", { volume }),
  vlcSetMuted: (muted: boolean) => invoke<void>("vlc_set_muted", { muted }),
  vlcSetRate: (rate: number) => invoke<void>("vlc_set_rate", { rate }),
  vlcGetState: () => invoke<VlcPlaybackState>("vlc_get_state"),

  // Settings
  getMinimizeToTray: () => invoke<boolean>("get_minimize_to_tray"),
  setMinimizeToTray: (enabled: boolean) => invoke<void>("set_minimize_to_tray", { enabled }),
};

export function formatBytes(bytes: number): string {
  if (bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const i = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
  return `${(bytes / Math.pow(1024, i)).toFixed(i === 0 ? 0 : 1)} ${units[i]}`;
}

export function formatDuration(ms: number): string {
  if (!ms || ms <= 0) return "0:00";
  const totalSec = Math.floor(ms / 1000);
  const h = Math.floor(totalSec / 3600);
  const m = Math.floor((totalSec % 3600) / 60);
  const s = totalSec % 60;
  if (h > 0) {
    return `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  }
  return `${m}:${String(s).padStart(2, "0")}`;
}

export function formatDateHeading(dateStr: string): string {
  const parts = dateStr.split("-");
  if (parts.length !== 3) return dateStr;
  return `${parts[0]}年${Number(parts[1])}月${Number(parts[2])}日`;
}

export function formatDateTime(ts: number): string {
  if (!ts) return "-";
  const d = new Date(ts * 1000);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}
