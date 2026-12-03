import React, { useEffect, useState } from "react";
import { RotateCw, RotateCcw, FlipHorizontal2, FlipVertical2, X, Check, Undo2 } from "lucide-react";
import { api, ImageEditParams, mediaUrl } from "../lib/api";
import { useAppStore } from "../stores/appStore";

const DEFAULT_PARAMS: ImageEditParams = {
  rotateDeg: 0,
  flipH: false,
  flipV: false,
  cropX: 0,
  cropY: 0,
  cropW: 1,
  cropH: 1,
  brightness: 0,
  contrast: 0,
  saturation: 0,
  temperature: 0,
  overwrite: false,
};

export const ImageEditorModal: React.FC = () => {
  const {
    editingItem,
    closeEditor,
    libraryVersion,
    bumpLibraryVersion,
    openLightbox,
    lightboxIndex,
    lightboxTotal,
    pushToast,
  } = useAppStore();

  const [params, setParams] = useState<ImageEditParams>(DEFAULT_PARAMS);
  const [saving, setSaving] = useState(false);

  // Every time the editor opens for an item, start from a clean slate
  useEffect(() => {
    setParams(DEFAULT_PARAMS);
  }, [editingItem?.id]);

  // Esc closes the editor
  useEffect(() => {
    if (!editingItem) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !saving) {
        e.stopPropagation();
        closeEditor();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [editingItem, saving, closeEditor]);

  if (!editingItem) return null;

  const setCropRatio = (ratio: number | null) => {
    if (!ratio) {
      setParams((p) => ({ ...p, cropX: 0, cropY: 0, cropW: 1, cropH: 1 }));
      return;
    }
    const imgRatio =
      editingItem.width > 0 && editingItem.height > 0
        ? editingItem.width / editingItem.height
        : 1.5;
    if (imgRatio > ratio) {
      const w = ratio / imgRatio;
      setParams((p) => ({ ...p, cropX: (1 - w) / 2, cropY: 0, cropW: w, cropH: 1 }));
    } else {
      const h = imgRatio / ratio;
      setParams((p) => ({ ...p, cropX: 0, cropY: (1 - h) / 2, cropW: 1, cropH: h }));
    }
  };

  const handleSave = async (overwrite: boolean) => {
    setSaving(true);
    try {
      const saved = await api.applyImageEdit(editingItem.id, { ...params, overwrite });
      bumpLibraryVersion();
      openLightbox(saved, Math.max(0, lightboxIndex), Math.max(1, lightboxTotal));
      pushToast(overwrite ? "已覆盖保存原图" : `已另存为 ${saved.filename}`, "success");
      setParams(DEFAULT_PARAMS);
      closeEditor();
    } catch (e) {
      pushToast(`保存失败：${String(e)}`, "error");
    } finally {
      setSaving(false);
    }
  };

  const filterCss = `brightness(${1 + params.brightness / 150}) contrast(${
    1 + params.contrast / 120
  }) saturate(${1 + params.saturation / 100}) sepia(${Math.max(0, params.temperature / 160)}) hue-rotate(${
    params.temperature < 0 ? params.temperature * 0.35 : 0
  }deg)`;

  const transformCss = `rotate(${params.rotateDeg}deg) scaleX(${params.flipH ? -1 : 1}) scaleY(${
    params.flipV ? -1 : 1
  })`;

  return (
    <div className="fixed inset-0 z-50 bg-black/92 backdrop-blur-md flex flex-col">
      {/* Header */}
      <div className="h-14 px-5 border-b border-white/10 flex items-center justify-between">
        <div className="flex items-center gap-3">
          <button
            onClick={closeEditor}
            className="p-2 rounded-lg hover:bg-white/10 text-zinc-300 cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
          <span className="text-[14px] font-semibold text-white">暗房编辑 · {editingItem.filename}</span>
        </div>

        <div className="flex items-center gap-2">
          <button
            onClick={() => setParams(DEFAULT_PARAMS)}
            className="px-3 py-1.5 rounded-lg bg-white/10 hover:bg-white/15 text-zinc-200 text-[12px] flex items-center gap-1.5 cursor-pointer"
          >
            <Undo2 className="w-3.5 h-3.5" />
            <span>重置</span>
          </button>
          <button
            disabled={saving}
            onClick={() => handleSave(false)}
            className="px-3.5 py-1.5 rounded-lg bg-accent hover:bg-accent-hover text-accent-fg text-[12px] font-medium flex items-center gap-1.5 cursor-pointer disabled:opacity-50"
          >
            <Check className="w-3.5 h-3.5" />
            <span>{saving ? "处理中…" : "另存为副本"}</span>
          </button>
          {editingItem.mediaType === "image" && (
            <button
              disabled={saving}
              onClick={() => handleSave(true)}
              className="px-3.5 py-1.5 rounded-lg bg-white/15 hover:bg-white/25 text-white text-[12px] font-medium cursor-pointer disabled:opacity-50"
            >
              覆盖原图
            </button>
          )}
        </div>
      </div>

      {/* Body */}
      <div className="flex-1 flex min-h-0">
        {/* Live Preview Canvas */}
        <div className="flex-1 flex items-center justify-center p-8 overflow-hidden">
          <div className="relative inline-block max-w-full max-h-full">
            <img
              src={mediaUrl(editingItem.id, editingItem.thumbHash || libraryVersion)}
              alt={editingItem.filename}
              style={{ filter: filterCss, transform: transformCss }}
              className="max-w-[65vw] max-h-[75vh] object-contain transition-transform duration-150 rounded-sm"
            />
            {/* Crop Overlay Frame */}
            {(params.cropW < 1 || params.cropH < 1) && (
              <div
                style={{
                  left: `${params.cropX * 100}%`,
                  top: `${params.cropY * 100}%`,
                  width: `${params.cropW * 100}%`,
                  height: `${params.cropH * 100}%`,
                }}
                className="absolute border-2 border-accent shadow-[0_0_0_9999px_rgba(0,0,0,0.55)] pointer-events-none"
              />
            )}
          </div>
        </div>

        {/* Controls Panel */}
        <aside className="w-80 shrink-0 bg-[#12141b] border-l border-white/10 p-5 overflow-y-auto space-y-6 text-zinc-200">
          {/* Transform */}
          <div className="space-y-2.5">
            <div className="text-[12px] font-medium text-zinc-400">旋转与翻转</div>
            <div className="grid grid-cols-4 gap-2">
              <button
                onClick={() => setParams((p) => ({ ...p, rotateDeg: (p.rotateDeg + 270) % 360 }))}
                className="py-2 rounded-lg bg-white/5 hover:bg-white/10 flex flex-col items-center gap-1 text-[11px] cursor-pointer"
              >
                <RotateCcw className="w-4 h-4" />
                <span>左旋</span>
              </button>
              <button
                onClick={() => setParams((p) => ({ ...p, rotateDeg: (p.rotateDeg + 90) % 360 }))}
                className="py-2 rounded-lg bg-white/5 hover:bg-white/10 flex flex-col items-center gap-1 text-[11px] cursor-pointer"
              >
                <RotateCw className="w-4 h-4" />
                <span>右旋</span>
              </button>
              <button
                onClick={() => setParams((p) => ({ ...p, flipH: !p.flipH }))}
                className={`py-2 rounded-lg flex flex-col items-center gap-1 text-[11px] cursor-pointer ${
                  params.flipH ? "bg-white text-black" : "bg-white/5 hover:bg-white/10"
                }`}
              >
                <FlipHorizontal2 className="w-4 h-4" />
                <span>水平</span>
              </button>
              <button
                onClick={() => setParams((p) => ({ ...p, flipV: !p.flipV }))}
                className={`py-2 rounded-lg flex flex-col items-center gap-1 text-[11px] cursor-pointer ${
                  params.flipV ? "bg-white text-black" : "bg-white/5 hover:bg-white/10"
                }`}
              >
                <FlipVertical2 className="w-4 h-4" />
                <span>垂直</span>
              </button>
            </div>
          </div>

          {/* Crop Presets */}
          <div className="space-y-2.5">
            <div className="text-[12px] font-medium text-zinc-400">裁剪比例</div>
            <div className="grid grid-cols-3 gap-1.5 text-[11px]">
              {[
                { label: "原图", ratio: null },
                { label: "1:1", ratio: 1 },
                { label: "4:3", ratio: 4 / 3 },
                { label: "3:2", ratio: 3 / 2 },
                { label: "16:9", ratio: 16 / 9 },
                { label: "9:16", ratio: 9 / 16 },
              ].map((c) => (
                <button
                  key={c.label}
                  onClick={() => setCropRatio(c.ratio)}
                  className="py-1.5 rounded-lg bg-white/5 hover:bg-white/15 text-zinc-200 cursor-pointer"
                >
                  {c.label}
                </button>
              ))}
            </div>
          </div>

          {/* Tone Sliders */}
          <div className="space-y-4">
            <div className="text-[12px] font-medium text-zinc-400">光影与色彩</div>
            {[
              { key: "brightness" as const, label: "亮度" },
              { key: "contrast" as const, label: "对比度" },
              { key: "saturation" as const, label: "饱和度" },
              { key: "temperature" as const, label: "色温" },
            ].map((s) => (
              <div key={s.key} className="space-y-1.5">
                <div className="flex justify-between text-[11px]">
                  <span className="text-zinc-300">{s.label}</span>
                  <span className="text-zinc-400 tabular-nums">{params[s.key]}</span>
                </div>
                <input
                  type="range"
                  min={-100}
                  max={100}
                  value={params[s.key]}
                  onChange={(e) => setParams((p) => ({ ...p, [s.key]: Number(e.target.value) }))}
                  className="w-full accent-accent cursor-pointer"
                />
              </div>
            ))}
          </div>
        </aside>
      </div>
    </div>
  );
};
