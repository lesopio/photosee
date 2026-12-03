use crate::models::{MediaItem, MediaType};
use crate::raw::{decode_with_wic, extract_raw_embedded_jpeg};
use anyhow::{anyhow, Result};
use fast_image_resize::images::Image as FirImage;
use fast_image_resize::{IntoImageView, PixelType, Resizer};
use image::{DynamicImage, GenericImageView, ImageFormat};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThumbSize {
    Small,  // 360px max side (grid)
    Medium, // 1280px max side (lightbox preview)
}

impl ThumbSize {
    pub fn max_dim(&self) -> u32 {
        match self {
            ThumbSize::Small => 360,
            ThumbSize::Medium => 1280,
        }
    }

    pub fn suffix(&self) -> &'static str {
        match self {
            ThumbSize::Small => "sm",
            ThumbSize::Medium => "md",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "md" | "medium" => ThumbSize::Medium,
            _ => ThumbSize::Small,
        }
    }
}

/// Callback trait implemented by `photosee-vlc` so `photosee-core` can extract video frames
/// without a circular crate dependency.
pub trait VideoFrameProvider: Send + Sync {
    /// Extracts a single video frame and optional duration_ms from a video path.
    fn extract_frame(&self, path: &Path) -> Result<(DynamicImage, i64)>;
}

pub struct ThumbnailService {
    cache_root: PathBuf,
    video_provider: Option<Arc<dyn VideoFrameProvider>>,
}

impl ThumbnailService {
    pub fn new<P: AsRef<Path>>(
        cache_root: P,
        video_provider: Option<Arc<dyn VideoFrameProvider>>,
    ) -> Result<Self> {
        std::fs::create_dir_all(cache_root.as_ref())?;
        Ok(Self {
            cache_root: cache_root.as_ref().to_path_buf(),
            video_provider,
        })
    }

    pub fn thumb_path(&self, thumb_hash: &str, size: ThumbSize) -> PathBuf {
        let h = if thumb_hash.len() >= 4 {
            thumb_hash
        } else {
            "0000"
        };
        let p1 = &h[0..2];
        let p2 = &h[2..4];
        self.cache_root
            .join(p1)
            .join(p2)
            .join(format!("{}_{}.webp", thumb_hash, size.suffix()))
    }

    pub fn has_thumb(&self, thumb_hash: &str, size: ThumbSize) -> bool {
        self.thumb_path(thumb_hash, size).exists()
    }

    pub fn invalidate_thumbs(&self, thumb_hash: &str) {
        let _ = std::fs::remove_file(self.thumb_path(thumb_hash, ThumbSize::Small));
        let _ = std::fs::remove_file(self.thumb_path(thumb_hash, ThumbSize::Medium));
    }

    /// Returns cached WebP thumbnail bytes or generates them immediately (viewport-priority path).
    pub fn get_or_generate(
        &self,
        item: &MediaItem,
        size: ThumbSize,
    ) -> Result<(Vec<u8>, Option<(i32, i32, i64)>)> {
        let out_path = self.thumb_path(&item.thumb_hash, size);
        if let Ok(bytes) = std::fs::read(&out_path) {
            return Ok((bytes, None));
        }

        let (img, duration_ms) = self.decode_source(item)?;
        let oriented = apply_exif_orientation(img, item.orientation);
        let (orig_w, orig_h) = oriented.dimensions();

        // Always generate requested size; if generating Small we save Small, if Medium we save both
        let requested_bytes = self.resize_and_save(&oriented, &out_path, size.max_dim())?;
        if size == ThumbSize::Medium {
            let sm_path = self.thumb_path(&item.thumb_hash, ThumbSize::Small);
            if !sm_path.exists() {
                let _ = self.resize_and_save(&oriented, &sm_path, ThumbSize::Small.max_dim());
            }
        }

        Ok((requested_bytes, Some((orig_w as i32, orig_h as i32, duration_ms))))
    }

    fn decode_source(&self, item: &MediaItem) -> Result<(DynamicImage, i64)> {
        let path = Path::new(&item.path);
        match item.media_type {
            MediaType::Raw => {
                if let Ok(jpeg_bytes) = extract_raw_embedded_jpeg(path) {
                    if let Ok(img) = image::load_from_memory_with_format(&jpeg_bytes, ImageFormat::Jpeg) {
                        return Ok((img, 0));
                    }
                }
                let img = decode_with_wic(path)?;
                Ok((img, 0))
            }
            MediaType::Video => {
                if let Some(ref provider) = self.video_provider {
                    provider.extract_frame(path)
                } else {
                    Err(anyhow!("No video frame provider configured"))
                }
            }
            MediaType::Image => {
                let ext = item.ext.to_ascii_lowercase();
                if matches!(ext.as_str(), "heic" | "heif" | "avif") {
                    let img = decode_with_wic(path)?;
                    return Ok((img, 0));
                }
                match image::open(path) {
                    Ok(img) => Ok((img, 0)),
                    Err(_) => {
                        let img = decode_with_wic(path)?;
                        Ok((img, 0))
                    }
                }
            }
        }
    }

    fn resize_and_save(&self, img: &DynamicImage, out_path: &Path, max_dim: u32) -> Result<Vec<u8>> {
        let (w, h) = img.dimensions();
        if w == 0 || h == 0 {
            return Err(anyhow!("Invalid 0x0 image dimensions"));
        }
        let scale = (max_dim as f32 / w.max(h) as f32).min(1.0);
        let dst_w = ((w as f32 * scale).round() as u32).max(1);
        let dst_h = ((h as f32 * scale).round() as u32).max(1);

        let rgba = img.to_rgba8();
        let src_view = DynamicImage::ImageRgba8(rgba);

        let dst_img = if dst_w == w && dst_h == h {
            src_view
        } else {
            let pixel_type = src_view.pixel_type().unwrap_or(PixelType::U8x4);
            let mut dst = FirImage::new(dst_w, dst_h, pixel_type);
            let mut resizer = Resizer::new();
            resizer.resize(&src_view, &mut dst, None)?;
            let buf = image::RgbaImage::from_raw(dst_w, dst_h, dst.into_vec())
                .ok_or_else(|| anyhow!("Failed to create resized RGBA image"))?;
            DynamicImage::ImageRgba8(buf)
        };

        let mut bytes = Vec::new();
        dst_img.write_to(&mut Cursor::new(&mut bytes), ImageFormat::WebP)?;

        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp_path = out_path.with_extension("tmp");
        std::fs::write(&tmp_path, &bytes)?;
        let _ = std::fs::rename(&tmp_path, out_path);
        Ok(bytes)
    }
}

pub fn apply_exif_orientation(img: DynamicImage, orientation: i32) -> DynamicImage {
    match orientation {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    }
}

pub fn compute_thumb_hash(path: &str, file_size: i64, mtime: i64) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(path.as_bytes());
    hasher.update(&file_size.to_le_bytes());
    hasher.update(&mtime.to_le_bytes());
    let hash = hasher.finalize();
    hash.to_hex()[..24].to_string()
}
