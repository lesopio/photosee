import React, { useState } from "react";
import { Trash2, EyeOff, X } from "lucide-react";
import { api } from "../lib/api";
import { useAppStore } from "../stores/appStore";

export const DeleteModal: React.FC = () => {
  const {
    deleteTargetIds,
    closeDeleteModal,
    clearSelection,
    closeLightbox,
    lightboxItem,
    bumpLibraryVersion,
    pushToast,
  } = useAppStore();

  const [busy, setBusy] = useState(false);

  if (!deleteTargetIds || deleteTargetIds.length === 0) return null;

  const execute = async (mode: "recycle" | "library") => {
    setBusy(true);
    try {
      const count = await api.deleteMedia(deleteTargetIds, mode);
      if (lightboxItem && deleteTargetIds.includes(lightboxItem.id)) {
        // Like Google Photos: stay in the viewer and show the next item (or previous if last)
        const st = useAppStore.getState();
        const newTotal = Math.max(0, st.lightboxTotal - deleteTargetIds.length);
        let advanced = false;
        if (deleteTargetIds.length === 1 && newTotal > 0) {
          const idx = Math.min(st.lightboxIndex, newTotal - 1);
          try {
            const slice = await api.getMediaSlice(st.query, idx, 1);
            if (slice[0]) {
              st.openLightbox(slice[0], idx, newTotal);
              advanced = true;
            }
          } catch {}
        }
        if (!advanced) {
          api.vlcStop().catch(() => {});
          closeLightbox();
        }
      }
      clearSelection();
      bumpLibraryVersion();
      closeDeleteModal();
      pushToast(
        mode === "recycle"
          ? `已将 ${count} 项移入系统回收站`
          : `已从软件库移除 ${count} 项（保留磁盘原文件）`,
        "success"
      );
    } catch (e) {
      pushToast(`删除失败：${String(e)}`, "error");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 bg-black/65 backdrop-blur-xs flex items-center justify-center p-4">
      <div className="w-full max-w-md rounded-2xl bg-surface-1 border border-border-subtle shadow-2xl p-5 space-y-4">
        <div className="flex items-center justify-between">
          <h3 className="text-[15px] font-semibold text-ink-primary">
            删除 {deleteTargetIds.length} 项媒体
          </h3>
          <button
            onClick={closeDeleteModal}
            className="p-1 rounded-lg hover:bg-surface-2 text-ink-muted cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <p className="text-[12px] text-ink-secondary leading-relaxed">
          请选择删除方式。移入系统回收站后仍可在 Windows 回收站中恢复原文件；「仅从软件库移除」不会触碰磁盘文件。
        </p>

        <div className="space-y-2 pt-1">
          <button
            disabled={busy}
            onClick={() => execute("recycle")}
            className="w-full flex items-center justify-center gap-2 py-2.5 rounded-xl bg-rose-500 hover:bg-rose-600 text-white text-[13px] font-medium cursor-pointer disabled:opacity-50"
          >
            <Trash2 className="w-4 h-4" />
            <span>移入系统回收站（推荐）</span>
          </button>
          <button
            disabled={busy}
            onClick={() => execute("library")}
            className="w-full flex items-center justify-center gap-2 py-2.5 rounded-xl bg-surface-2 hover:bg-surface-3 text-ink-primary text-[13px] font-medium border border-border-subtle cursor-pointer disabled:opacity-50"
          >
            <EyeOff className="w-4 h-4" />
            <span>仅从软件库移除（保留原文件）</span>
          </button>
        </div>
      </div>
    </div>
  );
};
