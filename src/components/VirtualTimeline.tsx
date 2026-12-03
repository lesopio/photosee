import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { useShallow } from "zustand/react/shallow";
import {
  Search,
  SlidersHorizontal,
  ArrowUpDown,
  Heart,
  Play,
  Check,
  Copy,
  FolderPlus,
  Trash2,
  X,
  Image as ImageIcon,
  ArrowUp,
} from "lucide-react";
import {
  api,
  formatBytes,
  formatDateHeading,
  formatDuration,
  MediaItem,
  MediaQuery,
  thumbUrl,
  TimelineBucket,
} from "../lib/api";
import { useAppStore } from "../stores/appStore";

type VirtualRow =
  | { type: "header"; date: string; yearMonth: string; count: number; startIndex: number }
  | { type: "items"; startIndex: number; count: number; date: string };

const PAGE_SIZE = 180;

export const VirtualTimeline: React.FC<{ headerSlot?: React.ReactNode }> = ({ headerSlot }) => {
  const {
    query,
    setQuery,
    activeTitle,
    tileSize,
    setTileSize,
    libraryVersion,
    selectedIds,
    toggleSelect,
    addToSelection,
    clearSelection,
    openLightbox,
    openDeleteModal,
    openAddToAlbumModal,
    pushToast,
    bumpLibraryVersion,
    lightboxOpen,
  } = useAppStore(
    useShallow((s) => ({
      query: s.query,
      setQuery: s.setQuery,
      activeTitle: s.activeTitle,
      tileSize: s.tileSize,
      setTileSize: s.setTileSize,
      libraryVersion: s.libraryVersion,
      selectedIds: s.selectedIds,
      toggleSelect: s.toggleSelect,
      addToSelection: s.addToSelection,
      clearSelection: s.clearSelection,
      openLightbox: s.openLightbox,
      openDeleteModal: s.openDeleteModal,
      openAddToAlbumModal: s.openAddToAlbumModal,
      pushToast: s.pushToast,
      bumpLibraryVersion: s.bumpLibraryVersion,
      lightboxOpen: s.lightboxItem !== null,
    }))
  );

  const [buckets, setBuckets] = useState<TimelineBucket[]>([]);
  const [totalItems, setTotalItems] = useState(0);
  const [loadingBuckets, setLoadingBuckets] = useState(true);
  const [containerWidth, setContainerWidth] = useState(1000);
  const [searchInput, setSearchInput] = useState(query.search ?? "");
  const [scrollRatio, setScrollRatio] = useState(0);
  const [activeLabel, setActiveLabel] = useState("");
  const [hoverScrub, setHoverScrub] = useState<{
    yPct: number;
    label: string;
    itemIndex: number;
  } | null>(null);
  const [isDraggingRail, setIsDraggingRail] = useState(false);
  const [, setCacheTick] = useState(0);

  const scrollRef = useRef<HTMLDivElement>(null);
  const railRef = useRef<HTMLDivElement>(null);
  const pageCacheRef = useRef<Map<number, MediaItem[]>>(new Map());
  const inflightPagesRef = useRef<Set<number>>(new Set());
  const stalePagesRef = useRef<Set<number>>(new Set());
  const lastQueryRef = useRef<MediaQuery | null>(null);
  const lastClickedIndexRef = useRef<number | null>(null);
  const queryRef = useRef<MediaQuery>(query);
  queryRef.current = query;

  const isSizeSort = query.sortBy === "size";

  // Debounce search input -> query.search
  useEffect(() => {
    const t = setTimeout(() => {
      if ((query.search ?? "") !== searchInput) {
        setQuery({ search: searchInput });
      }
    }, 220);
    return () => clearTimeout(t);
  }, [searchInput]);

  // Measure viewport width
  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    const ro = new ResizeObserver((entries) => {
      for (const entry of entries) {
        if (entry.contentRect.width > 0) {
          setContainerWidth(entry.contentRect.width);
        }
      }
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // Load timeline buckets whenever query or libraryVersion changes.
  // Query change => hard reset (clear cache, scroll to top).
  // Library change (indexing / edits) => soft refresh: keep showing cached thumbnails and
  // scroll position, mark pages stale so they are refetched in place (no flicker).
  useEffect(() => {
    let cancelled = false;
    const queryChanged = lastQueryRef.current !== query;
    lastQueryRef.current = query;
    if (queryChanged) {
      setLoadingBuckets(true);
      pageCacheRef.current.clear();
      stalePagesRef.current.clear();
      lastClickedIndexRef.current = null;
      scrollRef.current?.scrollTo({ top: 0 });
    } else {
      stalePagesRef.current = new Set(pageCacheRef.current.keys());
    }
    inflightPagesRef.current.clear();

    api
      .getTimelineBuckets(query)
      .then((res) => {
        if (cancelled) return;
        setBuckets(res);
        const total = res.reduce((acc, b) => acc + b.count, 0);
        setTotalItems(total);
        if (queryChanged && res.length > 0) setActiveLabel(res[0].yearMonth);
        setLoadingBuckets(false);
        setCacheTick((t) => t + 1);
      })
      .catch(() => {
        if (!cancelled) setLoadingBuckets(false);
      });

    return () => {
      cancelled = true;
    };
  }, [query, libraryVersion]);

  const gap = 8;
  const horizontalPadding = 84; // left 20px + right scrubber rail 64px
  const cols = Math.max(2, Math.floor((containerWidth - horizontalPadding) / (tileSize + gap)));
  const exactCellSize = Math.floor((containerWidth - horizontalPadding - gap * (cols - 1)) / cols);

  const rows: VirtualRow[] = useMemo(() => {
    const out: VirtualRow[] = [];
    for (const b of buckets) {
      out.push({
        type: "header",
        date: b.date,
        yearMonth: b.yearMonth,
        count: b.count,
        startIndex: b.startIndex,
      });
      let offset = b.startIndex;
      let rem = b.count;
      while (rem > 0) {
        const take = Math.min(cols, rem);
        out.push({ type: "items", startIndex: offset, count: take, date: b.date });
        offset += take;
        rem -= take;
      }
    }
    return out;
  }, [buckets, cols]);

  // Major landmarks (Years in time mode, Size tiers in size mode) positioned proportionally along the rail
  const railLandmarks = useMemo(() => {
    if (rows.length === 0) return [];
    const seen = new Set<string>();
    const out: { label: string; pct: number; rowIndex: number }[] = [];
    const denom = Math.max(1, rows.length - 1);
    rows.forEach((r, idx) => {
      if (r.type !== "header") return;
      const key = isSizeSort ? r.yearMonth : r.yearMonth.slice(0, 4);
      if (!seen.has(key)) {
        seen.add(key);
        out.push({ label: key, pct: (idx / denom) * 100, rowIndex: idx });
      }
    });
    // Ensure landmarks don't visually collide (minimum 7% vertical spacing)
    const spaced: typeof out = [];
    for (const lm of out) {
      if (spaced.length === 0 || lm.pct - spaced[spaced.length - 1].pct >= 7.5) {
        spaced.push(lm);
      }
    }
    return spaced;
  }, [rows, isSizeSort]);

  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: (i) => (rows[i]?.type === "header" ? 44 : exactCellSize + gap),
    overscan: 6,
  });

  // Ensure pages for visible items are fetched
  const ensurePage = useCallback((pageIdx: number) => {
    if (
      (pageCacheRef.current.has(pageIdx) && !stalePagesRef.current.has(pageIdx)) ||
      inflightPagesRef.current.has(pageIdx)
    )
      return;
    inflightPagesRef.current.add(pageIdx);
    const activeQ = queryRef.current;
    api
      .getMediaSlice(activeQ, pageIdx * PAGE_SIZE, PAGE_SIZE)
      .then((slice) => {
        if (queryRef.current !== activeQ) return;
        stalePagesRef.current.delete(pageIdx);
        pageCacheRef.current.delete(pageIdx);
        pageCacheRef.current.set(pageIdx, slice);
        if (pageCacheRef.current.size > 50) {
          const oldestKey = pageCacheRef.current.keys().next().value;
          if (oldestKey !== undefined) pageCacheRef.current.delete(oldestKey);
        }
        setCacheTick((t) => t + 1);
      })
      .finally(() => {
        inflightPagesRef.current.delete(pageIdx);
      });
  }, []);

  const virtualItems = virtualizer.getVirtualItems();

  useEffect(() => {
    if (virtualItems.length === 0) return;
    const pagesNeeded = new Set<number>();
    for (const vi of virtualItems) {
      const row = rows[vi.index];
      if (!row) continue;
      if (row.type === "items") {
        const pStart = Math.floor(row.startIndex / PAGE_SIZE);
        const pEnd = Math.floor((row.startIndex + row.count - 1) / PAGE_SIZE);
        pagesNeeded.add(pStart);
        pagesNeeded.add(pEnd);
        pagesNeeded.add(pEnd + 1);
      }
    }
    pagesNeeded.forEach((p) => {
      if (p * PAGE_SIZE < totalItems) ensurePage(p);
    });

    const firstRow = rows[virtualItems[0].index];
    if (firstRow) {
      const lbl =
        firstRow.type === "header"
          ? firstRow.yearMonth
          : isSizeSort
          ? firstRow.date.split(" ")[0]
          : firstRow.date.slice(0, 7);
      if (lbl && lbl !== activeLabel) setActiveLabel(lbl);
    }

    const denom = Math.max(1, rows.length - 1);
    setScrollRatio(virtualItems[0].index / denom);
  }, [virtualItems, rows, totalItems, ensurePage, isSizeSort]);

  const scrubFromClientY = useCallback(
    (clientY: number, commitScroll: boolean) => {
      const rail = railRef.current;
      if (!rail || rows.length === 0) return;
      const rect = rail.getBoundingClientRect();
      const ratio = Math.max(0, Math.min(1, (clientY - rect.top) / Math.max(1, rect.height)));
      const targetRowIdx = Math.min(rows.length - 1, Math.round(ratio * (rows.length - 1)));
      const row = rows[targetRowIdx];
      if (!row) return;
      const label =
        row.type === "header"
          ? isSizeSort
            ? row.date
            : row.yearMonth
          : isSizeSort
          ? row.date
          : row.date.slice(0, 7);
      setHoverScrub({
        yPct: ratio * 100,
        label,
        itemIndex: row.startIndex + 1,
      });
      if (commitScroll) {
        virtualizer.scrollToIndex(targetRowIdx, { align: "start" });
      }
    },
    [rows, isSizeSort, virtualizer]
  );

  const getItemAt = (globalIndex: number): MediaItem | undefined => {
    const p = Math.floor(globalIndex / PAGE_SIZE);
    const arr = pageCacheRef.current.get(p);
    return arr?.[globalIndex - p * PAGE_SIZE];
  };

  const handleBatchCopy = async () => {
    const ids = Array.from(selectedIds);
    if (ids.length === 0) return;
    try {
      await api.copyMediaClipboard(ids);
      pushToast(`已复制 ${ids.length} 项到剪贴板`, "success");
    } catch (e) {
      pushToast(`复制失败：${String(e)}`, "error");
    }
  };

  const handleQuickFav = async (e: React.MouseEvent, item: MediaItem) => {
    e.stopPropagation();
    try {
      await api.updateMediaMetadata(item.id, { isFavorite: !item.isFavorite });
      bumpLibraryVersion();
    } catch (err) {
      pushToast(`操作失败：${String(err)}`, "error");
    }
  };

  /** Click on a tile: Ctrl = toggle, Shift = range select, otherwise open (or toggle in selection mode). */
  const handleTileClick = (e: React.MouseEvent, item: MediaItem, gIdx: number) => {
    if (e.shiftKey && lastClickedIndexRef.current !== null) {
      const a = Math.min(lastClickedIndexRef.current, gIdx);
      const b = Math.max(lastClickedIndexRef.current, gIdx);
      const ids: number[] = [];
      for (let i = a; i <= b; i++) {
        const it = getItemAt(i);
        if (it) ids.push(it.id);
      }
      addToSelection(ids);
      return;
    }
    lastClickedIndexRef.current = gIdx;
    if (e.ctrlKey || e.metaKey || selectedIds.size > 0) {
      toggleSelect(item.id);
    } else {
      openLightbox(item, gIdx, totalItems);
    }
  };

  // Esc clears selection (only when the lightbox is not open)
  useEffect(() => {
    if (selectedIds.size === 0 || lightboxOpen) return;
    const onKey = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA") return;
      if (e.key === "Escape") clearSelection();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [selectedIds.size, lightboxOpen, clearSelection]);

  return (
    <div className="flex-1 flex flex-col h-full min-w-0 bg-surface-0 gallery-ambient relative">
      {/* Top Toolbar (clean, theme switcher moved to Settings) */}
      <header className="h-15 shrink-0 px-6 border-b border-border-subtle bg-surface-1/80 backdrop-blur-xl flex items-center justify-between gap-4">
        <div className="flex items-center gap-3 min-w-0">
          <h1 className="text-[16px] font-semibold tracking-tight text-ink-primary truncate">
            {activeTitle}
          </h1>
          <span className="px-2 py-0.5 rounded-full bg-surface-2 border border-border-subtle text-[11px] text-ink-secondary tabular-nums shrink-0">
            {totalItems.toLocaleString()} 项
          </span>
          {headerSlot}
        </div>

        <div className="flex items-center gap-2">
          {/* Search box */}
          <div className="relative w-52">
            <Search className="w-3.5 h-3.5 text-ink-muted absolute left-3 top-1/2 -translate-y-1/2" />
            <input
              type="text"
              value={searchInput}
              onChange={(e) => setSearchInput(e.target.value)}
              placeholder="搜索文件名、标签、相机…"
              className="w-full h-8 pl-8 pr-7 rounded-lg bg-surface-2 border border-border-subtle text-[12px] text-ink-primary placeholder:text-ink-muted focus:outline-none focus:border-accent"
            />
            {searchInput && (
              <button
                onClick={() => setSearchInput("")}
                className="absolute right-2 top-1/2 -translate-y-1/2 text-ink-muted hover:text-ink-primary cursor-pointer"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            )}
          </div>

          {/* Media type filter pills */}
          <div className="flex items-center bg-surface-2 rounded-lg p-0.5 border border-border-subtle text-[11px]">
            {[
              { id: "all", label: "全部" },
              { id: "image", label: "照片" },
              { id: "video", label: "视频" },
              { id: "raw", label: "RAW" },
            ].map((t) => (
              <button
                key={t.id}
                onClick={() => setQuery({ mediaType: t.id })}
                className={`px-2.5 py-1 rounded-md transition-colors cursor-pointer ${
                  (query.mediaType ?? "all") === t.id
                    ? "bg-surface-1 text-ink-primary font-medium shadow-xs"
                    : "text-ink-secondary hover:text-ink-primary"
                }`}
              >
                {t.label}
              </button>
            ))}
          </div>

          {/* Sort By: Time vs File Size */}
          <div className="flex items-center bg-surface-2 rounded-lg p-0.5 border border-border-subtle text-[11px]">
            <button
              onClick={() => setQuery({ sortBy: "time" })}
              className={`px-2.5 py-1 rounded-md transition-colors cursor-pointer ${
                !isSizeSort
                  ? "bg-surface-1 text-ink-primary font-medium shadow-xs"
                  : "text-ink-secondary hover:text-ink-primary"
              }`}
            >
              按时间
            </button>
            <button
              onClick={() => setQuery({ sortBy: "size" })}
              className={`px-2.5 py-1 rounded-md transition-colors cursor-pointer ${
                isSizeSort
                  ? "bg-surface-1 text-ink-primary font-medium shadow-xs"
                  : "text-ink-secondary hover:text-ink-primary"
              }`}
            >
              按大小
            </button>
          </div>

          {/* Sort direction */}
          <button
            onClick={() => setQuery({ sortAsc: !query.sortAsc })}
            className="h-8 px-2.5 rounded-lg bg-surface-2 border border-border-subtle text-[11px] text-ink-secondary hover:text-ink-primary flex items-center gap-1.5 cursor-pointer"
            title="切换升序/降序"
          >
            <ArrowUpDown className="w-3.5 h-3.5" />
            <span>
              {isSizeSort
                ? query.sortAsc
                  ? "从小到大"
                  : "从大到小"
                : query.sortAsc
                ? "从旧到新"
                : "从新到旧"}
            </span>
          </button>

          {/* Grid density slider */}
          <div className="hidden xl:flex items-center gap-1.5 px-2.5 h-8 rounded-lg bg-surface-2 border border-border-subtle">
            <SlidersHorizontal className="w-3.5 h-3.5 text-ink-muted" />
            <input
              type="range"
              min={110}
              max={260}
              step={10}
              value={tileSize}
              onChange={(e) => setTileSize(Number(e.target.value))}
              className="w-20 accent-accent cursor-pointer"
              title="调整缩略图密度"
            />
          </div>
        </div>
      </header>

      {/* Main Virtualized Scroll Area */}
      <div className="flex-1 relative min-h-0">
        {loadingBuckets && buckets.length === 0 ? (
          <div className="absolute inset-0 z-[1] flex items-center justify-center text-ink-muted text-sm">
            正在加载时间轴…
          </div>
        ) : !loadingBuckets && totalItems === 0 ? (
          <div className="absolute inset-0 z-[1] flex flex-col items-center justify-center gap-3 text-center px-6">
            <div className="w-14 h-14 rounded-2xl bg-surface-2 border border-border-subtle flex items-center justify-center text-ink-muted">
              <ImageIcon className="w-7 h-7" />
            </div>
            <div className="text-[15px] font-medium text-ink-primary">暂无照片或视频</div>
            <div className="text-[12px] text-ink-muted max-w-sm">
              {query.search
                ? "没有匹配的结果，试试其他关键词或清除筛选条件。"
                : "点击左侧「导入文件夹」选择本地照片目录，PhotoSee 将在不复制原文件的情况下极速建立 20 万+ 级离线索引。"}
            </div>
          </div>
        ) : null}
        {/* Scroll container is ALWAYS mounted so width measurement, scroll position and
            the virtualizer survive background library refreshes */}
        <div ref={scrollRef} className="h-full w-full overflow-y-auto pl-5 pr-16">
            <div
              style={{
                height: `${virtualizer.getTotalSize()}px`,
                width: "100%",
                position: "relative",
              }}
            >
              {virtualItems.map((vi) => {
                const row = rows[vi.index];
                if (!row) return null;

                if (row.type === "header") {
                  return (
                    <div
                      key={vi.key}
                      style={{
                        position: "absolute",
                        top: 0,
                        left: 0,
                        width: "100%",
                        height: `${vi.size}px`,
                        transform: `translateY(${vi.start}px)`,
                      }}
                      className="flex items-end pb-2.5 gap-2.5"
                    >
                      <span className="text-[13px] font-semibold text-ink-primary tracking-tight">
                        {isSizeSort ? row.date : formatDateHeading(row.date)}
                      </span>
                      <span className="text-[11px] text-ink-muted tabular-nums">
                        {row.count.toLocaleString()} 项
                      </span>
                      <span className="flex-1 h-px bg-border-subtle mb-1.5" />
                    </div>
                  );
                }

                return (
                  <div
                    key={vi.key}
                    style={{
                      position: "absolute",
                      top: 0,
                      left: 0,
                      width: "100%",
                      height: `${vi.size}px`,
                      transform: `translateY(${vi.start}px)`,
                      display: "grid",
                      gridTemplateColumns: `repeat(${cols}, ${exactCellSize}px)`,
                      gap: `${gap}px`,
                    }}
                  >
                    {Array.from({ length: row.count }).map((_, colIdx) => {
                      const gIdx = row.startIndex + colIdx;
                      const item = getItemAt(gIdx);
                      if (!item) {
                        return (
                          <div
                            key={gIdx}
                            style={{ width: exactCellSize, height: exactCellSize }}
                            className="rounded-xl bg-surface-2 animate-pulse"
                          />
                        );
                      }

                      const selected = selectedIds.has(item.id);
                      return (
                        <div
                          key={item.id}
                          style={{ width: exactCellSize, height: exactCellSize }}
                          onClick={(e) => handleTileClick(e, item, gIdx)}
                          className={`group relative rounded-xl overflow-hidden bg-surface-2 cursor-pointer ring-1 transition-all duration-200 ${
                            selected
                              ? "ring-2 ring-accent scale-[0.96] shadow-md"
                              : "ring-border-subtle hover:ring-border-strong hover:shadow-lg"
                          }`}
                        >
                          <img
                            src={thumbUrl(item.id, "sm", item.thumbHash)}
                            alt={item.filename}
                            loading="lazy"
                            decoding="async"
                            draggable={false}
                            className="w-full h-full object-cover transition-transform duration-300 ease-out group-hover:scale-[1.04]"
                          />

                          {/* Subtle hover scrim */}
                          <div className="pointer-events-none absolute inset-x-0 bottom-0 h-12 bg-gradient-to-t from-black/55 via-black/15 to-transparent opacity-0 group-hover:opacity-100 transition-opacity duration-200" />

                          {/* Top-left selection checkbox */}
                          <button
                            onClick={(e) => {
                              e.stopPropagation();
                              toggleSelect(item.id);
                            }}
                            className={`absolute top-2 left-2 w-5 h-5 rounded-full flex items-center justify-center transition-opacity cursor-pointer ${
                              selected
                                ? "bg-accent text-accent-fg opacity-100"
                                : "bg-black/45 text-white/80 opacity-0 group-hover:opacity-100 border border-white/30"
                            }`}
                          >
                            <Check className="w-3 h-3" />
                          </button>

                          {/* Top-right favorite button */}
                          <button
                            onClick={(e) => handleQuickFav(e, item)}
                            className={`absolute top-2 right-2 p-1 rounded-full transition-opacity cursor-pointer ${
                              item.isFavorite
                                ? "bg-black/40 text-rose-400 opacity-100"
                                : "bg-black/40 text-white/80 opacity-0 group-hover:opacity-100"
                            }`}
                          >
                            <Heart
                              className="w-3.5 h-3.5"
                              fill={item.isFavorite ? "currentColor" : "none"}
                            />
                          </button>

                          {/* Bottom badges (Size in size mode / Video duration / RAW) */}
                          {isSizeSort && (
                            <div className="absolute bottom-2 left-2 px-1.5 py-0.5 rounded-md bg-black/70 backdrop-blur-md text-white text-[10px] font-medium tabular-nums">
                              {formatBytes(item.fileSize)}
                            </div>
                          )}
                          {item.mediaType === "video" && (
                            <div className="absolute bottom-2 right-2 px-2 py-0.5 rounded-full bg-black/70 backdrop-blur-md text-white text-[10px] font-medium flex items-center gap-1 tabular-nums border border-white/10">
                              <Play className="w-2.5 h-2.5 fill-current" />
                              <span>
                                {item.durationMs > 0 ? formatDuration(item.durationMs) : "视频"}
                              </span>
                            </div>
                          )}
                          {!isSizeSort && item.mediaType === "raw" && (
                            <div className="absolute bottom-2 left-2 px-1.5 py-0.5 rounded-md bg-black/70 backdrop-blur-md text-warm text-[10px] font-semibold tracking-wider uppercase border border-warm/30">
                              RAW
                            </div>
                          )}
                        </div>
                      );
                    })}
                  </div>
                );
              })}
            </div>
          </div>

        {/* Powerful Right-Side Interactive Drag-to-Scrub Timeline Rail */}
        {rows.length > 5 && (
          <div
            ref={railRef}
            onWheel={(e) => {
              // Rail sits on top of the scroll area: forward wheel so scrolling never "dies" here
              scrollRef.current?.scrollBy({ top: e.deltaY });
            }}
            onPointerDown={(e) => {
              if (e.button !== 0) return;
              e.currentTarget.setPointerCapture(e.pointerId);
              setIsDraggingRail(true);
              scrubFromClientY(e.clientY, true);
            }}
            onPointerMove={(e) => {
              scrubFromClientY(e.clientY, isDraggingRail);
            }}
            onPointerUp={(e) => {
              if (isDraggingRail) {
                try {
                  e.currentTarget.releasePointerCapture(e.pointerId);
                } catch {}
                setIsDraggingRail(false);
              }
            }}
            onPointerCancel={() => {
              setIsDraggingRail(false);
              setHoverScrub(null);
            }}
            onLostPointerCapture={() => {
              setIsDraggingRail(false);
              setHoverScrub(null);
            }}
            onPointerLeave={() => {
              if (!isDraggingRail) setHoverScrub(null);
            }}
            className="absolute right-1.5 top-3 bottom-3 w-12 z-10 select-none cursor-ns-resize flex flex-col items-end"
          >
            {/* Subtle vertical track line */}
            <div className="absolute right-2 top-1 bottom-1 w-[3px] rounded-full bg-border-subtle" />

            {/* Current viewport thumb indicator */}
            <div
              style={{ top: `${Math.max(1, Math.min(97, scrollRatio * 100))}%` }}
              className="absolute right-1 -translate-y-1/2 w-2.5 h-5 rounded-full bg-accent shadow-sm transition-[top] duration-75 pointer-events-none"
            />

            {/* Proportional Year / Size Landmarks */}
            {railLandmarks.map((lm) => (
              <div
                key={`${lm.label}-${lm.rowIndex}`}
                style={{ top: `${Math.max(2, Math.min(96, lm.pct))}%` }}
                className="absolute right-4 -translate-y-1/2 flex items-center gap-1 pointer-events-none"
              >
                <span className="text-[10px] font-medium tabular-nums text-ink-muted bg-surface-0/85 px-1 rounded">
                  {lm.label}
                </span>
                <span className="w-1.5 h-px bg-border-strong" />
              </div>
            ))}

            {/* Hover / Drag Floating Live Preview Capsule */}
            {hoverScrub && (
              <div
                style={{ top: `${Math.max(4, Math.min(94, hoverScrub.yPct))}%` }}
                className="absolute right-14 -translate-y-1/2 px-3 py-1.5 rounded-xl bg-accent text-accent-fg shadow-xl whitespace-nowrap pointer-events-none flex items-center gap-2 text-[12px] font-semibold"
              >
                <span>{hoverScrub.label}</span>
                <span className="text-[10px] opacity-80 tabular-nums">
                  #{hoverScrub.itemIndex.toLocaleString()} / {totalItems.toLocaleString()}
                </span>
              </div>
            )}
          </div>
        )}

        {/* Quick Scroll-to-Top Floating Button */}
        {scrollRatio > 0.08 && selectedIds.size === 0 && (
          <button
            onClick={() => virtualizer.scrollToIndex(0, { align: "start" })}
            title="回到顶部"
            className="absolute bottom-5 right-16 z-20 flex items-center gap-1.5 px-3 py-2 rounded-full bg-surface-1/95 backdrop-blur-md border border-border-strong shadow-lg text-[11px] font-medium text-ink-primary hover:bg-surface-2 cursor-pointer"
          >
            <ArrowUp className="w-3.5 h-3.5" />
            <span className="tabular-nums">{activeLabel}</span>
          </button>
        )}
      </div>

      {/* Floating Multi-Selection Action Bar */}
      {selectedIds.size > 0 && (
        <div className="absolute bottom-5 left-1/2 -translate-x-1/2 z-20 flex items-center gap-2 px-4 py-2.5 rounded-2xl bg-surface-1/95 backdrop-blur-xl border border-border-strong shadow-2xl">
          <span className="text-[12px] font-medium text-ink-primary pr-2 border-r border-border-subtle tabular-nums">
            已选 {selectedIds.size} 项
          </span>
          <button
            onClick={handleBatchCopy}
            className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg hover:bg-surface-2 text-[12px] text-ink-primary cursor-pointer"
          >
            <Copy className="w-3.5 h-3.5" />
            <span>复制</span>
          </button>
          <button
            onClick={() => openAddToAlbumModal(Array.from(selectedIds))}
            className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg hover:bg-surface-2 text-[12px] text-ink-primary cursor-pointer"
          >
            <FolderPlus className="w-3.5 h-3.5" />
            <span>加入相册</span>
          </button>
          <button
            onClick={() => openDeleteModal(Array.from(selectedIds))}
            className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg hover:bg-rose-500/15 text-[12px] text-rose-500 cursor-pointer"
          >
            <Trash2 className="w-3.5 h-3.5" />
            <span>删除</span>
          </button>
          <button
            onClick={clearSelection}
            className="p-1.5 rounded-lg hover:bg-surface-2 text-ink-muted hover:text-ink-primary cursor-pointer"
            title="取消选择"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      )}
    </div>
  );
};
