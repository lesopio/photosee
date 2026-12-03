import React from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  Clock,
  Heart,
  Images,
  FolderOpen,
  Sparkles,
  Puzzle,
  Settings,
  FolderPlus,
  Pause,
  Play,
} from "lucide-react";
import { BrandLogo } from "./BrandLogo";
import { NavSection, useAppStore } from "../stores/appStore";
import { api } from "../lib/api";

export const Sidebar: React.FC = () => {
  const {
    section,
    setSection,
    stats,
    indexingProgress,
    indexingPaused,
    setIndexingPaused,
    pushToast,
    bumpLibraryVersion,
  } = useAppStore();

  const navItems: {
    id: NavSection;
    label: string;
    icon: React.ReactNode;
    badge?: number;
  }[] = [
    {
      id: "timeline",
      label: "时间轴",
      icon: <Clock className="w-4 h-4" />,
      badge: stats?.totalItems,
    },
    {
      id: "favorites",
      label: "收藏",
      icon: <Heart className="w-4 h-4" />,
      badge: stats?.favoriteCount,
    },
    {
      id: "albums",
      label: "相册",
      icon: <Images className="w-4 h-4" />,
      badge: stats?.albumCount,
    },
    {
      id: "folders",
      label: "文件夹",
      icon: <FolderOpen className="w-4 h-4" />,
      badge: stats?.folderCount,
    },
    {
      id: "categories",
      label: "智能分类",
      icon: <Sparkles className="w-4 h-4" />,
    },
    {
      id: "plugins",
      label: "插件市场",
      icon: <Puzzle className="w-4 h-4" />,
    },
    {
      id: "settings",
      label: "设置",
      icon: <Settings className="w-4 h-4" />,
    },
  ];

  const handleImportFolder = async () => {
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: "选择要导入的照片/视频文件夹",
      });
      if (typeof selected === "string" && selected) {
        const folder = await api.importFolder(selected);
        pushToast(`已添加「${folder.name}」，正在极速建立索引…`, "success");
        bumpLibraryVersion();
      }
    } catch (e) {
      pushToast(`导入失败：${String(e)}`, "error");
    }
  };

  const togglePause = async () => {
    const next = !indexingPaused;
    await api.setIndexingPaused(next);
    setIndexingPaused(next);
    pushToast(next ? "后台索引已暂停" : "后台索引已恢复", "info");
  };

  const isWorking =
    indexingProgress &&
    indexingProgress.phase !== "idle" &&
    (indexingProgress.phase === "scanning" ||
      indexingProgress.thumbsDone < indexingProgress.thumbsTotal);

  return (
    <aside className="w-60 shrink-0 h-full bg-surface-1/95 border-r border-border-subtle flex flex-col justify-between px-3.5 py-4 relative">
      <div className="space-y-5">
        {/* Brand header */}
        <div className="flex items-center gap-3 px-2 pt-0.5">
          <BrandLogo size={34} />
          <div className="min-w-0">
            <div className="text-[15px] font-semibold tracking-tight text-ink-primary leading-tight">
              PhotoSee
            </div>
            <div className="text-[10px] text-ink-muted tracking-wider uppercase mt-0.5">
              Offline Gallery
            </div>
          </div>
        </div>

        {/* Quick import button */}
        <button
          onClick={handleImportFolder}
          className="w-full flex items-center justify-center gap-2 py-2.5 px-3 rounded-xl bg-accent hover:bg-accent-hover active:scale-[0.99] text-accent-fg text-[13px] font-medium transition-all cursor-pointer shadow-sm"
        >
          <FolderPlus className="w-4 h-4" />
          <span>导入文件夹</span>
        </button>

        {/* Navigation */}
        <nav className="space-y-0.5">
          {navItems.map((item) => {
            const active = section === item.id;
            return (
              <button
                key={item.id}
                onClick={() => setSection(item.id)}
                className={`w-full flex items-center justify-between px-3 py-2 rounded-lg text-[13px] transition-colors cursor-pointer ${
                  active
                    ? "bg-surface-2 text-ink-primary font-medium"
                    : "text-ink-secondary hover:bg-surface-2/60 hover:text-ink-primary"
                }`}
              >
                <span className="flex items-center gap-2.5">
                  <span className={active ? "text-ink-primary" : "text-ink-muted"}>{item.icon}</span>
                  <span>{item.label}</span>
                </span>
                {typeof item.badge === "number" && item.badge > 0 && (
                  <span className="text-[11px] tabular-nums text-ink-muted">
                    {item.badge >= 10000
                      ? `${(item.badge / 10000).toFixed(1)}w`
                      : item.badge.toLocaleString()}
                  </span>
                )}
              </button>
            );
          })}
        </nav>
      </div>

      {/* Bottom indexing & refined library summary card */}
      <div className="space-y-2.5 pt-3 border-t border-border-subtle">
        {isWorking && (
          <div className="p-3 rounded-xl bg-surface-2/90 border border-accent/25 space-y-1.5">
            <div className="flex items-center justify-between text-[11px]">
              <span className="text-ink-primary font-medium flex items-center gap-1.5">
                <span className="w-1.5 h-1.5 rounded-full bg-accent animate-pulse" />
                {indexingProgress.phase === "scanning" ? "正在流式编目…" : "正在生成缩略图…"}
              </span>
              <button
                onClick={togglePause}
                className="p-1 rounded-md hover:bg-surface-3 text-ink-secondary cursor-pointer"
                title={indexingPaused ? "继续索引" : "暂停索引"}
              >
                {indexingPaused ? <Play className="w-3 h-3" /> : <Pause className="w-3 h-3" />}
              </button>
            </div>
            <div className="text-[11px] text-ink-muted tabular-nums">
              {indexingProgress.phase === "scanning"
                ? `已扫 ${indexingProgress.scanned.toLocaleString()} · 新增 ${indexingProgress.inserted.toLocaleString()}`
                : `${indexingProgress.thumbsDone} / ${indexingProgress.thumbsTotal}`}
            </div>
          </div>
        )}

        {stats && (
          <div className="p-3 rounded-xl bg-surface-2/60 border border-border-subtle space-y-2">
            <div className="flex items-center justify-between text-[11px]">
              <span className="text-ink-secondary font-medium">本地图库</span>
              <span className="text-[10px] px-1.5 py-0.5 rounded-md bg-emerald-500/12 text-emerald-400 font-medium">
                纯离线
              </span>
            </div>
            <div className="grid grid-cols-3 gap-1.5 text-[10px] tabular-nums">
              <div className="px-2 py-1.5 rounded-lg bg-surface-1/80 border border-border-subtle">
                <div className="text-ink-muted">照片</div>
                <div className="text-ink-primary font-semibold mt-0.5">
                  {stats.imageCount.toLocaleString()}
                </div>
              </div>
              <div className="px-2 py-1.5 rounded-lg bg-surface-1/80 border border-border-subtle">
                <div className="text-warm">RAW</div>
                <div className="text-ink-primary font-semibold mt-0.5">
                  {stats.rawCount.toLocaleString()}
                </div>
              </div>
              <div className="px-2 py-1.5 rounded-lg bg-surface-1/80 border border-border-subtle">
                <div className="text-accent">视频</div>
                <div className="text-ink-primary font-semibold mt-0.5">
                  {stats.videoCount.toLocaleString()}
                </div>
              </div>
            </div>
          </div>
        )}
      </div>
    </aside>
  );
};
