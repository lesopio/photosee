import React, { useEffect, useState } from "react";
import { Sparkles, Play, ArrowLeft, Tag } from "lucide-react";
import { api, CategorySummary, thumbUrl } from "../lib/api";
import { useAppStore } from "../stores/appStore";
import { VirtualTimeline } from "../components/VirtualTimeline";

export const CategoriesPage: React.FC = () => {
  const { libraryVersion, bumpLibraryVersion, pushToast, setQuery, query } = useAppStore();
  const [categories, setCategories] = useState<CategorySummary[]>([]);
  const [activeCat, setActiveCat] = useState<CategorySummary | null>(null);
  const [running, setRunning] = useState(false);

  const load = () => {
    api.listCategories().then(setCategories).catch(() => {});
  };

  useEffect(() => {
    load();
  }, [libraryVersion]);

  const handleRunBuiltin = async () => {
    setRunning(true);
    try {
      const res = await api.runClassifierPlugin("builtin.smart-meta-classifier");
      pushToast(
        `分类完成：处理 ${res.processed} 项，打标 ${res.tagged} 项 (${res.durationMs}ms)`,
        "success"
      );
      bumpLibraryVersion();
      load();
    } catch (e) {
      pushToast(`分类失败：${String(e)}`, "error");
    } finally {
      setRunning(false);
    }
  };

  if (activeCat && query.tagId === activeCat.tagId) {
    return (
      <VirtualTimeline
        headerSlot={
          <button
            onClick={() => {
              setActiveCat(null);
              setQuery({ tagId: undefined });
            }}
            className="ml-2 px-2.5 py-1 rounded-lg bg-surface-2 hover:bg-surface-3 text-[11px] text-ink-secondary hover:text-ink-primary flex items-center gap-1 cursor-pointer"
          >
            <ArrowLeft className="w-3.5 h-3.5" />
            <span>返回智能分类</span>
          </button>
        }
      />
    );
  }

  return (
    <div className="flex-1 flex flex-col h-full bg-surface-0 min-w-0">
      <header className="h-14 shrink-0 px-6 border-b border-border-subtle bg-surface-1/75 flex items-center justify-between">
        <div className="flex items-center gap-3">
          <h1 className="text-[15px] font-semibold text-ink-primary">智能分类与标签</h1>
          <span className="text-[12px] text-ink-muted">由离线插件与本地元数据驱动</span>
        </div>
        <button
          disabled={running}
          onClick={handleRunBuiltin}
          className="px-3.5 py-1.5 rounded-xl bg-accent hover:bg-accent-hover text-accent-fg text-[12px] font-medium flex items-center gap-1.5 cursor-pointer disabled:opacity-50"
        >
          <Play className="w-3.5 h-3.5 fill-current" />
          <span>{running ? "正在运行分类…" : "运行智能分类"}</span>
        </button>
      </header>

      <div className="flex-1 overflow-y-auto p-6">
        {categories.length === 0 ? (
          <div className="py-20 text-center space-y-3">
            <div className="w-12 h-12 mx-auto rounded-2xl bg-surface-2 border border-border-subtle flex items-center justify-center text-accent">
              <Sparkles className="w-6 h-6" />
            </div>
            <div className="text-[14px] font-medium text-ink-primary">暂无分类结果</div>
            <div className="text-[12px] text-ink-muted max-w-md mx-auto">
              点击右上角「运行智能分类」使用内置离线分类器对图库进行自动归类，或前往「插件市场」接入本地 ML 模型插件。
            </div>
          </div>
        ) : (
          <div className="grid grid-cols-2 md:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5 gap-5">
            {categories.map((c) => (
              <div
                key={c.tagId}
                onClick={() => {
                  setActiveCat(c);
                  setQuery({ tagId: c.tagId, albumId: undefined, folderId: undefined, favoritesOnly: false });
                }}
                className="group rounded-2xl overflow-hidden bg-surface-1 border border-border-subtle hover:border-accent/50 transition-all cursor-pointer"
              >
                <div className="aspect-[4/3] bg-surface-2 relative overflow-hidden">
                  {c.coverMediaId ? (
                    <img
                      src={thumbUrl(c.coverMediaId, "sm", libraryVersion)}
                      alt={c.name}
                      className="w-full h-full object-cover group-hover:scale-105 transition-transform duration-300"
                    />
                  ) : (
                    <div className="w-full h-full flex items-center justify-center text-ink-muted">
                      <Tag className="w-7 h-7 opacity-40" />
                    </div>
                  )}
                  <div className="absolute top-2 left-2 px-2 py-0.5 rounded-md bg-black/60 backdrop-blur-xs text-[10px] text-zinc-200">
                    {c.source === "user" ? "手动标签" : "插件分类"}
                  </div>
                </div>
                <div className="p-3 flex items-center justify-between">
                  <div className="text-[13px] font-semibold text-ink-primary truncate">{c.name}</div>
                  <div className="text-[11px] text-ink-muted tabular-nums">{c.itemCount}</div>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
};
