import React, { useEffect, useState } from "react";
import { ShieldCheck, Tv, Palette, MonitorDown, Keyboard, Check } from "lucide-react";
import { api, VlcStatusInfo } from "../lib/api";
import { THEMES, useAppStore } from "../stores/appStore";

export const SettingsPage: React.FC = () => {
  const { theme, setTheme, pushToast } = useAppStore();
  const [minToTray, setMinToTray] = useState(true);
  const [vlcInfo, setVlcInfo] = useState<VlcStatusInfo | null>(null);

  useEffect(() => {
    api.getMinimizeToTray().then(setMinToTray).catch(() => {});
    api.vlcStatus().then(setVlcInfo).catch(() => {});
  }, []);

  const toggleTray = async () => {
    const next = !minToTray;
    await api.setMinimizeToTray(next);
    setMinToTray(next);
    pushToast(next ? "关闭窗口时将隐藏到系统托盘" : "关闭窗口时将直接退出软件", "info");
  };

  return (
    <div className="flex-1 flex flex-col h-full bg-surface-0 gallery-ambient min-w-0">
      <header className="h-15 shrink-0 px-6 border-b border-border-subtle bg-surface-1/75 backdrop-blur-xl flex items-center">
        <h1 className="text-[16px] font-semibold tracking-tight text-ink-primary">设置</h1>
      </header>

      <div className="flex-1 overflow-y-auto p-6 max-w-3xl space-y-5">
        {/* Curated Multi-Theme Selector */}
        <section className="p-5 rounded-2xl bg-surface-1 border border-border-subtle space-y-4">
          <div className="flex items-center gap-3">
            <Palette className="w-5 h-5 text-accent" />
            <div>
              <div className="text-[14px] font-semibold text-ink-primary">主题配色</div>
              <div className="text-[12px] text-ink-muted">
                参考 GitHub 高 Star 极简设计规范（shadcn/ui Zinc、Ente、Immich、Catppuccin），共 5 套主题
              </div>
            </div>
          </div>

          <div className="grid grid-cols-2 sm:grid-cols-5 gap-3">
            {THEMES.map((t) => {
              const active = theme === t.id;
              return (
                <button
                  key={t.id}
                  onClick={() => setTheme(t.id)}
                  className={`p-3 rounded-xl border text-left transition-all cursor-pointer ${
                    active
                      ? "border-accent ring-2 ring-accent/25 bg-surface-2/80"
                      : "border-border-subtle hover:border-border-strong bg-surface-2/40"
                  }`}
                >
                  <div
                    className="h-12 rounded-lg border border-black/10 p-1.5 flex items-end justify-between mb-2.5"
                    style={{ backgroundColor: t.swatches[0] }}
                  >
                    <span
                      className="w-5 h-5 rounded-md border border-black/10"
                      style={{ backgroundColor: t.swatches[1] }}
                    />
                    <span
                      className="w-4 h-4 rounded-full shadow-xs flex items-center justify-center"
                      style={{ backgroundColor: t.swatches[2] }}
                    >
                      {active && <Check className="w-2.5 h-2.5 text-white" />}
                    </span>
                  </div>
                  <div className="text-[12px] font-semibold text-ink-primary">{t.name}</div>
                  <div className="text-[10px] text-ink-muted mt-0.5">
                    {t.mode === "light" ? "浅色画廊" : "深色暗房"}
                  </div>
                </button>
              );
            })}
          </div>
        </section>

        {/* System Tray */}
        <section className="p-5 rounded-2xl bg-surface-1 border border-border-subtle flex items-center justify-between">
          <div className="flex items-center gap-3">
            <MonitorDown className="w-5 h-5 text-accent" />
            <div>
              <div className="text-[14px] font-semibold text-ink-primary">关闭时隐藏到系统托盘</div>
              <div className="text-[12px] text-ink-muted">
                保持后台实时目录监听与极速唤醒，右键托盘图标可随时退出
              </div>
            </div>
          </div>
          <button
            onClick={toggleTray}
            className={`w-11 h-6 rounded-full transition-colors p-0.5 cursor-pointer ${
              minToTray ? "bg-accent" : "bg-surface-3"
            }`}
          >
            <span
              className={`block w-5 h-5 rounded-full bg-white transition-transform ${
                minToTray ? "translate-x-5" : "translate-x-0"
              }`}
            />
          </button>
        </section>

        {/* libVLC Runtime Status */}
        <section className="p-5 rounded-2xl bg-surface-1 border border-border-subtle space-y-2">
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-3">
              <Tv className="w-5 h-5 text-accent" />
              <div>
                <div className="text-[14px] font-semibold text-ink-primary">
                  内置 libVLC 视频解码引擎
                </div>
                <div className="text-[12px] text-ink-muted">
                  原生硬件加速视频预览与无头封面抽帧
                </div>
              </div>
            </div>
            <span
              className={`text-[11px] px-2.5 py-1 rounded-lg font-medium ${
                vlcInfo?.available
                  ? "bg-emerald-500/15 text-emerald-600 dark:text-emerald-400"
                  : "bg-amber-500/15 text-amber-600 dark:text-amber-400"
              }`}
            >
              {vlcInfo?.available ? "运行库已加载" : "未检测到 libVLC"}
            </span>
          </div>
          {vlcInfo?.path && (
            <div className="text-[11px] text-ink-muted pl-8 break-all">
              路径：{vlcInfo.path}
            </div>
          )}
        </section>

        {/* Offline Privacy */}
        <section className="p-5 rounded-2xl bg-surface-1 border border-border-subtle flex items-center gap-3">
          <ShieldCheck className="w-5 h-5 text-emerald-600 dark:text-emerald-400 shrink-0" />
          <div>
            <div className="text-[14px] font-semibold text-ink-primary">100% 纯离线运行</div>
            <div className="text-[12px] text-ink-muted">
              CSP 网络隔离已锁定，所有索引数据库（SQLite WAL）、缩略图缓存与插件推理均完全运行于本机，不发起任何联网请求。
            </div>
          </div>
        </section>

        {/* Keyboard Shortcuts */}
        <section className="p-5 rounded-2xl bg-surface-1 border border-border-subtle space-y-3">
          <div className="flex items-center gap-2 text-[14px] font-semibold text-ink-primary">
            <Keyboard className="w-4 h-4 text-accent" />
            <span>常用快捷键（预览视图）</span>
          </div>
          <div className="grid grid-cols-2 gap-2 text-[12px]">
            {[
              ["← / →", "切换上一张 / 下一张"],
              ["Space", "播放 / 暂停视频"],
              ["F", "收藏 / 取消收藏"],
              ["Ctrl + C", "复制到系统剪贴板"],
              ["E", "打开暗房编辑器"],
              ["I", "展开 / 收起元数据面板"],
              ["Delete", "移入回收站 / 删除"],
              ["Esc", "关闭预览"],
            ].map(([k, desc]) => (
              <div
                key={k}
                className="flex items-center justify-between px-3 py-2 rounded-xl bg-surface-2/60"
              >
                <span className="text-ink-secondary">{desc}</span>
                <kbd className="px-2 py-0.5 rounded bg-surface-3 text-ink-primary text-[11px] font-mono">
                  {k}
                </kbd>
              </div>
            ))}
          </div>
        </section>
      </div>
    </div>
  );
};
