use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaType {
    Image,
    Video,
    Raw,
}

impl MediaType {
    pub fn as_str(&self) -> &'static str {
        match self {
            MediaType::Image => "image",
            MediaType::Video => "video",
            MediaType::Raw => "raw",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "video" => MediaType::Video,
            "raw" => MediaType::Raw,
            _ => MediaType::Image,
        }
    }

    pub fn from_extension(ext: &str) -> Option<Self> {
        let lower = ext.to_ascii_lowercase();
        match lower.as_str() {
            "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" | "tif" | "tiff" | "heic" | "heif"
            | "avif" => Some(MediaType::Image),
            "cr2" | "cr3" | "nef" | "arw" | "dng" | "raf" | "orf" | "rw2" | "pef" | "srw" => {
                Some(MediaType::Raw)
            }
            "mp4" | "mov" | "mkv" | "avi" | "webm" | "m4v" | "wmv" | "flv" | "ts" | "mts"
            | "m2ts" | "3gp" | "mpg" | "mpeg" => Some(MediaType::Video),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchedFolder {
    pub id: i64,
    pub path: String,
    pub name: String,
    pub enabled: bool,
    pub last_scanned_at: Option<i64>,
    pub item_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaItem {
    pub id: i64,
    pub folder_id: i64,
    pub path: String,
    pub filename: String,
    pub ext: String,
    pub media_type: MediaType,
    pub file_size: i64,
    pub mtime: i64,
    pub taken_at: i64,
    pub date_bucket: String,
    pub width: i32,
    pub height: i32,
    pub duration_ms: i64,
    pub orientation: i32,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
    pub iso: Option<i32>,
    pub aperture: Option<String>,
    pub shutter_speed: Option<String>,
    pub focal_length: Option<String>,
    pub rating: i32,
    pub is_favorite: bool,
    pub note: String,
    pub thumb_status: i32,
    pub thumb_hash: String,
    pub tags: Vec<MediaTag>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaTag {
    pub id: i64,
    pub name: String,
    pub category: String,
    pub source: String,
    pub confidence: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineBucket {
    pub date: String,
    pub year_month: String,
    pub count: i64,
    pub start_index: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaQuery {
    pub search: Option<String>,
    pub media_type: Option<String>,
    pub favorites_only: Option<bool>,
    pub album_id: Option<i64>,
    pub folder_id: Option<i64>,
    pub tag_id: Option<i64>,
    pub tag_name: Option<String>,
    pub min_rating: Option<i32>,
    pub sort_by: Option<String>, // "time" (default) | "size"
    pub sort_asc: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Album {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub cover_media_id: Option<i64>,
    pub item_count: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategorySummary {
    pub tag_id: i64,
    pub name: String,
    pub category: String,
    pub source: String,
    pub item_count: i64,
    pub cover_media_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryStats {
    pub total_items: i64,
    pub image_count: i64,
    pub video_count: i64,
    pub raw_count: i64,
    pub favorite_count: i64,
    pub album_count: i64,
    pub folder_count: i64,
    pub thumbs_ready: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataUpdate {
    pub rating: Option<i32>,
    pub is_favorite: Option<bool>,
    pub note: Option<String>,
    pub taken_at: Option<i64>,
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageEditParams {
    pub rotate_deg: i32, // 0, 90, 180, 270
    pub flip_h: bool,
    pub flip_v: bool,
    /// Normalized crop rect (0.0..=1.0)
    pub crop_x: f32,
    pub crop_y: f32,
    pub crop_w: f32,
    pub crop_h: f32,
    /// -100..=100
    pub brightness: f32,
    /// -100..=100
    pub contrast: f32,
    /// -100..=100
    pub saturation: f32,
    /// -100..=100 (warmth)
    pub temperature: f32,
    pub overwrite: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexProgressEvent {
    pub phase: String, // "scanning" | "thumbnails" | "idle"
    pub folder_path: String,
    pub scanned: u64,
    pub inserted: u64,
    pub updated: u64,
    pub skipped: u64,
    pub thumbs_done: u64,
    pub thumbs_total: u64,
}
