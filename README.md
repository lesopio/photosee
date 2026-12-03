<div align="center">
  <img src="src/assets/app-icon.png" alt="PhotoSee Logo" width="88" height="88" />
  <h1>PhotoSee</h1>
  <p><strong>100% 纯离线 · 面向 20 万+ 照片与视频的 Windows 极速本地相册</strong></p>
  <p>
    Built with <strong>Tauri v2</strong> · <strong>Rust</strong> · <strong>SQLite WAL + FTS5</strong> · <strong>libVLC</strong> · <strong>ONNX CLIP</strong> · <strong>React 19</strong>
  </p>
</div>

---

## 界面预览

### 极简纯白时间轴（默认浅色）
![PhotoSee Light Timeline](docs/screenshots/timeline-light.png)

### 大图预览、缩放拖拽与 EXIF / AI 标签面板
![PhotoSee Lightbox & Inspector](docs/screenshots/lightbox-inspector.png)

### 深空纯黑主题 & 设置中心
| 深空纯黑时间轴 | 多主题配色与引擎设置 |
| :---: | :---: |
| ![Dark Timeline](docs/screenshots/timeline-dark.png) | ![Settings & Themes](docs/screenshots/settings-themes.png) |

---

## 核心特性

- **20 万+ 级秒开虚拟时间轴**：基于 SQLite WAL + 64MB 缓存 + 256MB mmap + 复合索引 + `@tanstack/react-virtual` 分页虚拟滚动，支持按时间 / 按文件大小排序，右侧可连续拖拽时间刻度轨道并实时预览定位。
- **原地索引 · 零文件复制**：直接扫描并监听本地目录（`notify` 实时增量同步），自动跳过 `node_modules`、`.venv` 等代码目录，并通过 MPEG-TS `0x47` 幻数校验区分 TypeScript `.ts` 代码与真实视频流。
- **极速缩略图与 RAW / HEIC 解码**：优先提取 RAW 内嵌 JPEG 预览图，辅以 Windows WIC 解码 HEIC / AVIF / TIFF，使用 SIMD (`fast_image_resize`) 生成分片 WebP 缓存。
- **内置 libVLC 硬件加速视频播放**：通过独立 UI 线程与 Owned Popup 宿主窗口承载 `libVLC`，无遮挡播放各类视频格式，并支持无头抽帧生成视频封面。
- **流畅看图与暗房编辑**：支持光标中心滚轮缩放（1×–8×）、放大拖拽平移、双击缩放、左右滑动切换；内置旋转、翻转、比例裁剪、亮度/对比度/饱和度/色温调节（另存副本或覆盖原图）。
- **离线 AI 语义分类插件系统**：支持通过 Stdio JSON-RPC 2.0 扩展本地分类器。附带纯 Rust (`ort`) 编写的 **CLIP-ViT-B/32 INT8 ONNX** 插件（[`crates/photosee-clip-plugin`](crates/photosee-clip-plugin)），全离线识别 32 类摄影场景与物体。
- **5 套精选主题与纯离线隐私**：提供极简纯白（默认）、翡翠清雾、绯红极简、深空纯黑、Catppuccin 5 套主题；CSP 网络隔离锁定，不发起任何联网请求。

---

## 项目架构

```text
photosee/
├── crates/
│   ├── photosee-core/         # SQLite WAL + FTS5 索引、流式扫描、缩略图缓存、RAW/WIC 解码、图像编辑、剪贴板
│   ├── photosee-vlc/          # 动态加载 libVLC FFI、独立消息泵播放窗口、无头视频抽帧
│   ├── photosee-plugin/       # 插件清单解析、内置元数据分类器、Stdio JSON-RPC 2.0 插件调度器
│   └── photosee-clip-plugin/  # 独立离线 ONNX CLIP-ViT-B/32 语义标签插件
├── src-tauri/                 # Tauri v2 主进程、异步 thumb:// / media:// 协议、托盘与单实例
└── src/                       # React 19 + TypeScript + Tailwind CSS v4 + Zustand 前端
```

---

## 本地开发与构建（Windows）

### 环境依赖
- **Node.js** >= 20 & **pnpm**
- **Rust** >= 1.85（`msvc` 工具链）

### 1. 安装前端依赖
```powershell
pnpm install
```

### 2. 准备内置 libVLC 运行库（可选，用于视频播放与视频封面抽帧）
将 Windows x64 版 VLC 3.0.x 运行库（含 `libvlc.dll`、`libvlccore.dll` 与 `plugins/`）放置到：
```text
src-tauri/resources/vlc/
```
> 若本地已安装 `C:\Program Files\VideoLAN\VLC`，开发模式下也会自动回退检测。

### 3. 启动开发或打包发布
```powershell
# 开发模式
pnpm tauri dev

# 类型检查
pnpm typecheck

# 仅编译 Release 可执行文件
pnpm tauri build --no-bundle

# 打包安装包
pnpm tauri build
```

---

## 测试

```powershell
# 核心库、插件系统与 20 万条 SQLite 基准测试
cargo test --workspace
```

---

## License

MIT
