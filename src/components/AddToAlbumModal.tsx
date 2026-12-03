import React, { useEffect, useState } from "react";
import { Plus, X, Images } from "lucide-react";
import { Album, api } from "../lib/api";
import { useAppStore } from "../stores/appStore";

export const AddToAlbumModal: React.FC = () => {
  const { addToAlbumIds, closeAddToAlbumModal, clearSelection, pushToast, bumpLibraryVersion } =
    useAppStore();
  const [albums, setAlbums] = useState<Album[]>([]);
  const [newName, setNewName] = useState("");

  useEffect(() => {
    if (addToAlbumIds) {
      api.listAlbums().then(setAlbums).catch(() => {});
    }
  }, [addToAlbumIds]);

  if (!addToAlbumIds || addToAlbumIds.length === 0) return null;

  const handleAdd = async (album: Album) => {
    try {
      const added = await api.addToAlbum(album.id, addToAlbumIds);
      pushToast(`已将 ${added} 项加入相册「${album.name}」`, "success");
      clearSelection();
      bumpLibraryVersion();
      closeAddToAlbumModal();
    } catch (e) {
      pushToast(`操作失败：${String(e)}`, "error");
    }
  };

  const handleCreateAndAdd = async () => {
    const clean = newName.trim();
    if (!clean) return;
    try {
      const album = await api.createAlbum(clean);
      await handleAdd(album);
      setNewName("");
    } catch (e) {
      pushToast(`创建失败：${String(e)}`, "error");
    }
  };

  return (
    <div className="fixed inset-0 z-50 bg-black/65 backdrop-blur-xs flex items-center justify-center p-4">
      <div className="w-full max-w-md rounded-2xl bg-surface-1 border border-border-subtle shadow-2xl p-5 space-y-4">
        <div className="flex items-center justify-between">
          <h3 className="text-[15px] font-semibold text-ink-primary">
            将 {addToAlbumIds.length} 项添加到相册
          </h3>
          <button
            onClick={closeAddToAlbumModal}
            className="p-1 rounded-lg hover:bg-surface-2 text-ink-muted cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="flex gap-2">
          <input
            type="text"
            value={newName}
            onChange={(e) => setNewName(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && handleCreateAndAdd()}
            placeholder="新建相册名称…"
            className="flex-1 h-9 px-3 rounded-xl bg-surface-2 border border-border-subtle text-[13px] text-ink-primary focus:outline-none focus:border-accent"
          />
          <button
            onClick={handleCreateAndAdd}
            className="px-3.5 h-9 rounded-xl bg-accent hover:bg-accent-hover text-accent-fg text-[12px] font-medium flex items-center gap-1 cursor-pointer"
          >
            <Plus className="w-3.5 h-3.5" />
            <span>新建并加入</span>
          </button>
        </div>

        <div className="max-h-60 overflow-y-auto space-y-1.5">
          {albums.length === 0 ? (
            <div className="text-center py-6 text-[12px] text-ink-muted">暂无已有相册，请在上方新建</div>
          ) : (
            albums.map((a) => (
              <button
                key={a.id}
                onClick={() => handleAdd(a)}
                className="w-full flex items-center justify-between px-3 py-2.5 rounded-xl bg-surface-2/60 hover:bg-surface-2 border border-border-subtle text-left cursor-pointer"
              >
                <span className="flex items-center gap-2.5 text-[13px] text-ink-primary font-medium">
                  <Images className="w-4 h-4 text-accent" />
                  <span>{a.name}</span>
                </span>
                <span className="text-[11px] text-ink-muted tabular-nums">{a.itemCount} 项</span>
              </button>
            ))
          )}
        </div>
      </div>
    </div>
  );
};
