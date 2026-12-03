pub mod classifier;
pub mod manifest;
pub mod runner;

pub use classifier::{ClassificationTag, ClassifierInput, ClassifierPlugin, SmartMetaClassifier};
pub use manifest::*;

use anyhow::{anyhow, Context, Result};
use photosee_core::thumbnail::{ThumbSize, ThumbnailService};
use photosee_core::{Database, MediaQuery};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

pub struct PluginManager {
    db: Database,
    thumbs: Arc<ThumbnailService>,
    plugins_dir: PathBuf,
    builtin_classifier: SmartMetaClassifier,
}

impl PluginManager {
    pub fn new<P: AsRef<Path>>(
        db: Database,
        thumbs: Arc<ThumbnailService>,
        plugins_dir: P,
    ) -> Result<Self> {
        std::fs::create_dir_all(plugins_dir.as_ref())?;
        let mgr = Self {
            db,
            thumbs,
            plugins_dir: plugins_dir.as_ref().to_path_buf(),
            builtin_classifier: SmartMetaClassifier,
        };
        mgr.ensure_builtins_registered()?;
        Ok(mgr)
    }

    fn ensure_builtins_registered(&self) -> Result<()> {
        let manifest = self.builtin_classifier.manifest();
        let manifest_json = serde_json::to_string(&manifest)?;
        let default_cfg = serde_json::to_string(&SmartMetaClassifier::default_config())?;
        self.db.upsert_installed_plugin(
            &manifest.id,
            &manifest_json,
            "builtin",
            true,
            &default_cfg,
        )?;
        Ok(())
    }

    pub fn list_installed(&self) -> Result<Vec<InstalledPluginInfo>> {
        let rows = self.db.list_installed_plugins_raw()?;
        let mut out = Vec::new();
        for (_, manifest_json, install_dir, enabled, config_json, installed_at, last_run_at) in rows
        {
            if let Ok(manifest) = serde_json::from_str::<PluginManifest>(&manifest_json) {
                let config = serde_json::from_str(&config_json).unwrap_or(serde_json::json!({}));
                let is_builtin = manifest.runtime == PluginRuntime::Builtin;
                out.push(InstalledPluginInfo {
                    manifest,
                    enabled,
                    is_builtin,
                    install_dir,
                    config,
                    installed_at,
                    last_run_at,
                });
            }
        }
        Ok(out)
    }

    /// Returns the offline marketplace catalog (installed + reserved ML ecosystem slots).
    pub fn list_marketplace_catalog(&self) -> Result<Vec<MarketplaceCatalogItem>> {
        let installed_ids: std::collections::HashSet<String> = self
            .list_installed()?
            .into_iter()
            .map(|p| p.manifest.id)
            .collect();

        let entries = vec![
            MarketplaceCatalogItem {
                id: SmartMetaClassifier::ID.to_string(),
                name: "智能元信息与色彩分类器".to_string(),
                version: "1.0.0".to_string(),
                author: "PhotoSee Built-in".to_string(),
                description: "基于 EXIF 光学参数、画幅比例、分辨率与色彩倾向的离线极速分类引擎。".to_string(),
                kind: PluginKind::Classifier,
                capabilities: vec!["classify_image".into(), "classify_raw".into(), "color_tone".into()],
                status: if installed_ids.contains(SmartMetaClassifier::ID) {
                    "installed".into()
                } else {
                    "offline-slot".into()
                },
                protocol_hint: "Built-in Rust Trait".into(),
            },
            MarketplaceCatalogItem {
                id: "ml.clip-semantic-tagger".to_string(),
                name: "CLIP 本地语义场景分类 (预留接口)".to_string(),
                version: "0.1.0-spec".to_string(),
                author: "Offline ML Slot".to_string(),
                description: "预留本地 ONNX / CLIP 视觉模型接入位，支持按人物、风景、宠物、美食、建筑等语义自动打标。请通过「导入本地插件包」安装兼容 Stdio JSON-RPC 2.0 协议的离线包。".to_string(),
                kind: PluginKind::Classifier,
                capabilities: vec!["classify_image".into(), "semantic_search".into()],
                status: if installed_ids.contains("ml.clip-semantic-tagger") {
                    "installed".into()
                } else {
                    "offline-slot".into()
                },
                protocol_hint: "Stdio JSON-RPC 2.0 (classify_batch)".into(),
            },
            MarketplaceCatalogItem {
                id: "ml.face-clustering".to_string(),
                name: "本地人脸聚类相册 (预留接口)".to_string(),
                version: "0.1.0-spec".to_string(),
                author: "Offline ML Slot".to_string(),
                description: "预留离线人脸检测与聚类插件位，完全在本地完成特征提取与人物相册归类。".to_string(),
                kind: PluginKind::Classifier,
                capabilities: vec!["face_detect".into(), "person_cluster".into()],
                status: if installed_ids.contains("ml.face-clustering") {
                    "installed".into()
                } else {
                    "offline-slot".into()
                },
                protocol_hint: "Stdio JSON-RPC 2.0 (classify_batch)".into(),
            },
            MarketplaceCatalogItem {
                id: "ml.local-ocr-indexer".to_string(),
                name: "图片文字 OCR 离线识别 (预留接口)".to_string(),
                version: "0.1.0-spec".to_string(),
                author: "Offline ML Slot".to_string(),
                description: "预留离线 OCR 文本提取插件位，自动识别截图与文档照片中的文字并写入本地全文搜索索引。".to_string(),
                kind: PluginKind::Classifier,
                capabilities: vec!["ocr_text".into()],
                status: if installed_ids.contains("ml.local-ocr-indexer") {
                    "installed".into()
                } else {
                    "offline-slot".into()
                },
                protocol_hint: "Stdio JSON-RPC 2.0 (classify_batch)".into(),
            },
        ];
        Ok(entries)
    }

    /// Install a local plugin from a `.zip` package or unzipped folder containing `plugin.json`.
    pub fn install_from_local_path<P: AsRef<Path>>(&self, source: P) -> Result<InstalledPluginInfo> {
        let src = source.as_ref();
        if !src.exists() {
            return Err(anyhow!("Plugin path does not exist: {}", src.display()));
        }

        let tmp_dir = self.plugins_dir.join(format!("_staging_{}", chrono::Utc::now().timestamp_millis()));
        std::fs::create_dir_all(&tmp_dir)?;

        let cleanup = || {
            let _ = std::fs::remove_dir_all(&tmp_dir);
        };

        let extract_res: Result<PluginManifest> = (|| {
            if src.is_file()
                && src
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("zip"))
                    .unwrap_or(false)
            {
                let file = File::open(src)?;
                let mut archive = zip::ZipArchive::new(file)?;
                for i in 0..archive.len() {
                    let mut entry = archive.by_index(i)?;
                    let Some(enclosed) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
                        continue;
                    };
                    let out_path = tmp_dir.join(enclosed);
                    if entry.is_dir() {
                        std::fs::create_dir_all(&out_path)?;
                    } else {
                        if let Some(p) = out_path.parent() {
                            std::fs::create_dir_all(p)?;
                        }
                        let mut out_file = File::create(&out_path)?;
                        std::io::copy(&mut entry, &mut out_file)?;
                    }
                }
            } else if src.is_dir() {
                copy_dir_recursive(src, &tmp_dir)?;
            } else {
                return Err(anyhow!("请选择 .zip 插件包或包含 plugin.json 的文件夹"));
            }

            let manifest_path = find_manifest(&tmp_dir)
                .ok_or_else(|| anyhow!("插件包中未找到有效的 plugin.json"))?;
            let manifest_root = manifest_path.parent().unwrap_or(&tmp_dir).to_path_buf();
            let raw = std::fs::read_to_string(&manifest_path)?;
            let manifest: PluginManifest =
                serde_json::from_str(&raw).context("plugin.json 格式解析失败")?;

            let safe_id = manifest.id.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_");
            let final_dir = self.plugins_dir.join(&safe_id);
            if final_dir.exists() {
                std::fs::remove_dir_all(&final_dir)?;
            }
            copy_dir_recursive(&manifest_root, &final_dir)?;

            // Build default config from schema
            let mut default_cfg = serde_json::Map::new();
            for field in &manifest.config_schema {
                default_cfg.insert(field.key.clone(), field.default_value.clone());
            }

            self.db.upsert_installed_plugin(
                &manifest.id,
                &serde_json::to_string(&manifest)?,
                &final_dir.to_string_lossy(),
                true,
                &serde_json::Value::Object(default_cfg).to_string(),
            )?;

            Ok(manifest)
        })();

        cleanup();
        let manifest = extract_res?;
        self.list_installed()?
            .into_iter()
            .find(|p| p.manifest.id == manifest.id)
            .ok_or_else(|| anyhow!("Installed plugin not found"))
    }

    pub fn set_enabled(&self, plugin_id: &str, enabled: bool) -> Result<()> {
        self.db.set_plugin_enabled(plugin_id, enabled)
    }

    pub fn update_config(&self, plugin_id: &str, config: &serde_json::Value) -> Result<()> {
        self.db
            .set_plugin_config(plugin_id, &serde_json::to_string(config)?)
    }

    pub fn uninstall(&self, plugin_id: &str) -> Result<()> {
        if plugin_id == SmartMetaClassifier::ID {
            return Err(anyhow!("内置示例插件不可卸载，可选择禁用"));
        }
        if let Some(dir) = self.db.remove_installed_plugin(plugin_id)? {
            let pb = PathBuf::from(dir);
            if pb.exists() && pb.starts_with(&self.plugins_dir) {
                let _ = std::fs::remove_dir_all(pb);
            }
        }
        Ok(())
    }

    /// Execute a classifier plugin over the library (or specific album) in batches and persist tags.
    pub fn run_classifier(
        &self,
        plugin_id: &str,
        album_id: Option<i64>,
        max_items: Option<i64>,
    ) -> Result<ClassificationRunResult> {
        let plugin = self
            .list_installed()?
            .into_iter()
            .find(|p| p.manifest.id == plugin_id)
            .ok_or_else(|| anyhow!("Plugin '{}' not found", plugin_id))?;

        if !plugin.enabled {
            return Err(anyhow!("插件 '{}' 当前已禁用，请先启用", plugin.manifest.name));
        }

        let t0 = Instant::now();
        let query = MediaQuery {
            album_id,
            ..Default::default()
        };
        let limit = max_items.unwrap_or(50_000);
        let batch_size = 500i64;
        let mut offset = 0i64;
        let mut processed = 0usize;
        let mut tagged = 0usize;
        let source_key = format!("plugin:{}", plugin.manifest.id);

        while offset < limit {
            let items = self.db.get_media_slice(&query, offset, batch_size)?;
            if items.is_empty() {
                break;
            }
            let inputs: Vec<ClassifierInput> = items
                .iter()
                .map(|m| {
                    let tp = self.thumbs.thumb_path(&m.thumb_hash, ThumbSize::Small);
                    let thumb_opt = if tp.exists() {
                        Some(tp.to_string_lossy().to_string())
                    } else {
                        None
                    };
                    ClassifierInput::from_media(m, thumb_opt)
                })
                .collect();

            let batch_results = match plugin.manifest.runtime {
                PluginRuntime::Builtin => self
                    .builtin_classifier
                    .classify_batch(&inputs, &plugin.config)?,
                PluginRuntime::StdioJsonRpc => runner::run_external_classifier(
                    &plugin.manifest,
                    Path::new(&plugin.install_dir),
                    &inputs,
                    &plugin.config,
                )?,
            };

            for (media_id, tags) in batch_results {
                processed += 1;
                if !tags.is_empty() {
                    tagged += 1;
                    let tuples: Vec<(String, String, f32)> = tags
                        .into_iter()
                        .map(|t| (t.name, t.category, t.confidence))
                        .collect();
                    self.db.set_plugin_tags(media_id, &source_key, &tuples)?;
                }
            }

            if (items.len() as i64) < batch_size {
                break;
            }
            offset += batch_size;
        }

        self.db.mark_plugin_run(plugin_id)?;
        Ok(ClassificationRunResult {
            plugin_id: plugin_id.to_string(),
            processed,
            tagged,
            duration_ms: t0.elapsed().as_millis() as u64,
        })
    }
}

fn find_manifest(dir: &Path) -> Option<PathBuf> {
    for entry in walkdir::WalkDir::new(dir).max_depth(3).into_iter().filter_map(|e| e.ok()) {
        if entry.file_type().is_file() && entry.file_name() == "plugin.json" {
            return Some(entry.into_path());
        }
    }
    None
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in walkdir::WalkDir::new(src).into_iter().filter_map(|e| e.ok()) {
        let rel = entry.path().strip_prefix(src)?;
        let target = dst.join(rel);
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&target)?;
        } else {
            if let Some(p) = target.parent() {
                std::fs::create_dir_all(p)?;
            }
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use photosee_core::db::NewMediaRecord;
    use photosee_core::MediaType;
    use tempfile::tempdir;

    #[test]
    fn builtin_classifier_end_to_end() {
        let dir = tempdir().unwrap();
        let db = Database::open(dir.path().join("p.db")).unwrap();
        let thumbs = Arc::new(ThumbnailService::new(dir.path().join("thumbs"), None).unwrap());
        let mgr = PluginManager::new(db.clone(), thumbs, dir.path().join("plugins")).unwrap();

        let folder = db.add_watched_folder("G:\\Test").unwrap();
        db.upsert_media_batch(&[
            NewMediaRecord {
                folder_id: folder.id,
                path: "G:\\Test\\night.arw".into(),
                filename: "night.arw".into(),
                ext: "arw".into(),
                media_type: MediaType::Raw,
                file_size: 30_000_000,
                mtime: 1_700_000_000,
                taken_at: 1_700_000_000,
                width: 6000,
                height: 4000,
                duration_ms: 0,
                orientation: 1,
                camera_make: Some("Sony".into()),
                camera_model: Some("ILCE-7M4".into()),
                iso: Some(3200),
                aperture: Some("f/1.8".into()),
                shutter_speed: Some("1/60s".into()),
                focal_length: Some("35mm".into()),
                thumb_hash: "aabbccdd00112233".into(),
            },
            NewMediaRecord {
                folder_id: folder.id,
                path: "G:\\Test\\clip.mp4".into(),
                filename: "clip.mp4".into(),
                ext: "mp4".into(),
                media_type: MediaType::Video,
                file_size: 50_000_000,
                mtime: 1_700_000_100,
                taken_at: 1_700_000_100,
                width: 3840,
                height: 2160,
                duration_ms: 15000,
                orientation: 1,
                camera_make: None,
                camera_model: None,
                iso: None,
                aperture: None,
                shutter_speed: None,
                focal_length: None,
                thumb_hash: "11223344aabbccdd".into(),
            },
        ])
        .unwrap();

        let res = mgr.run_classifier(SmartMetaClassifier::ID, None, None).unwrap();
        assert_eq!(res.processed, 2);
        assert_eq!(res.tagged, 2);

        let cats = db.list_categories().unwrap();
        let names: Vec<String> = cats.into_iter().map(|c| c.name).collect();
        assert!(names.contains(&"专业 RAW".to_string()));
        assert!(names.contains(&"夜景暗光".to_string()));
        assert!(names.contains(&"动态影像".to_string()));
    }
}
