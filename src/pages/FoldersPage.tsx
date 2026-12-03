import React, { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { FolderPlus, FolderOpen, RefreshCw, Trash2, ArrowLeft, Radio } from "lucide-react";
import { api, formatDateTime, WatchedFolder } from "../lib/api";
import { useAppStore } from "../stores/appStore";
import { VirtualTimeline } from "../components/VirtualTimeline";

export const FoldersPage: React.FC = () => {
  const { libraryVersion, bumpLibraryVersion, pushToast, setQuery, query } = useAppStore();
  const [folders, setFolders] = useState<WatchedFolder[]>([]);
  const [activeFolder, setActiveFolder] = useState<WatchedFolder | null>(null);

  const load = () => {
    api.listFolders().then(setFolders).catch(() => {});
  };

  useEffect(() => {
    load();
  }, [libraryVersion]);

  const handleAdd = async () => {
    try {
      const selected = await open({ directory: true, multiple: false, title: "选择要导入的文件夹" });
      if (typeof selected === "string" && selected) {
        const f = await api.importFolder(selected);
        pushToast(`已添加「${f.name}」并启动实时监听`, "success");
        load();
        bumpLibraryVersion();
      }
    } catch (e) {
      pushToast(`导入失败：${String(e)}`, "error");
    }
  };

  const handleRescan = async (e: React.MouseEvent, f: WatchedFolder) => {
    e.stopPropagation();
    try {
      await api.rescanFolder(f.id);
      pushToast(`正在重新扫描「${f.name}」…`, "info");
    } catch (err) {
      pushToast(`扫描失败：${String(err)}`, "error");
    }
  };

  const handleRemove = async (e: React.MouseEvent, f: WatchedFolder) => {
    e.stopPropagation();
    if (
      !window.confirm(
        `确定从图库移除「${f.name}」吗？\n\n将清除该目录下 ${f.itemCount.toLocaleString()} 项的索引、标签与相册关联，磁盘上的原文件不会被删除。`
      )
    )
      return;
    try {
      await api.removeFolder(f.id);
      pushToast(`已移除监听目录「${f.name}」（原文件未受影响）`, "info");
      load();
      bumpLibraryVersion();
    } catch (err) {
      pushToast(`移除失败：${String(err)}`, "error");
    }
  };

  if (activeFolder && query.folderId === activeFolder.id) {
    return (
      <VirtualTimeline
        headerSlot={
          <button
            onClick={() => {
              setActiveFolder(null);
              setQuery({ folderId: undefined });
            }}
            className="ml-2 px-2.5 py-1 rounded-lg bg-surface-2 hover:bg-surface-3 text-[11px] text-ink-secondary hover:text-ink-primary flex items-center gap-1 cursor-pointer"
          >
            <ArrowLeft className="w-3.5 h-3.5" />
            <span>返回文件夹</span>
          </button>
        }
      />
    );
  }

  return (
    <div className="flex-1 flex flex-col h-full bg-surface-0 min-w-0">
      <header className="h-14 shrink-0 px-6 border-b border-border-subtle bg-surface-1/75 flex items-center justify-between">
        <div className="flex items-center gap-3">
          <h1 className="text-[15px] font-semibold text-ink-primary">已导入文件夹</h1>
          <span className="text-[12px] text-ink-muted">原地索引 · 实时文件系统监听</span>
        </div>
        <button
          onClick={handleAdd}
          className="px-3.5 py-1.5 rounded-xl bg-accent hover:bg-accent-hover text-accent-fg text-[12px] font-medium flex items-center gap-1.5 cursor-pointer"
        >
          <FolderPlus className="w-4 h-4" />
          <span>添加文件夹</span>
        </button>
      </header>

      <div className="flex-1 overflow-y-auto p-6 space-y-3">
        {folders.length === 0 ? (
          <div className="py-20 text-center space-y-2">
            <div className="w-12 h-12 mx-auto rounded-2xl bg-surface-2 border border-border-subtle flex items-center justify-center text-ink-muted">
              <FolderOpen className="w-6 h-6" />
            </div>
            <div className="text-[14px] font-medium text-ink-primary">尚未导入任何文件夹</div>
            <div className="text-[12px] text-ink-muted">
              导入后自动开启后台增量监听，新增或删除照片将实时同步。
            </div>
          </div>
        ) : (
          folders.map((f) => (
            <div
              key={f.id}
              onClick={() => {
                setActiveFolder(f);
                setQuery({ folderId: f.id, albumId: undefined, tagId: undefined, favoritesOnly: false });
              }}
              className="p-4 rounded-2xl bg-surface-1 border border-border-subtle hover:border-accent/50 flex items-center justify-between gap-4 cursor-pointer transition-colors"
            >
              <div className="flex items-center gap-3.5 min-w-0">
                <div className="w-10 h-10 rounded-xl bg-accent/15 text-accent flex items-center justify-center shrink-0">
                  <FolderOpen className="w-5 h-5" />
                </div>
                <div className="min-w-0">
                  <div className="flex items-center gap-2">
                    <span className="text-[14px] font-semibold text-ink-primary truncate">
                      {f.name}
                    </span>
                    <span className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded bg-emerald-500/10 text-emerald-400 text-[10px]">
                      <Radio className="w-2.5 h-2.5" />
                      实时监听中
                    </span>
                  </div>
                  <div className="text-[11px] text-ink-muted truncate mt-0.5">{f.path}</div>
                </div>
              </div>

              <div className="flex items-center gap-4 shrink-0">
                <div className="text-right">
                  <div className="text-[13px] font-semibold text-ink-primary tabular-nums">
                    {f.itemCount.toLocaleString()} 项
                  </div>
                  <div className="text-[10px] text-ink-muted">
                    上次扫描：{f.lastScannedAt ? formatDateTime(f.lastScannedAt) : "扫描中…"}
                  </div>
                </div>
                <div className="flex items-center gap-1">
                  <button
                    onClick={(e) => handleRescan(e, f)}
                    className="p-2 rounded-lg hover:bg-surface-2 text-ink-secondary hover:text-ink-primary cursor-pointer"
                    title="重新扫描"
                  >
                    <RefreshCw className="w-4 h-4" />
                  </button>
                  <button
                    onClick={(e) => handleRemove(e, f)}
                    className="p-2 rounded-lg hover:bg-rose-500/15 text-ink-secondary hover:text-rose-400 cursor-pointer"
                    title="从库移除（不删磁盘文件）"
                  >
                    <Trash2 className="w-4 h-4" />
                  </button>
                </div>
              </div>
            </div>
          ))
        )}
      </div>
    </div>
  );
};
