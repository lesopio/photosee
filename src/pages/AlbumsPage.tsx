import React, { useEffect, useState } from "react";
import { Plus, Images, Trash2, ArrowLeft } from "lucide-react";
import { Album, api, thumbUrl } from "../lib/api";
import { useAppStore } from "../stores/appStore";
import { VirtualTimeline } from "../components/VirtualTimeline";

export const AlbumsPage: React.FC = () => {
  const { libraryVersion, bumpLibraryVersion, pushToast, setQuery, query } = useAppStore();
  const [albums, setAlbums] = useState<Album[]>([]);
  const [activeAlbum, setActiveAlbum] = useState<Album | null>(null);
  const [creating, setCreating] = useState(false);
  const [newName, setNewName] = useState("");
  const [newDesc, setNewDesc] = useState("");

  const load = () => {
    api.listAlbums().then(setAlbums).catch(() => {});
  };

  useEffect(() => {
    load();
  }, [libraryVersion]);

  const handleCreate = async () => {
    const clean = newName.trim();
    if (!clean) return;
    try {
      await api.createAlbum(clean, newDesc.trim());
      setNewName("");
      setNewDesc("");
      setCreating(false);
      bumpLibraryVersion();
      load();
      pushToast(`已创建相册「${clean}」`, "success");
    } catch (e) {
      pushToast(`创建失败：${String(e)}`, "error");
    }
  };

  const handleDelete = async (e: React.MouseEvent, album: Album) => {
    e.stopPropagation();
    if (!window.confirm(`确定删除相册「${album.name}」吗？相册内的照片不会被删除。`)) return;
    try {
      await api.deleteAlbum(album.id);
      bumpLibraryVersion();
      load();
      pushToast(`已删除相册「${album.name}」`, "info");
    } catch (err) {
      pushToast(`删除失败：${String(err)}`, "error");
    }
  };

  const openAlbum = (album: Album) => {
    setActiveAlbum(album);
    setQuery({ albumId: album.id, folderId: undefined, tagId: undefined, favoritesOnly: false });
  };

  const closeAlbum = () => {
    setActiveAlbum(null);
    setQuery({ albumId: undefined });
  };

  if (activeAlbum && query.albumId === activeAlbum.id) {
    return (
      <VirtualTimeline
        headerSlot={
          <button
            onClick={closeAlbum}
            className="ml-2 px-2.5 py-1 rounded-lg bg-surface-2 hover:bg-surface-3 text-[11px] text-ink-secondary hover:text-ink-primary flex items-center gap-1 cursor-pointer"
          >
            <ArrowLeft className="w-3.5 h-3.5" />
            <span>返回相册列表</span>
          </button>
        }
      />
    );
  }

  return (
    <div className="flex-1 flex flex-col h-full bg-surface-0 min-w-0">
      <header className="h-14 shrink-0 px-6 border-b border-border-subtle bg-surface-1/75 flex items-center justify-between">
        <div className="flex items-center gap-3">
          <h1 className="text-[15px] font-semibold text-ink-primary">相册</h1>
          <span className="text-[12px] text-ink-muted tabular-nums">{albums.length} 个</span>
        </div>
        <button
          onClick={() => setCreating((v) => !v)}
          className="px-3.5 py-1.5 rounded-xl bg-accent hover:bg-accent-hover text-accent-fg text-[12px] font-medium flex items-center gap-1.5 cursor-pointer"
        >
          <Plus className="w-4 h-4" />
          <span>新建相册</span>
        </button>
      </header>

      <div className="flex-1 overflow-y-auto p-6 space-y-6">
        {creating && (
          <div className="max-w-lg p-4 rounded-2xl bg-surface-1 border border-border-subtle space-y-3">
            <input
              type="text"
              value={newName}
              onChange={(e) => setNewName(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && handleCreate()}
              placeholder="输入相册名称，例如：2026 川西自驾"
              className="w-full h-9 px-3 rounded-xl bg-surface-2 border border-border-subtle text-[13px] text-ink-primary focus:outline-none focus:border-accent"
            />
            <input
              type="text"
              value={newDesc}
              onChange={(e) => setNewDesc(e.target.value)}
              placeholder="简短描述（可选）"
              className="w-full h-9 px-3 rounded-xl bg-surface-2 border border-border-subtle text-[12px] text-ink-primary focus:outline-none focus:border-accent"
            />
            <div className="flex justify-end gap-2">
              <button
                onClick={() => setCreating(false)}
                className="px-3 py-1.5 rounded-lg text-[12px] text-ink-secondary hover:bg-surface-2 cursor-pointer"
              >
                取消
              </button>
              <button
                onClick={handleCreate}
                className="px-4 py-1.5 rounded-lg bg-accent hover:bg-accent-hover text-accent-fg text-[12px] font-medium cursor-pointer"
              >
                创建
              </button>
            </div>
          </div>
        )}

        {albums.length === 0 ? (
          <div className="py-20 text-center space-y-2">
            <div className="w-12 h-12 mx-auto rounded-2xl bg-surface-2 border border-border-subtle flex items-center justify-center text-ink-muted">
              <Images className="w-6 h-6" />
            </div>
            <div className="text-[14px] font-medium text-ink-primary">还没有自定义相册</div>
            <div className="text-[12px] text-ink-muted">
              创建相册后，可在时间轴中多选照片一键归档，不产生任何文件副本。
            </div>
          </div>
        ) : (
          <div className="grid grid-cols-2 md:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5 gap-5">
            {albums.map((a) => (
              <div
                key={a.id}
                onClick={() => openAlbum(a)}
                className="group rounded-2xl overflow-hidden bg-surface-1 border border-border-subtle hover:border-accent/50 transition-all cursor-pointer"
              >
                <div className="aspect-[4/3] bg-surface-2 relative overflow-hidden">
                  {a.coverMediaId ? (
                    <img
                      src={thumbUrl(a.coverMediaId, "sm", libraryVersion)}
                      alt={a.name}
                      className="w-full h-full object-cover group-hover:scale-105 transition-transform duration-300"
                    />
                  ) : (
                    <div className="w-full h-full flex items-center justify-center text-ink-muted">
                      <Images className="w-8 h-8 opacity-40" />
                    </div>
                  )}
                  <button
                    onClick={(e) => handleDelete(e, a)}
                    className="absolute top-2 right-2 p-1.5 rounded-lg bg-black/55 text-white/80 hover:text-rose-400 opacity-0 group-hover:opacity-100 transition-opacity cursor-pointer"
                    title="删除相册（不删除照片）"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </button>
                </div>
                <div className="p-3">
                  <div className="text-[13px] font-semibold text-ink-primary truncate">{a.name}</div>
                  <div className="text-[11px] text-ink-muted tabular-nums mt-0.5">
                    {a.itemCount.toLocaleString()} 项
                  </div>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
};
