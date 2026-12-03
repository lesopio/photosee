import React, { useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
import { useShallow } from "zustand/react/shallow";
import { Sidebar } from "./components/Sidebar";
import { VirtualTimeline } from "./components/VirtualTimeline";
import { Lightbox } from "./components/Lightbox";
import { ImageEditorModal } from "./components/ImageEditorModal";
import { DeleteModal } from "./components/DeleteModal";
import { AddToAlbumModal } from "./components/AddToAlbumModal";
import { AlbumsPage } from "./pages/AlbumsPage";
import { FoldersPage } from "./pages/FoldersPage";
import { CategoriesPage } from "./pages/CategoriesPage";
import { PluginsPage } from "./pages/PluginsPage";
import { SettingsPage } from "./pages/SettingsPage";
import { api, IndexProgressEvent } from "./lib/api";
import { useAppStore } from "./stores/appStore";

export const App: React.FC = () => {
  const {
    section,
    libraryVersion,
    setStats,
    bumpLibraryVersion,
    setIndexingProgress,
    toasts,
    dismissToast,
  } = useAppStore(
    useShallow((s) => ({
      section: s.section,
      libraryVersion: s.libraryVersion,
      setStats: s.setStats,
      bumpLibraryVersion: s.bumpLibraryVersion,
      setIndexingProgress: s.setIndexingProgress,
      toasts: s.toasts,
      dismissToast: s.dismissToast,
    }))
  );

  // Refresh library stats whenever libraryVersion changes
  useEffect(() => {
    api.getLibraryStats().then(setStats).catch(() => {});
  }, [libraryVersion, setStats]);

  // Listen to backend indexing progress & FS watcher events (throttled to keep UI 60fps during 200k scans)
  useEffect(() => {
    let lastBump = 0;
    const unlistenProgress = listen<IndexProgressEvent>("indexing-progress", (ev) => {
      setIndexingProgress(ev.payload);
      if (ev.payload.phase === "scanning" && ev.payload.inserted > 0) {
        const now = Date.now();
        if (now - lastBump > 2500) {
          lastBump = now;
          bumpLibraryVersion();
        }
      }
    });
    const unlistenLib = listen("library-updated", () => {
      lastBump = Date.now();
      bumpLibraryVersion();
    });

    return () => {
      unlistenProgress.then((u) => u()).catch(() => {});
      unlistenLib.then((u) => u()).catch(() => {});
    };
  }, [bumpLibraryVersion, setIndexingProgress]);

  const renderMain = () => {
    switch (section) {
      case "timeline":
      case "favorites":
        return <VirtualTimeline />;
      case "albums":
        return <AlbumsPage />;
      case "folders":
        return <FoldersPage />;
      case "categories":
        return <CategoriesPage />;
      case "plugins":
        return <PluginsPage />;
      case "settings":
        return <SettingsPage />;
      default:
        return <VirtualTimeline />;
    }
  };

  return (
    <div className="h-screen w-screen flex overflow-hidden bg-surface-0 text-ink-primary">
      <Sidebar />
      <main className="flex-1 flex min-w-0 h-full relative">{renderMain()}</main>

      {/* Overlays & Modals */}
      <Lightbox />
      <ImageEditorModal />
      <DeleteModal />
      <AddToAlbumModal />

      {/* Toast Notifications */}
      <div className="fixed bottom-5 right-5 z-50 flex flex-col gap-2 pointer-events-none">
        {toasts.map((t) => (
          <div
            key={t.id}
            onClick={() => dismissToast(t.id)}
            className={`pointer-events-auto px-4 py-2.5 rounded-xl text-[12px] font-medium shadow-xl border backdrop-blur-md cursor-pointer ${
              t.tone === "error"
                ? "bg-rose-500/90 text-white border-rose-400/40"
                : t.tone === "success"
                ? "bg-surface-2/95 text-ink-primary border-emerald-500/40"
                : "bg-surface-2/95 text-ink-primary border-border-subtle"
            }`}
          >
            {t.message}
          </div>
        ))}
      </div>
    </div>
  );
};

export default App;
