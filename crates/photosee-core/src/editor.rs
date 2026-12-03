use crate::db::{normalize_path, Database};
use crate::indexer::Indexer;
use crate::models::{ImageEditParams, MediaItem, MediaType};
use crate::raw::{decode_with_wic, extract_raw_embedded_jpeg};
use crate::thumbnail::{apply_exif_orientation, compute_thumb_hash, ThumbnailService};
use anyhow::{anyhow, Context, Result};
use image::{DynamicImage, GenericImageView, ImageFormat, RgbaImage};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub fn apply_image_edits(
    db: &Database,
    thumbs: &ThumbnailService,
    indexer: &Indexer,
    media: &MediaItem,
    params: &ImageEditParams,
) -> Result<MediaItem> {
    if media.media_type == MediaType::Video {
        return Err(anyhow!("Image editor does not support video files"));
    }

    let src_path = Path::new(&media.path);
    let mut img = load_editable_image(src_path, media.media_type, &media.ext)?;
    img = apply_exif_orientation(img, media.orientation);

    // 1. Rotate
    let rot = ((params.rotate_deg % 360) + 360) % 360;
    img = match rot {
        90 => img.rotate90(),
        180 => img.rotate180(),
        270 => img.rotate270(),
        _ => img,
    };

    // 2. Flip
    if params.flip_h {
        img = img.fliph();
    }
    if params.flip_v {
        img = img.flipv();
    }

    // 3. Crop (normalized 0..=1)
    let (w, h) = img.dimensions();
    let cx = (params.crop_x.clamp(0.0, 0.99) * w as f32).round() as u32;
    let cy = (params.crop_y.clamp(0.0, 0.99) * h as f32).round() as u32;
    let cw = ((params.crop_w.clamp(0.01, 1.0) * w as f32).round() as u32).min(w.saturating_sub(cx)).max(1);
    let ch = ((params.crop_h.clamp(0.01, 1.0) * h as f32).round() as u32).min(h.saturating_sub(cy)).max(1);
    if cx > 0 || cy > 0 || cw < w || ch < h {
        img = img.crop_imm(cx, cy, cw, ch);
    }

    // 4. Tone adjustments (brightness, contrast, saturation, temperature)
    if params.brightness.abs() > 0.5
        || params.contrast.abs() > 0.5
        || params.saturation.abs() > 0.5
        || params.temperature.abs() > 0.5
    {
        img = adjust_pixels(
            img,
            params.brightness,
            params.contrast,
            params.saturation,
            params.temperature,
        );
    }

    let (out_w, out_h) = img.dimensions();
    let target_path = if params.overwrite && media.media_type == MediaType::Image {
        src_path.to_path_buf()
    } else {
        build_copy_path(src_path)
    };

    save_edited_image(&img, &target_path)?;

    let meta = std::fs::metadata(&target_path)?;
    let file_size = meta.len() as i64;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    if params.overwrite && target_path == src_path {
        thumbs.invalidate_thumbs(&media.thumb_hash);
        let new_hash = compute_thumb_hash(&media.path, file_size, mtime);
        db.update_media_after_edit(
            media.id,
            file_size,
            mtime,
            out_w as i32,
            out_h as i32,
            &new_hash,
        )?;
        db.get_media_by_id(media.id)?
            .context("Edited media not found")
    } else {
        indexer.index_single_file(media.folder_id, &target_path)?;
        let norm = normalize_path(&target_path.to_string_lossy());
        let conn = db.conn()?;
        let new_id: i64 = conn.query_row(
            "SELECT id FROM media_items WHERE path = ?1",
            rusqlite::params![norm],
            |r| r.get(0),
        )?;
        db.get_media_by_id(new_id)?
            .context("Saved copy not found in DB")
    }
}

fn load_editable_image(path: &Path, media_type: MediaType, ext: &str) -> Result<DynamicImage> {
    if media_type == MediaType::Raw {
        if let Ok(bytes) = extract_raw_embedded_jpeg(path) {
            return Ok(image::load_from_memory_with_format(&bytes, ImageFormat::Jpeg)?);
        }
        return decode_with_wic(path);
    }
    if matches!(ext.to_ascii_lowercase().as_str(), "heic" | "heif" | "avif") {
        return decode_with_wic(path);
    }
    image::open(path).or_else(|_| decode_with_wic(path))
}

fn save_edited_image(img: &DynamicImage, path: &Path) -> Result<()> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("jpg")
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" => img.save_with_format(path, ImageFormat::Png)?,
        "webp" => img.save_with_format(path, ImageFormat::WebP)?,
        _ => {
            let rgb = img.to_rgb8();
            rgb.save_with_format(path, ImageFormat::Jpeg)?;
        }
    }
    Ok(())
}

fn build_copy_path(src: &Path) -> PathBuf {
    let parent = src.parent().unwrap_or_else(|| Path::new("."));
    let stem = src
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("edited");
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .filter(|e| matches!(e.as_str(), "jpg" | "jpeg" | "png" | "webp"))
        .unwrap_or_else(|| "jpg".to_string());

    let mut idx = 1u32;
    loop {
        let candidate = parent.join(format!("{}_edit{}.{}", stem, idx, ext));
        if !candidate.exists() {
            return candidate;
        }
        idx += 1;
    }
}

fn adjust_pixels(
    img: DynamicImage,
    brightness: f32,
    contrast: f32,
    saturation: f32,
    temperature: f32,
) -> DynamicImage {
    let mut rgba: RgbaImage = img.to_rgba8();
    let b_offset = (brightness / 100.0) * 85.0;
    let c_factor = ((contrast + 100.0) / 100.0).powi(2);
    let s_factor = (saturation + 100.0) / 100.0;
    let t_shift = (temperature / 100.0) * 32.0;

    for px in rgba.pixels_mut() {
        let mut r = px[0] as f32 + b_offset + t_shift;
        let mut g = px[1] as f32 + b_offset;
        let mut b = px[2] as f32 + b_offset - t_shift;

        // Contrast around 128
        r = (r - 128.0) * c_factor + 128.0;
        g = (g - 128.0) * c_factor + 128.0;
        b = (b - 128.0) * c_factor + 128.0;

        // Saturation
        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
        r = luma + (r - luma) * s_factor;
        g = luma + (g - luma) * s_factor;
        b = luma + (b - luma) * s_factor;

        px[0] = r.clamp(0.0, 255.0) as u8;
        px[1] = g.clamp(0.0, 255.0) as u8;
        px[2] = b.clamp(0.0, 255.0) as u8;
    }

    DynamicImage::ImageRgba8(rgba)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::MediaType;
    use tempfile::tempdir;

    #[test]
    fn edit_image_save_as_copy_works() {
        let dir = tempdir().unwrap();
        let img_path = dir.path().join("sample.png");
        let sample = DynamicImage::ImageRgba8(RgbaImage::from_pixel(
            200,
            100,
            image::Rgba([120, 80, 40, 255]),
        ));
        sample.save(&img_path).unwrap();

        let db = Database::open(dir.path().join("test.db")).unwrap();
        let thumbs = std::sync::Arc::new(ThumbnailService::new(dir.path().join("thumbs"), None).unwrap());
        let indexer = Indexer::new(db.clone(), thumbs.clone(), None);
        let folder = db.add_watched_folder(&dir.path().to_string_lossy()).unwrap();
        indexer.scan_folder(folder.id, &folder.path).unwrap();

        let items = db.get_media_slice(&Default::default(), 0, 10).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].media_type, MediaType::Image);

        let edited = apply_image_edits(
            &db,
            &thumbs,
            &indexer,
            &items[0],
            &ImageEditParams {
                rotate_deg: 90,
                flip_h: false,
                flip_v: false,
                crop_x: 0.0,
                crop_y: 0.0,
                crop_w: 1.0,
                crop_h: 1.0,
                brightness: 15.0,
                contrast: 10.0,
                saturation: 5.0,
                temperature: 10.0,
                overwrite: false,
            },
        )
        .unwrap();

        assert_eq!(edited.width, 100);
        assert_eq!(edited.height, 200);
        assert!(Path::new(&edited.path).exists());
    }
}
