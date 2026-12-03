import React, { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  Puzzle,
  PackagePlus,
  Play,
  Trash2,
  Cpu,
  CheckCircle2,
  SlidersHorizontal,
  FolderArchive,
} from "lucide-react";
import { api, InstalledPluginInfo, MarketplaceCatalogItem } from "../lib/api";
import { useAppStore } from "../stores/appStore";

export const PluginsPage: React.FC = () => {
  const { pushToast, bumpLibraryVersion } = useAppStore();
  const [tab, setTab] = useState<"installed" | "catalog">("installed");
  const [installed, setInstalled] = useState<InstalledPluginInfo[]>([]);
  const [catalog, setCatalog] = useState<MarketplaceCatalogItem[]>([]);
  const [runningId, setRunningId] = useState<string | null>(null);
  const [configPluginId, setConfigPluginId] = useState<string | null>(null);

  const load = () => {
    api.listInstalledPlugins().then(setInstalled).catch(() => {});
    api.listMarketplaceCatalog().then(setCatalog).catch(() => {});
  };

  useEffect(() => {
    load();
  }, []);

  const handleInstallLocal = async (directory: boolean) => {
    try {
      const selected = await open({
        directory,
        multiple: false,
        title: directory ? "选择包含 plugin.json 的插件文件夹" : "选择本地插件包 (.zip)",
        filters: directory ? undefined : [{ name: "PhotoSee Plugin Package", extensions: ["zip"] }],
      });
      if (typeof selected === "string" && selected) {
        const info = await api.installLocalPlugin(selected);
        pushToast(`已安装本地插件「${info.manifest.name}」`, "success");
        load();
      }
    } catch (e) {
      pushToast(`安装失败：${String(e)}`, "error");
    }
  };

  const handleToggle = async (p: InstalledPluginInfo) => {
    await api.setPluginEnabled(p.manifest.id, !p.enabled);
    load();
  };

  const handleRun = async (p: InstalledPluginInfo) => {
    setRunningId(p.manifest.id);
    try {
      const res = await api.runClassifierPlugin(p.manifest.id);
      pushToast(
        `「${p.manifest.name}」运行完成：处理 ${res.processed} 项，归类 ${res.tagged} 项 (${res.durationMs}ms)`,
        "success"
      );
      bumpLibraryVersion();
      load();
    } catch (e) {
      pushToast(`运行失败：${String(e)}`, "error");
    } finally {
      setRunningId(null);
    }
  };

  const handleUpdateField = async (
    p: InstalledPluginInfo,
    key: string,
    value: unknown
  ) => {
    const nextConfig = { ...p.config, [key]: value };
    await api.updatePluginConfig(p.manifest.id, nextConfig);
    load();
  };

  const handleUninstall = async (p: InstalledPluginInfo) => {
    try {
      await api.uninstallPlugin(p.manifest.id);
      pushToast(`已卸载插件「${p.manifest.name}」`, "info");
      load();
    } catch (e) {
      pushToast(String(e), "error");
    }
  };

  return (
    <div className="flex-1 flex flex-col h-full bg-surface-0 min-w-0">
      <header className="h-14 shrink-0 px-6 border-b border-border-subtle bg-surface-1/75 flex items-center justify-between">
        <div className="flex items-center gap-4">
          <h1 className="text-[15px] font-semibold text-ink-primary">离线插件市场与 ML 接口</h1>
          <div className="flex items-center bg-surface-2 rounded-lg p-0.5 border border-border-subtle text-[12px]">
            <button
              onClick={() => setTab("installed")}
              className={`px-3 py-1 rounded-md cursor-pointer ${
                tab === "installed"
                  ? "bg-surface-1 text-ink-primary font-medium shadow-xs"
                  : "text-ink-secondary"
              }`}
            >
              已安装 ({installed.length})
            </button>
            <button
              onClick={() => setTab("catalog")}
              className={`px-3 py-1 rounded-md cursor-pointer ${
                tab === "catalog"
                  ? "bg-surface-1 text-ink-primary font-medium shadow-xs"
                  : "text-ink-secondary"
              }`}
            >
              离线市场与预留生态
            </button>
          </div>
        </div>

        <div className="flex items-center gap-2">
          <button
            onClick={() => handleInstallLocal(false)}
            className="px-3 py-1.5 rounded-xl bg-accent hover:bg-accent-hover text-accent-fg text-[12px] font-medium flex items-center gap-1.5 cursor-pointer"
          >
            <PackagePlus className="w-4 h-4" />
            <span>导入 .zip 插件包</span>
          </button>
          <button
            onClick={() => handleInstallLocal(true)}
            className="px-3 py-1.5 rounded-xl bg-surface-2 hover:bg-surface-3 border border-border-subtle text-ink-primary text-[12px] flex items-center gap-1.5 cursor-pointer"
          >
            <FolderArchive className="w-3.5 h-3.5" />
            <span>从文件夹加载</span>
          </button>
        </div>
      </header>

      <div className="flex-1 overflow-y-auto p-6 space-y-4">
        {tab === "installed" ? (
          installed.map((p) => {
            const expanded = configPluginId === p.manifest.id;
            return (
              <div
                key={p.manifest.id}
                className="p-5 rounded-2xl bg-surface-1 border border-border-subtle space-y-4"
              >
                <div className="flex items-start justify-between gap-4">
                  <div className="flex items-start gap-3.5 min-w-0">
                    <div className="w-10 h-10 rounded-xl bg-accent/15 text-accent flex items-center justify-center shrink-0">
                      <Cpu className="w-5 h-5" />
                    </div>
                    <div className="min-w-0">
                      <div className="flex items-center gap-2 flex-wrap">
                        <span className="text-[14px] font-semibold text-ink-primary">
                          {p.manifest.name}
                        </span>
                        <span className="text-[10px] px-1.5 py-0.5 rounded bg-surface-2 text-ink-muted">
                          v{p.manifest.version}
                        </span>
                        <span className="text-[10px] px-1.5 py-0.5 rounded bg-emerald-500/10 text-emerald-400">
                          {p.isBuiltin ? "内置 Rust Trait" : "Stdio JSON-RPC 2.0"}
                        </span>
                      </div>
                      <p className="text-[12px] text-ink-secondary mt-1 leading-relaxed">
                        {p.manifest.description}
                      </p>
                      <div className="flex flex-wrap gap-1.5 mt-2">
                        {p.manifest.capabilities.map((cap) => (
                          <span
                            key={cap}
                            className="text-[10px] px-2 py-0.5 rounded-md bg-surface-2 text-ink-muted"
                          >
                            {cap}
                          </span>
                        ))}
                      </div>
                    </div>
                  </div>

                  <div className="flex items-center gap-2 shrink-0">
                    {p.manifest.kind === "classifier" && (
                      <button
                        disabled={!p.enabled || runningId === p.manifest.id}
                        onClick={() => handleRun(p)}
                        className="px-3 py-1.5 rounded-xl bg-accent hover:bg-accent-hover text-accent-fg text-[12px] font-medium flex items-center gap-1.5 cursor-pointer disabled:opacity-40"
                      >
                        <Play className="w-3.5 h-3.5 fill-current" />
                        <span>{runningId === p.manifest.id ? "运行中…" : "运行分类"}</span>
                      </button>
                    )}

                    {p.manifest.configSchema.length > 0 && (
                      <button
                        onClick={() => setConfigPluginId(expanded ? null : p.manifest.id)}
                        className="p-2 rounded-xl bg-surface-2 hover:bg-surface-3 text-ink-secondary hover:text-ink-primary cursor-pointer"
                        title="插件参数配置"
                      >
                        <SlidersHorizontal className="w-4 h-4" />
                      </button>
                    )}

                    <button
                      onClick={() => handleToggle(p)}
                      className={`px-3 py-1.5 rounded-xl text-[12px] font-medium cursor-pointer border ${
                        p.enabled
                          ? "bg-emerald-500/15 text-emerald-400 border-emerald-500/30"
                          : "bg-surface-2 text-ink-muted border-border-subtle"
                      }`}
                    >
                      {p.enabled ? "已启用" : "已禁用"}
                    </button>

                    {!p.isBuiltin && (
                      <button
                        onClick={() => handleUninstall(p)}
                        className="p-2 rounded-xl hover:bg-rose-500/15 text-ink-muted hover:text-rose-400 cursor-pointer"
                        title="卸载插件"
                      >
                        <Trash2 className="w-4 h-4" />
                      </button>
                    )}
                  </div>
                </div>

                {/* Dynamic Config Schema Form */}
                {expanded && p.manifest.configSchema.length > 0 && (
                  <div className="pt-4 border-t border-border-subtle grid grid-cols-1 md:grid-cols-2 gap-4">
                    {p.manifest.configSchema.map((field) => {
                      const val = p.config[field.key] ?? field.defaultValue;
                      return (
                        <div
                          key={field.key}
                          className="p-3 rounded-xl bg-surface-2/60 border border-border-subtle flex items-center justify-between gap-3"
                        >
                          <div className="min-w-0">
                            <div className="text-[12px] font-medium text-ink-primary">
                              {field.label}
                            </div>
                            {field.description && (
                              <div className="text-[11px] text-ink-muted mt-0.5">
                                {field.description}
                              </div>
                            )}
                          </div>
                          {field.fieldType === "boolean" ? (
                            <input
                              type="checkbox"
                              checked={Boolean(val)}
                              onChange={(e) => handleUpdateField(p, field.key, e.target.checked)}
                              className="w-4 h-4 accent-accent cursor-pointer"
                            />
                          ) : field.fieldType === "number" ? (
                            <input
                              type="number"
                              step="0.05"
                              min="0.1"
                              max="1"
                              value={Number(val)}
                              onChange={(e) =>
                                handleUpdateField(p, field.key, Number(e.target.value))
                              }
                              className="w-20 h-8 px-2 rounded-lg bg-surface-1 border border-border-subtle text-[12px] text-ink-primary text-right"
                            />
                          ) : (
                            <input
                              type="text"
                              value={String(val ?? "")}
                              onChange={(e) => handleUpdateField(p, field.key, e.target.value)}
                              className="w-36 h-8 px-2 rounded-lg bg-surface-1 border border-border-subtle text-[12px] text-ink-primary"
                            />
                          )}
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>
            );
          })
        ) : (
          <div className="space-y-4">
            <div className="p-4 rounded-2xl bg-accent/10 border border-accent/25 text-[12px] text-ink-primary leading-relaxed">
              <strong>纯离线插件架构说明：</strong>
              PhotoSee 运行时不访问任何外部网络。后续任意本地机器学习模型（CLIP 场景识别、人脸聚类、OCR、美学评分等）只需实现标准的{" "}
              <code className="px-1.5 py-0.5 rounded bg-surface-2">Stdio JSON-RPC 2.0</code>{" "}
              <code className="px-1.5 py-0.5 rounded bg-surface-2">classify_batch</code>{" "}
              接口并附带 <code className="px-1.5 py-0.5 rounded bg-surface-2">plugin.json</code>，即可通过右上角「导入 .zip 插件包」离线安装。
            </div>

            <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
              {catalog.map((item) => (
                <div
                  key={item.id}
                  className="p-5 rounded-2xl bg-surface-1 border border-border-subtle flex flex-col justify-between gap-4"
                >
                  <div className="space-y-2">
                    <div className="flex items-center justify-between gap-2">
                      <div className="flex items-center gap-2">
                        <Puzzle className="w-4 h-4 text-accent" />
                        <span className="text-[14px] font-semibold text-ink-primary">
                          {item.name}
                        </span>
                      </div>
                      {item.status === "installed" ? (
                        <span className="inline-flex items-center gap-1 text-[11px] text-emerald-400">
                          <CheckCircle2 className="w-3.5 h-3.5" />
                          已就绪
                        </span>
                      ) : (
                        <span className="text-[10px] px-2 py-0.5 rounded-md bg-surface-2 text-ink-muted">
                          离线预留位
                        </span>
                      )}
                    </div>
                    <p className="text-[12px] text-ink-secondary leading-relaxed">
                      {item.description}
                    </p>
                  </div>

                  <div className="flex items-center justify-between pt-3 border-t border-border-subtle text-[11px] text-ink-muted">
                    <span>协议：{item.protocolHint}</span>
                    {item.status !== "installed" && (
                      <button
                        onClick={() => handleInstallLocal(false)}
                        className="text-accent hover:underline cursor-pointer"
                      >
                        导入离线包
                      </button>
                    )}
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}
      </div>
    </div>
  );
};
