use crate::manifest::{ConfigField, PluginKind, PluginManifest, PluginRuntime};
use image::GenericImageView;
use photosee_core::{MediaItem, MediaType};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassifierInput {
    pub id: i64,
    pub path: String,
    pub thumb_path: Option<String>,
    pub media_type: String,
    pub width: i32,
    pub height: i32,
    pub duration_ms: i64,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
    pub iso: Option<i32>,
    pub aperture: Option<String>,
    pub focal_length: Option<String>,
}

impl ClassifierInput {
    pub fn from_media(item: &MediaItem, thumb_path: Option<String>) -> Self {
        Self {
            id: item.id,
            path: item.path.clone(),
            thumb_path,
            media_type: item.media_type.as_str().to_string(),
            width: item.width,
            height: item.height,
            duration_ms: item.duration_ms,
            camera_make: item.camera_make.clone(),
            camera_model: item.camera_model.clone(),
            iso: item.iso,
            aperture: item.aperture.clone(),
            focal_length: item.focal_length.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassificationTag {
    pub name: String,
    pub category: String,
    pub confidence: f32,
}

pub trait ClassifierPlugin: Send + Sync {
    fn manifest(&self) -> PluginManifest;
    fn classify_batch(
        &self,
        inputs: &[ClassifierInput],
        config: &serde_json::Value,
    ) -> anyhow::Result<Vec<(i64, Vec<ClassificationTag>)>>;
}

/// Built-in sample offline classifier plugin (`builtin.smart-meta-classifier`)
/// Demonstrates the full ML plugin lifecycle using EXIF, resolution, aspect ratio, and color analysis.
pub struct SmartMetaClassifier;

impl SmartMetaClassifier {
    pub const ID: &'static str = "builtin.smart-meta-classifier";

    pub fn default_config() -> serde_json::Value {
        serde_json::json!({
            "minConfidence": 0.65,
            "enableColorTone": true,
            "enableExifScene": true
        })
    }
}

impl ClassifierPlugin for SmartMetaClassifier {
    fn manifest(&self) -> PluginManifest {
        PluginManifest {
            id: Self::ID.to_string(),
            name: "智能元信息与色彩分类器".to_string(),
            version: "1.0.0".to_string(),
            author: "PhotoSee Built-in".to_string(),
            description: "内置离线示例分类插件：基于 EXIF 光学参数、画幅比例、分辨率与缩略图主色调自动归类（夜景、全景、人像比例、高清视频、暖/冷色调、专业RAW等），完整验证 ML 插件接口链路。".to_string(),
            kind: PluginKind::Classifier,
            runtime: PluginRuntime::Builtin,
            entry: None,
            capabilities: vec![
                "classify_image".to_string(),
                "classify_raw".to_string(),
                "classify_video".to_string(),
                "color_tone".to_string(),
            ],
            config_schema: vec![
                ConfigField {
                    key: "minConfidence".to_string(),
                    label: "最低置信度阈值".to_string(),
                    field_type: "number".to_string(),
                    default_value: serde_json::json!(0.65),
                    description: Some("仅保留高于此置信度的自动分类标签 (0.1 - 1.0)".to_string()),
                },
                ConfigField {
                    key: "enableColorTone".to_string(),
                    label: "启用色彩倾向分析".to_string(),
                    field_type: "boolean".to_string(),
                    default_value: serde_json::json!(true),
                    description: Some("分析缩略图色彩分布，归类暖色调、冷色调与黑白质感".to_string()),
                },
                ConfigField {
                    key: "enableExifScene".to_string(),
                    label: "启用 EXIF 光学场景识别".to_string(),
                    field_type: "boolean".to_string(),
                    default_value: serde_json::json!(true),
                    description: Some("根据 ISO、焦段与画幅比例识别夜景、全景与竖屏人像".to_string()),
                },
            ],
        }
    }

    fn classify_batch(
        &self,
        inputs: &[ClassifierInput],
        config: &serde_json::Value,
    ) -> anyhow::Result<Vec<(i64, Vec<ClassificationTag>)>> {
        let min_conf = config
            .get("minConfidence")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.65) as f32;
        let enable_color = config
            .get("enableColorTone")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let enable_exif = config
            .get("enableExifScene")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);

        let mut results = Vec::with_capacity(inputs.len());

        for item in inputs {
            let mut tags: Vec<ClassificationTag> = Vec::new();
            let mt = MediaType::from_str(&item.media_type);

            match mt {
                MediaType::Video => {
                    tags.push(ClassificationTag {
                        name: "动态影像".to_string(),
                        category: "media".to_string(),
                        confidence: 0.99,
                    });
                }
                MediaType::Raw => {
                    tags.push(ClassificationTag {
                        name: "专业 RAW".to_string(),
                        category: "format".to_string(),
                        confidence: 0.99,
                    });
                }
                MediaType::Image => {}
            }

            if enable_exif {
                if item.width > 0 && item.height > 0 {
                    let ratio = item.width as f32 / item.height as f32;
                    if ratio >= 2.0 {
                        tags.push(ClassificationTag {
                            name: "全景宽幅".to_string(),
                            category: "composition".to_string(),
                            confidence: 0.92,
                        });
                    } else if ratio <= 0.72 {
                        tags.push(ClassificationTag {
                            name: "竖屏人像".to_string(),
                            category: "composition".to_string(),
                            confidence: 0.82,
                        });
                    }
                    if item.width.max(item.height) >= 3840 {
                        tags.push(ClassificationTag {
                            name: "超清 4K+".to_string(),
                            category: "quality".to_string(),
                            confidence: 0.95,
                        });
                    }
                }

                if let Some(iso) = item.iso {
                    if iso >= 1600 {
                        tags.push(ClassificationTag {
                            name: "夜景暗光".to_string(),
                            category: "scene".to_string(),
                            confidence: 0.84,
                        });
                    }
                }

                if let Some(ref model) = item.camera_model {
                    let lower = model.to_ascii_lowercase();
                    if lower.contains("iphone")
                        || lower.contains("pixel")
                        || lower.contains("xiaomi")
                        || lower.contains("huawei")
                        || lower.contains("vivo")
                        || lower.contains("oppo")
                        || lower.contains("sm-")
                    {
                        tags.push(ClassificationTag {
                            name: "手机随拍".to_string(),
                            category: "device".to_string(),
                            confidence: 0.95,
                        });
                    } else if !model.trim().is_empty() {
                        tags.push(ClassificationTag {
                            name: "相机摄影".to_string(),
                            category: "device".to_string(),
                            confidence: 0.90,
                        });
                    }
                }
            }

            if enable_color {
                if let Some(ref tp) = item.thumb_path {
                    if let Some(tone_tag) = analyze_thumbnail_tone(Path::new(tp)) {
                        tags.push(tone_tag);
                    }
                }
            }

            tags.retain(|t| t.confidence >= min_conf);
            results.push((item.id, tags));
        }

        Ok(results)
    }
}

fn analyze_thumbnail_tone(path: &Path) -> Option<ClassificationTag> {
    let img = image::open(path).ok()?;
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let rgb = img.to_rgb8();
    let step_x = (w / 16).max(1);
    let step_y = (h / 16).max(1);
    let mut sum_r = 0f64;
    let mut sum_g = 0f64;
    let mut sum_b = 0f64;
    let mut sum_sat = 0f64;
    let mut count = 0f64;

    for y in (0..h).step_by(step_y as usize) {
        for x in (0..w).step_by(step_x as usize) {
            let p = rgb.get_pixel(x, y);
            let r = p[0] as f64;
            let g = p[1] as f64;
            let b = p[2] as f64;
            let max_c = r.max(g).max(b);
            let min_c = r.min(g).min(b);
            let sat = if max_c > 0.0 {
                (max_c - min_c) / max_c
            } else {
                0.0
            };
            sum_r += r;
            sum_g += g;
            sum_b += b;
            sum_sat += sat;
            count += 1.0;
        }
    }
    if count == 0.0 {
        return None;
    }
    let avg_r = sum_r / count;
    let avg_g = sum_g / count;
    let avg_b = sum_b / count;
    let avg_sat = sum_sat / count;

    if avg_sat < 0.11 {
        Some(ClassificationTag {
            name: "黑白极简".to_string(),
            category: "color".to_string(),
            confidence: 0.86,
        })
    } else if avg_r > avg_b + 20.0 && avg_r > 105.0 {
        Some(ClassificationTag {
            name: "暖色调".to_string(),
            category: "color".to_string(),
            confidence: 0.78,
        })
    } else if avg_b > avg_r + 18.0 && avg_b > 95.0 {
        Some(ClassificationTag {
            name: "冷色调".to_string(),
            category: "color".to_string(),
            confidence: 0.78,
        })
    } else if avg_g > avg_r + 12.0 && avg_g > avg_b + 12.0 {
        Some(ClassificationTag {
            name: "自然绿意".to_string(),
            category: "color".to_string(),
            confidence: 0.76,
        })
    } else {
        None
    }
}
