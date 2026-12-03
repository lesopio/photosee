import React, { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { useShallow } from "zustand/react/shallow";
import {
  X,
  ChevronLeft,
  ChevronRight,
  Heart,
  Copy,
  Sliders,
  Trash2,
  Info,
  FolderOpen,
  Play,
  Pause,
  RotateCcw,
  Volume2,
  VolumeX,
  Star,
  Plus,
  ZoomIn,
  ZoomOut,
  Maximize,
} from "lucide-react";
import {
  api,
  formatBytes,
  formatDateTime,
  formatDuration,
  MediaItem,
  mediaUrl,
  thumbUrl,
  VlcPlaybackState,
} from "../lib/api";
import { useAppStore } from "../stores/appStore";

const MIN_ZOOM = 1;
const MAX_ZOOM = 8;

interface Pan {
  x: number;
  y: number;
}

export const Lightbox: React.FC = () => {
  const {
    lightboxItem,
    lightboxIndex,
    lightboxTotal,
    query,
    libraryVersion,
    editingItem,
    deleteTargetIds,
    addToAlbumIds,
    openLightbox,
    closeLightbox,
    openEditor,
    openDeleteModal,
    openAddToAlbumModal,
    pushToast,
    bumpLibraryVersion,
  } = useAppStore(
    useShallow((s) => ({
      lightboxItem: s.lightboxItem,
      lightboxIndex: s.lightboxIndex,
      lightboxTotal: s.lightboxTotal,
      query: s.query,
      libraryVersion: s.libraryVersion,
      editingItem: s.editingItem,
      deleteTargetIds: s.deleteTargetIds,
      addToAlbumIds: s.addToAlbumIds,
      openLightbox: s.openLightbox,
      closeLightbox: s.closeLightbox,
      openEditor: s.openEditor,
      openDeleteModal: s.openDeleteModal,
      openAddToAlbumModal: s.openAddToAlbumModal,
      pushToast: s.pushToast,
      bumpLibraryVersion: s.bumpLibraryVersion,
    }))
  );

  const [detail, setDetail] = useState<MediaItem | null>(lightboxItem);
  const [showInspector, setShowInspector] = useState(false);
  const [fullLoaded, setFullLoaded] = useState(false);

  // Zoom & pan state (pan is in screen px relative to the stage center)
  const [zoom, setZoom] = useState(1);
  const [pan, setPan] = useState<Pan>({ x: 0, y: 0 });
  const [dragging, setDragging] = useState(false);
  const zoomRef = useRef(1);
  const panRef = useRef<Pan>({ x: 0, y: 0 });
  zoomRef.current = zoom;
  panRef.current = pan;
  const stageRef = useRef<HTMLDivElement>(null);
  const imgRef = useRef<HTMLImageElement>(null);
  const [imgRatio, setImgRatio] = useState<number | null>(null);
  const [stageSize, setStageSize] = useState<{ w: number; h: number } | null>(null);
  const fitBox = (() => {
    if (!imgRatio || !stageSize || stageSize.w < 20 || stageSize.h < 20) return null;
    const maxW = stageSize.w - 24;
    const maxH = stageSize.h - 24;
    let w = maxW;
    let h = w / imgRatio;
    if (h > maxH) {
      h = maxH;
      w = h * imgRatio;
    }
    return { width: Math.round(w), height: Math.round(h) };
  })();
  const dragRef = useRef<{
    pointerId: number;
    startX: number;
    startY: number;
    origin: Pan;
    moved: boolean;
  } | null>(null);

  // Metadata editing state
  const [noteDraft, setNoteDraft] = useState("");
  const [tagInput, setTagInput] = useState("");
  const [dateDraft, setDateDraft] = useState("");

  // libVLC video playback state
  const videoHostRef = useRef<HTMLDivElement>(null);
  const [vlcState, setVlcState] = useState<VlcPlaybackState | null>(null);
  const [vlcError, setVlcError] = useState<string | null>(null);
  const [scrubMs, setScrubMs] = useState<number | null>(null);
  const lastSeekRef = useRef(0);

  const modalCovering = Boolean(editingItem || deleteTargetIds || addToAlbumIds);
  const modalCoveringRef = useRef(modalCovering);
  modalCoveringRef.current = modalCovering;

  const isVideo = detail?.mediaType === "video";

  const applyDetail = useCallback((d: MediaItem) => {
    setDetail(d);
    setNoteDraft(d.note);
    const dt = new Date(d.takenAt * 1000);
    const isoLocal = new Date(dt.getTime() - dt.getTimezoneOffset() * 60000)
      .toISOString()
      .slice(0, 16);
    setDateDraft(isoLocal);
  }, []);

  // New item opened: reset view state & load full detail (tags etc.)
  useEffect(() => {
    if (!lightboxItem) {
      setDetail(null);
      return;
    }
    setDetail(lightboxItem);
    setZoom(1);
    setPan({ x: 0, y: 0 });
    setFullLoaded(false);
    setImgRatio(null);
    setVlcError(null);
    setVlcState(null);
    setScrubMs(null);
    let cancelled = false;
    api.getMediaDetail(lightboxItem.id).then((d) => {
      if (d && !cancelled) applyDetail(d);
    });
    return () => {
      cancelled = true;
    };
  }, [lightboxItem?.id, applyDetail]);

  // Library changed in background (indexing, edits): refresh metadata only, keep zoom/pan
  useEffect(() => {
    if (!lightboxItem) return;
    let cancelled = false;
    api.getMediaDetail(lightboxItem.id).then((d) => {
      if (d && !cancelled) setDetail(d);
    });
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [libraryVersion]);

  // ---------------- Zoom / Pan helpers ----------------

  const clampPan = useCallback((p: Pan, z: number): Pan => {
    const stage = stageRef.current;
    const img = imgRef.current;
    if (!stage || !img || z <= 1) return { x: 0, y: 0 };
    const sw = stage.clientWidth;
    const sh = stage.clientHeight;
    const iw = img.offsetWidth * z;
    const ih = img.offsetHeight * z;
    const maxX = Math.max(0, (iw - sw) / 2 + 40);
    const maxY = Math.max(0, (ih - sh) / 2 + 40);
    return {
      x: Math.max(-maxX, Math.min(maxX, p.x)),
      y: Math.max(-maxY, Math.min(maxY, p.y)),
    };
  }, []);

  /** Zoom to `nextZoom` keeping the given client point fixed on screen. */
  const zoomAt = useCallback(
    (nextZoom: number, clientX?: number, clientY?: number) => {
      const z0 = zoomRef.current;
      const z1 = Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, nextZoom));
      if (z1 === z0) return;
      const stage = stageRef.current;
      let cx = 0;
      let cy = 0;
      if (stage && clientX !== undefined && clientY !== undefined) {
        const r = stage.getBoundingClientRect();
        cx = clientX - (r.left + r.width / 2);
        cy = clientY - (r.top + r.height / 2);
      }
      const p0 = panRef.current;
      const next = {
        x: cx - (cx - p0.x) * (z1 / z0),
        y: cy - (cy - p0.y) * (z1 / z0),
      };
      setZoom(z1);
      setPan(clampPan(next, z1));
    },
    [clampPan]
  );

  const resetView = useCallback(() => {
    setZoom(1);
    setPan({ x: 0, y: 0 });
  }, []);

  // Non-passive wheel listener so we can preventDefault and zoom around the cursor
  useEffect(() => {
    const stage = stageRef.current;
    if (!stage || isVideo || !detail) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const factor = Math.exp(-e.deltaY * 0.0015);
      zoomAt(zoomRef.current * factor, e.clientX, e.clientY);
    };
    stage.addEventListener("wheel", onWheel, { passive: false });
    return () => stage.removeEventListener("wheel", onWheel);
  }, [isVideo, detail?.id, zoomAt]);

  // Keep pan valid when the stage resizes (inspector toggle / window resize)
  useEffect(() => {
    const stage = stageRef.current;
    if (!stage || isVideo) return;
    const ro = new ResizeObserver(() => {
      setStageSize({ w: stage.clientWidth, h: stage.clientHeight });
      setPan((p) => clampPan(p, zoomRef.current));
    });
    ro.observe(stage);
    return () => ro.disconnect();
  }, [isVideo, detail?.id, clampPan]);

  const navigate = useCallback(
    async (delta: number) => {
      const nextIdx = lightboxIndex + delta;
      if (nextIdx < 0 || nextIdx >= lightboxTotal) return;
      const slice = await api.getMediaSlice(query, nextIdx, 1);
      if (slice[0]) {
        openLightbox(slice[0], nextIdx, lightboxTotal);
      }
    },
    [lightboxIndex, lightboxTotal, query, openLightbox]
  );

  const onStagePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    dragRef.current = {
      pointerId: e.pointerId,
      startX: e.clientX,
      startY: e.clientY,
      origin: { ...panRef.current },
      moved: false,
    };
    setDragging(true);
  };

  const onStagePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const d = dragRef.current;
    if (!d || d.pointerId !== e.pointerId) return;
    const dx = e.clientX - d.startX;
    const dy = e.clientY - d.startY;
    if (Math.abs(dx) + Math.abs(dy) > 3) d.moved = true;
    if (zoomRef.current > 1) {
      setPan(clampPan({ x: d.origin.x + dx, y: d.origin.y + dy }, zoomRef.current));
    } else {
      // At fit-zoom: visual swipe feedback, navigates on release
      setPan({ x: dx * 0.6, y: 0 });
    }
  };

  const onStagePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    const d = dragRef.current;
    if (!d || d.pointerId !== e.pointerId) return;
    dragRef.current = null;
    setDragging(false);
    try {
      e.currentTarget.releasePointerCapture(e.pointerId);
    } catch {}
    if (zoomRef.current <= 1) {
      const dx = e.clientX - d.startX;
      setPan({ x: 0, y: 0 });
      if (Math.abs(dx) > 90) navigate(dx < 0 ? 1 : -1);
    }
  };

  const onStageDoubleClick = (e: React.MouseEvent<HTMLDivElement>) => {
    if (zoomRef.current > 1) resetView();
    else zoomAt(2.5, e.clientX, e.clientY);
  };

  // ---------------- libVLC lifecycle ----------------

  // Compute physical pixel bounds for the native libVLC host HWND
  const computeVlcBounds = useCallback(() => {
    const el = videoHostRef.current;
    if (!el) return null;
    const rect = el.getBoundingClientRect();
    const dpr = window.devicePixelRatio || 1;
    return {
      x: Math.round(rect.left * dpr),
      y: Math.round(rect.top * dpr),
      width: Math.round(rect.width * dpr),
      height: Math.round(rect.height * dpr),
    };
  }, []);

  useEffect(() => {
    if (!detail || detail.mediaType !== "video") return;

    let cancelled = false;
    const startPlay = async () => {
      const bounds = computeVlcBounds();
      if (!bounds || cancelled) return;
      try {
        await api.vlcPlay(detail.path, bounds);
        if (cancelled) return;
        setVlcError(null);
        if (modalCoveringRef.current) api.vlcHide().catch(() => {});
      } catch (e) {
        if (!cancelled) {
          setVlcError(String(e));
          api.vlcHide().catch(() => {});
        }
      }
    };
    // Wait one frame so layout (and the inspector width) is final before positioning the HWND
    const raf = requestAnimationFrame(() => {
      startPlay();
    });

    const poll = setInterval(() => {
      api
        .vlcGetState()
        .then((st) => {
          if (cancelled) return;
          setVlcState(st);
          if (st.error) {
            setVlcError("libVLC 无法解码该视频（文件损坏或编码不受支持）");
            api.vlcHide().catch(() => {});
          }
        })
        .catch(() => {});
    }, 250);

    let pending = false;
    const syncBounds = () => {
      if (pending) return;
      pending = true;
      requestAnimationFrame(() => {
        pending = false;
        if (cancelled) return;
        const b = computeVlcBounds();
        if (b) api.vlcSetBounds(b, !modalCoveringRef.current).catch(() => {});
      });
    };
    window.addEventListener("resize", syncBounds);
    const unlistenGeo = listen("window-geometry-changed", syncBounds);
    const ro = new ResizeObserver(syncBounds);
    if (videoHostRef.current) ro.observe(videoHostRef.current);

    return () => {
      cancelled = true;
      cancelAnimationFrame(raf);
      clearInterval(poll);
      window.removeEventListener("resize", syncBounds);
      unlistenGeo.then((u) => u()).catch(() => {});
      ro.disconnect();
      api.vlcStop().catch(() => {});
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [detail?.id, detail?.mediaType, detail?.path, computeVlcBounds]);

  // Hide native HWND while a modal covers the lightbox, re-show afterwards
  useEffect(() => {
    if (!detail || detail.mediaType !== "video" || vlcError) return;
    if (modalCovering) {
      api.vlcHide().catch(() => {});
      return;
    }
    const raf = requestAnimationFrame(() => {
      const b = computeVlcBounds();
      if (b) api.vlcSetBounds(b, true).catch(() => {});
    });
    return () => cancelAnimationFrame(raf);
  }, [showInspector, modalCovering, detail?.id, detail?.mediaType, vlcError, computeVlcBounds]);

  const togglePlay = useCallback(() => {
    const playing = Boolean(vlcState?.isPlaying);
    api.vlcSetPause(playing).catch(() => {});
    setVlcState((s) => (s ? { ...s, isPlaying: !playing } : s));
  }, [vlcState?.isPlaying]);

  const seekBy = useCallback(
    (deltaMs: number) => {
      if (!vlcState) return;
      const target = Math.max(0, Math.min(vlcState.durationMs || 0, vlcState.positionMs + deltaMs));
      api.vlcSeek(target).catch(() => {});
    },
    [vlcState]
  );

  // ---------------- Actions ----------------

  const handleClose = useCallback(() => {
    api.vlcStop().catch(() => {});
    closeLightbox();
  }, [closeLightbox]);

  const handleToggleFavorite = useCallback(async () => {
    if (!detail) return;
    try {
      const updated = await api.updateMediaMetadata(detail.id, { isFavorite: !detail.isFavorite });
      setDetail(updated);
      bumpLibraryVersion();
    } catch (e) {
      pushToast(`操作失败：${String(e)}`, "error");
    }
  }, [detail, bumpLibraryVersion, pushToast]);

  const handleCopy = useCallback(async () => {
    if (!detail) return;
    try {
      await api.copyMediaClipboard([detail.id]);
      pushToast("已复制到剪贴板", "success");
    } catch (e) {
      pushToast(`复制失败：${String(e)}`, "error");
    }
  }, [detail, pushToast]);

  // Keyboard shortcuts
  useEffect(() => {
    if (!detail || modalCovering) return;
    const onKey = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
      const k = e.key.toLowerCase();

      if (e.key === "Escape") {
        if (zoomRef.current > 1) resetView();
        else handleClose();
      } else if (e.key === "ArrowLeft") {
        if (detail.mediaType === "video" && e.shiftKey) seekBy(-5000);
        else navigate(-1);
      } else if (e.key === "ArrowRight") {
        if (detail.mediaType === "video" && e.shiftKey) seekBy(5000);
        else navigate(1);
      } else if (e.key === " " && detail.mediaType === "video") {
        e.preventDefault();
        togglePlay();
      } else if ((e.ctrlKey || e.metaKey) && k === "c") {
        handleCopy();
      } else if (e.ctrlKey || e.metaKey || e.altKey) {
        return;
      } else if (k === "i") {
        setShowInspector((s) => !s);
      } else if (k === "f") {
        handleToggleFavorite();
      } else if (k === "e" && detail.mediaType !== "video") {
        openEditor(detail);
      } else if (e.key === "Delete") {
        openDeleteModal([detail.id]);
      } else if ((e.key === "+" || e.key === "=") && detail.mediaType !== "video") {
        zoomAt(zoomRef.current * 1.25);
      } else if (e.key === "-" && detail.mediaType !== "video") {
        zoomAt(zoomRef.current / 1.25);
      } else if (e.key === "0" && detail.mediaType !== "video") {
        resetView();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [
    detail,
    modalCovering,
    navigate,
    togglePlay,
    seekBy,
    handleClose,
    handleCopy,
    handleToggleFavorite,
    openEditor,
    openDeleteModal,
    zoomAt,
    resetView,
  ]);

  // Re-clamp when the full-resolution image swaps in (its layout size may differ)
  useLayoutEffect(() => {
    setPan((p) => clampPan(p, zoomRef.current));
  }, [fullLoaded, clampPan]);

  if (!detail) return null;

  const handleSetRating = async (rating: number) => {
    const next = detail.rating === rating ? 0 : rating;
    try {
      const updated = await api.updateMediaMetadata(detail.id, { rating: next });
      setDetail(updated);
      bumpLibraryVersion();
    } catch (e) {
      pushToast(`评分失败：${String(e)}`, "error");
    }
  };

  const handleSaveNote = async () => {
    if (noteDraft === detail.note) return;
    try {
      const updated = await api.updateMediaMetadata(detail.id, { note: noteDraft });
      setDetail(updated);
      pushToast("备注已保存", "success");
    } catch (e) {
      pushToast(`保存失败：${String(e)}`, "error");
    }
  };

  const handleSaveDate = async () => {
    const ts = Math.floor(new Date(dateDraft).getTime() / 1000);
    if (!Number.isFinite(ts) || ts <= 0) return;
    try {
      const updated = await api.updateMediaMetadata(detail.id, { takenAt: ts });
      setDetail(updated);
      bumpLibraryVersion();
      pushToast("拍摄时间已更新", "success");
    } catch (e) {
      pushToast(`保存失败：${String(e)}`, "error");
    }
  };

  const handleAddUserTag = async () => {
    const clean = tagInput.trim();
    if (!clean) return;
    const currentUserTags = detail.tags.filter((t) => t.source === "user").map((t) => t.name);
    if (!currentUserTags.includes(clean)) {
      try {
        const updated = await api.updateMediaMetadata(detail.id, {
          tags: [...currentUserTags, clean],
        });
        setDetail(updated);
        bumpLibraryVersion();
      } catch (e) {
        pushToast(`添加标签失败：${String(e)}`, "error");
        return;
      }
    }
    setTagInput("");
  };

  const handleRemoveUserTag = async (name: string) => {
    const remaining = detail.tags
      .filter((t) => t.source === "user" && t.name !== name)
      .map((t) => t.name);
    try {
      const updated = await api.updateMediaMetadata(detail.id, { tags: remaining });
      setDetail(updated);
      bumpLibraryVersion();
    } catch (e) {
      pushToast(`删除标签失败：${String(e)}`, "error");
    }
  };

  const durationMs = vlcState?.durationMs || detail.durationMs || 0;
  const positionMs = scrubMs ?? vlcState?.positionMs ?? 0;
  const ended = Boolean(vlcState?.ended);
  const cacheKey = detail.thumbHash || String(detail.mtime);

  return (
    <div className="fixed inset-0 z-40 bg-[#08090c] flex flex-col select-none">
      {/* Top Bar (always outside VLC HWND bounds) */}
      <div className="h-13 shrink-0 px-4 border-b border-white/10 bg-[#0d0f14] flex items-center justify-between gap-3">
        <div className="flex items-center gap-3 min-w-0">
          <button
            onClick={handleClose}
            className="p-2 rounded-lg hover:bg-white/10 text-zinc-300 hover:text-white cursor-pointer"
            title="关闭 (Esc)"
          >
            <X className="w-4 h-4" />
          </button>
          <div className="min-w-0">
            <div className="text-[13px] font-medium text-white truncate">{detail.filename}</div>
            <div className="text-[11px] text-zinc-400 tabular-nums">
              {lightboxTotal > 0 && `${(lightboxIndex + 1).toLocaleString()} / ${lightboxTotal.toLocaleString()} · `}
              {formatDateTime(detail.takenAt)} · {detail.width}×{detail.height} ·{" "}
              {formatBytes(detail.fileSize)}
            </div>
          </div>
        </div>

        <div className="flex items-center gap-1">
          {!isVideo && (
            <>
              <button
                onClick={() => zoomAt(zoom / 1.25)}
                disabled={zoom <= MIN_ZOOM}
                className="p-2 rounded-lg hover:bg-white/10 text-zinc-300 hover:text-white disabled:opacity-30 cursor-pointer"
                title="缩小 (-)"
              >
                <ZoomOut className="w-4 h-4" />
              </button>
              <button
                onClick={resetView}
                className="px-2 py-1 min-w-12 rounded-lg hover:bg-white/10 text-[11px] text-zinc-300 tabular-nums cursor-pointer"
                title="适应窗口 (0)"
              >
                {Math.round(zoom * 100)}%
              </button>
              <button
                onClick={() => zoomAt(zoom * 1.25)}
                disabled={zoom >= MAX_ZOOM}
                className="p-2 rounded-lg hover:bg-white/10 text-zinc-300 hover:text-white disabled:opacity-30 cursor-pointer"
                title="放大 (+)"
              >
                <ZoomIn className="w-4 h-4" />
              </button>
              <button
                onClick={resetView}
                className="p-2 rounded-lg hover:bg-white/10 text-zinc-300 hover:text-white cursor-pointer"
                title="适应窗口"
              >
                <Maximize className="w-4 h-4" />
              </button>
              <div className="w-px h-4 bg-white/10 mx-1" />
            </>
          )}

          <button
            onClick={handleToggleFavorite}
            className={`p-2 rounded-lg hover:bg-white/10 cursor-pointer ${
              detail.isFavorite ? "text-rose-400" : "text-zinc-300 hover:text-white"
            }`}
            title="收藏 (F)"
          >
            <Heart className="w-4 h-4" fill={detail.isFavorite ? "currentColor" : "none"} />
          </button>
          <button
            onClick={handleCopy}
            className="p-2 rounded-lg hover:bg-white/10 text-zinc-300 hover:text-white cursor-pointer"
            title="复制到剪贴板 (Ctrl+C)"
          >
            <Copy className="w-4 h-4" />
          </button>
          <button
            onClick={() => openAddToAlbumModal([detail.id])}
            className="p-2 rounded-lg hover:bg-white/10 text-zinc-300 hover:text-white cursor-pointer"
            title="添加到相册"
          >
            <Plus className="w-4 h-4" />
          </button>
          {!isVideo && (
            <button
              onClick={() => openEditor(detail)}
              className="p-2 rounded-lg hover:bg-white/10 text-zinc-300 hover:text-white cursor-pointer"
              title="编辑图片 (E)"
            >
              <Sliders className="w-4 h-4" />
            </button>
          )}
          <button
            onClick={() => openDeleteModal([detail.id])}
            className="p-2 rounded-lg hover:bg-rose-500/20 text-zinc-300 hover:text-rose-400 cursor-pointer"
            title="删除 (Delete)"
          >
            <Trash2 className="w-4 h-4" />
          </button>
          <button
            onClick={() => setShowInspector((s) => !s)}
            className={`p-2 rounded-lg cursor-pointer ${
              showInspector ? "bg-white/15 text-white" : "hover:bg-white/10 text-zinc-300 hover:text-white"
            }`}
            title="信息与元数据编辑 (I)"
          >
            <Info className="w-4 h-4" />
          </button>
        </div>
      </div>

      {/* Main Content Area: Stage + Optional Inspector Drawer */}
      <div className="flex-1 flex min-h-0">
        <div className="flex-1 flex flex-col min-w-0 relative">
          <div className="flex-1 flex items-stretch relative overflow-hidden">
            {/* Left nav strip (outside the VLC viewport for videos) */}
            <button
              onClick={() => navigate(-1)}
              disabled={lightboxIndex <= 0}
              className="w-12 shrink-0 flex items-center justify-center text-zinc-400 hover:text-white hover:bg-white/5 disabled:opacity-20 disabled:hover:bg-transparent cursor-pointer z-10"
              title="上一项 (←)"
            >
              <ChevronLeft className="w-6 h-6" />
            </button>

            {isVideo ? (
              <div
                ref={videoHostRef}
                className="flex-1 min-w-0 bg-black flex items-center justify-center relative"
              >
                {vlcError ? (
                  <div className="text-center p-6 max-w-md space-y-2">
                    <div className="text-rose-400 text-sm font-medium">视频无法播放</div>
                    <div className="text-xs text-zinc-400 break-all">{vlcError}</div>
                    <button
                      onClick={() => api.revealInExplorer(detail.path)}
                      className="mt-2 px-3 py-1.5 rounded-lg bg-white/10 hover:bg-white/15 text-[12px] text-white cursor-pointer inline-flex items-center gap-1.5"
                    >
                      <FolderOpen className="w-3.5 h-3.5" />
                      在资源管理器中显示
                    </button>
                  </div>
                ) : (
                  <img
                    src={thumbUrl(detail.id, "md", cacheKey)}
                    alt=""
                    draggable={false}
                    className="max-w-full max-h-full object-contain opacity-40"
                  />
                )}
              </div>
            ) : (
              <div
                ref={stageRef}
                onPointerDown={onStagePointerDown}
                onPointerMove={onStagePointerMove}
                onPointerUp={onStagePointerUp}
                onPointerCancel={onStagePointerUp}
                onDoubleClick={onStageDoubleClick}
                className={`flex-1 min-w-0 flex items-center justify-center overflow-hidden touch-none ${
                  zoom > 1 ? (dragging ? "cursor-grabbing" : "cursor-grab") : "cursor-zoom-in"
                }`}
              >
                <div
                  style={{
                    transform: `translate3d(${pan.x}px, ${pan.y}px, 0) scale(${zoom})`,
                    transition: dragging ? "none" : "transform 120ms ease-out",
                  }}
                  className="relative flex items-center justify-center will-change-transform"
                >
                  {!fullLoaded && (
                    <img
                      ref={imgRef}
                      src={thumbUrl(detail.id, "md", cacheKey)}
                      alt={detail.filename}
                      draggable={false}
                      onLoad={(e) => {
                        const el = e.currentTarget;
                        if (el.naturalWidth > 0 && !imgRatio) setImgRatio(el.naturalWidth / el.naturalHeight);
                      }}
                      className={`${fitBox ? "" : "max-w-[calc(100vw-7rem)] max-h-[calc(100vh-8rem)]"} object-contain rounded-sm pointer-events-none`}
                      style={fitBox ?? undefined}
                    />
                  )}
                  <img
                    ref={fullLoaded ? imgRef : undefined}
                    src={mediaUrl(detail.id, cacheKey)}
                    alt={detail.filename}
                    draggable={false}
                    onLoad={(e) => {
                      const el = e.currentTarget;
                      if (el.naturalWidth > 0) setImgRatio(el.naturalWidth / el.naturalHeight);
                      setFullLoaded(true);
                    }}
                    className={`${fitBox ? "" : "max-w-[calc(100vw-7rem)] max-h-[calc(100vh-8rem)]"} object-contain rounded-sm pointer-events-none ${
                      fullLoaded ? "opacity-100" : "opacity-0 absolute"
                    }`}
                    style={fitBox ?? undefined}
                  />
                </div>
              </div>
            )}

            <button
              onClick={() => navigate(1)}
              disabled={lightboxIndex >= lightboxTotal - 1}
              className="w-12 shrink-0 flex items-center justify-center text-zinc-400 hover:text-white hover:bg-white/5 disabled:opacity-20 disabled:hover:bg-transparent cursor-pointer z-10"
              title="下一项 (→)"
            >
              <ChevronRight className="w-6 h-6" />
            </button>
          </div>

          {/* Docked Video Playback Bar (below the VLC HWND so zero z-order conflict) */}
          {isVideo && (
            <div className="h-14 shrink-0 px-6 bg-[#0d0f14] border-t border-white/10 flex items-center gap-4">
              <button
                onClick={togglePlay}
                disabled={Boolean(vlcError)}
                className="w-8 h-8 rounded-full bg-white text-black flex items-center justify-center hover:bg-zinc-200 disabled:opacity-40 cursor-pointer"
                title={ended ? "重新播放" : vlcState?.isPlaying ? "暂停 (Space)" : "播放 (Space)"}
              >
                {ended ? (
                  <RotateCcw className="w-4 h-4" />
                ) : vlcState?.isPlaying ? (
                  <Pause className="w-4 h-4 fill-current" />
                ) : (
                  <Play className="w-4 h-4 fill-current ml-0.5" />
                )}
              </button>

              <span className="text-[11px] text-zinc-300 tabular-nums w-14 text-right">
                {formatDuration(positionMs)}
              </span>

              <input
                type="range"
                min={0}
                max={Math.max(1, durationMs)}
                step={100}
                value={Math.min(positionMs, Math.max(1, durationMs))}
                disabled={!durationMs || Boolean(vlcError)}
                onChange={(e) => {
                  const v = Number(e.target.value);
                  setScrubMs(v);
                  const now = Date.now();
                  if (now - lastSeekRef.current > 120) {
                    lastSeekRef.current = now;
                    api.vlcSeek(v).catch(() => {});
                  }
                }}
                onPointerUp={(e) => {
                  const v = Number((e.target as HTMLInputElement).value);
                  api.vlcSeek(v).catch(() => {});
                  setTimeout(() => setScrubMs(null), 300);
                }}
                onKeyUp={() => setScrubMs(null)}
                className="flex-1 accent-white cursor-pointer disabled:opacity-40"
              />

              <span className="text-[11px] text-zinc-400 tabular-nums w-14">
                {formatDuration(durationMs)}
              </span>

              <select
                value={vlcState?.rate ?? 1}
                onChange={(e) => api.vlcSetRate(Number(e.target.value))}
                className="bg-white/10 text-zinc-200 text-[11px] rounded-md px-2 py-1 border border-white/10 focus:outline-none cursor-pointer"
                title="播放速度"
              >
                {[0.5, 0.75, 1, 1.25, 1.5, 2].map((r) => (
                  <option key={r} value={r} className="bg-zinc-900">
                    {r.toFixed(r % 1 === 0 ? 1 : 2)}x
                  </option>
                ))}
              </select>

              <button
                onClick={() => api.vlcSetMuted(!vlcState?.muted)}
                className="p-1.5 text-zinc-300 hover:text-white cursor-pointer"
                title={vlcState?.muted ? "取消静音" : "静音"}
              >
                {vlcState?.muted ? <VolumeX className="w-4 h-4" /> : <Volume2 className="w-4 h-4" />}
              </button>
              <input
                type="range"
                min={0}
                max={120}
                value={vlcState?.volume ?? 80}
                onChange={(e) => {
                  const v = Number(e.target.value);
                  setVlcState((s) => (s ? { ...s, volume: v } : s));
                  api.vlcSetVolume(v);
                }}
                className="w-20 accent-white cursor-pointer"
                title="音量"
              />
            </div>
          )}
        </div>

        {/* Right Metadata & EXIF Inspector Drawer */}
        {showInspector && (
          <aside className="w-80 shrink-0 bg-[#111319] border-l border-white/10 overflow-y-auto p-4 space-y-5 text-zinc-200 select-text">
            <div className="flex items-center justify-between">
              <h3 className="text-[13px] font-semibold text-white">详细信息与元数据</h3>
              <button
                onClick={() => api.revealInExplorer(detail.path)}
                className="text-[11px] text-zinc-300 hover:text-white hover:underline flex items-center gap-1 cursor-pointer"
              >
                <FolderOpen className="w-3.5 h-3.5" />
                <span>打开位置</span>
              </button>
            </div>

            {/* Rating */}
            <div className="space-y-1.5">
              <div className="text-[11px] text-zinc-400">评分</div>
              <div className="flex items-center gap-1">
                {[1, 2, 3, 4, 5].map((s) => (
                  <button
                    key={s}
                    onClick={() => handleSetRating(s)}
                    className={`p-1 cursor-pointer ${
                      s <= detail.rating ? "text-amber-400" : "text-zinc-600 hover:text-zinc-400"
                    }`}
                  >
                    <Star className="w-4 h-4" fill={s <= detail.rating ? "currentColor" : "none"} />
                  </button>
                ))}
              </div>
            </div>

            {/* Capture date edit */}
            <div className="space-y-1.5">
              <div className="text-[11px] text-zinc-400">拍摄时间</div>
              <div className="flex gap-1.5">
                <input
                  type="datetime-local"
                  value={dateDraft}
                  onChange={(e) => setDateDraft(e.target.value)}
                  className="flex-1 bg-white/5 border border-white/10 rounded-lg px-2.5 py-1.5 text-[12px] text-zinc-100 focus:outline-none focus:border-white/30 [color-scheme:dark]"
                />
                <button
                  onClick={handleSaveDate}
                  className="px-2.5 py-1.5 rounded-lg bg-white/10 hover:bg-white/15 text-[11px] text-white cursor-pointer"
                >
                  保存
                </button>
              </div>
            </div>

            {/* Note */}
            <div className="space-y-1.5">
              <div className="text-[11px] text-zinc-400">备注</div>
              <textarea
                rows={3}
                value={noteDraft}
                onChange={(e) => setNoteDraft(e.target.value)}
                onBlur={handleSaveNote}
                placeholder="添加照片说明或回忆备注…"
                className="w-full bg-white/5 border border-white/10 rounded-lg p-2.5 text-[12px] text-zinc-100 placeholder:text-zinc-500 focus:outline-none focus:border-white/30 resize-none"
              />
            </div>

            {/* Tags (User + ML Plugin) */}
            <div className="space-y-2">
              <div className="text-[11px] text-zinc-400">标签与智能分类</div>
              <div className="flex flex-wrap gap-1.5">
                {detail.tags.length === 0 && (
                  <span className="text-[11px] text-zinc-500">暂无标签</span>
                )}
                {detail.tags.map((t) => (
                  <span
                    key={`${t.source}-${t.id}`}
                    className={`inline-flex items-center gap-1 px-2 py-0.5 rounded-md text-[11px] ${
                      t.source === "user"
                        ? "bg-white/10 text-zinc-100 border border-white/15"
                        : "bg-emerald-500/15 text-emerald-300 border border-emerald-500/25"
                    }`}
                  >
                    <span>{t.name}</span>
                    {t.source !== "user" && (
                      <span className="text-[9px] opacity-70">
                        {Math.round(t.confidence * 100)}%
                      </span>
                    )}
                    {t.source === "user" && (
                      <button
                        onClick={() => handleRemoveUserTag(t.name)}
                        className="hover:text-white cursor-pointer"
                      >
                        <X className="w-3 h-3" />
                      </button>
                    )}
                  </span>
                ))}
              </div>
              <div className="flex gap-1.5">
                <input
                  type="text"
                  value={tagInput}
                  onChange={(e) => setTagInput(e.target.value)}
                  onKeyDown={(e) => e.key === "Enter" && handleAddUserTag()}
                  placeholder="输入新标签后回车…"
                  className="flex-1 bg-white/5 border border-white/10 rounded-lg px-2.5 py-1.5 text-[12px] text-zinc-100 placeholder:text-zinc-500 focus:outline-none focus:border-white/30"
                />
                <button
                  onClick={handleAddUserTag}
                  className="px-2.5 py-1.5 rounded-lg bg-white/10 hover:bg-white/15 text-[11px] text-white cursor-pointer"
                >
                  添加
                </button>
              </div>
            </div>

            {/* EXIF Specs */}
            <div className="space-y-2 pt-2 border-t border-white/10 text-[12px]">
              <div className="text-[11px] text-zinc-400">拍摄参数</div>
              <div className="grid grid-cols-2 gap-2 text-[11px]">
                <div className="p-2 rounded-lg bg-white/5">
                  <div className="text-zinc-500">相机</div>
                  <div className="text-zinc-200 truncate">{detail.cameraModel || "-"}</div>
                </div>
                <div className="p-2 rounded-lg bg-white/5">
                  <div className="text-zinc-500">尺寸</div>
                  <div className="text-zinc-200 tabular-nums">
                    {detail.width} × {detail.height}
                  </div>
                </div>
                <div className="p-2 rounded-lg bg-white/5">
                  <div className="text-zinc-500">光圈 / 快门</div>
                  <div className="text-zinc-200 tabular-nums">
                    {detail.aperture || "-"} · {detail.shutterSpeed || "-"}
                  </div>
                </div>
                <div className="p-2 rounded-lg bg-white/5">
                  <div className="text-zinc-500">ISO / 焦距</div>
                  <div className="text-zinc-200 tabular-nums">
                    {detail.iso ? `ISO ${detail.iso}` : "-"} · {detail.focalLength || "-"}
                  </div>
                </div>
              </div>
              <div className="text-[10px] text-zinc-500 break-all pt-1">{detail.path}</div>
            </div>
          </aside>
        )}
      </div>
    </div>
  );
};
