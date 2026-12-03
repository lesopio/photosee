use crate::models::{MediaItem, MediaType};
use crate::raw::{decode_with_wic, extract_raw_embedded_jpeg};
use crate::thumbnail::apply_exif_orientation;
use anyhow::{anyhow, Result};
use std::path::Path;

/// Copies media items to the Windows clipboard:
/// - Single image/RAW: writes BOTH `CF_DIB` (image pixels for WeChat/QQ/Photoshop/Browser)
///   AND `CF_HDROP` (file list for Explorer).
/// - Video or multiple items: writes `CF_HDROP` file drop list.
#[cfg(windows)]
pub fn copy_media_to_clipboard(items: &[MediaItem]) -> Result<()> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Foundation::{HANDLE, HWND, POINT};
    use windows::Win32::Graphics::Gdi::{BITMAPINFOHEADER, BI_RGB};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows::Win32::System::Ole::{CF_DIB, CF_HDROP};
    use windows::Win32::UI::Shell::DROPFILES;

    if items.is_empty() {
        return Err(anyhow!("No items selected to copy"));
    }

    // Prepare optional DIB bytes for single image/RAW
    let dib_bytes: Option<Vec<u8>> = if items.len() == 1 && items[0].media_type != MediaType::Video {
        let item = &items[0];
        let p = Path::new(&item.path);
        let decoded = match item.media_type {
            MediaType::Raw => extract_raw_embedded_jpeg(p)
                .ok()
                .and_then(|b| image::load_from_memory(&b).ok())
                .or_else(|| decode_with_wic(p).ok()),
            MediaType::Image => image::open(p).ok().or_else(|| decode_with_wic(p).ok()),
            MediaType::Video => None,
        };
        decoded.map(|img| {
            let oriented = apply_exif_orientation(img, item.orientation);
            let rgb = oriented.to_rgb8();
            let (w, h) = rgb.dimensions();
            let row_stride = ((w * 3 + 3) / 4) * 4;
            let pixel_bytes = (row_stride * h) as usize;
            let header_size = std::mem::size_of::<BITMAPINFOHEADER>();
            let mut out = vec![0u8; header_size + pixel_bytes];

            let header = BITMAPINFOHEADER {
                biSize: header_size as u32,
                biWidth: w as i32,
                biHeight: h as i32, // positive = bottom-up DIB
                biPlanes: 1,
                biBitCount: 24,
                biCompression: BI_RGB.0,
                biSizeImage: pixel_bytes as u32,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            };
            unsafe {
                std::ptr::copy_nonoverlapping(
                    &header as *const BITMAPINFOHEADER as *const u8,
                    out.as_mut_ptr(),
                    header_size,
                );
            }
            for y in 0..h {
                let dst_row = (h - 1 - y) as usize * row_stride as usize;
                for x in 0..w {
                    let px = rgb.get_pixel(x, y);
                    let off = header_size + dst_row + (x as usize * 3);
                    out[off] = px[2];     // B
                    out[off + 1] = px[1]; // G
                    out[off + 2] = px[0]; // R
                }
            }
            out
        })
    } else {
        None
    };

    // Prepare CF_HDROP payload (DROPFILES header + double-null-terminated UTF-16 paths)
    let mut wide_paths: Vec<u16> = Vec::new();
    for item in items {
        wide_paths.extend(OsStr::new(&item.path).encode_wide());
        wide_paths.push(0);
    }
    wide_paths.push(0);

    let drop_header_size = std::mem::size_of::<DROPFILES>();
    let drop_total_size = drop_header_size + wide_paths.len() * 2;
    let mut drop_buf = vec![0u8; drop_total_size];
    let df = DROPFILES {
        pFiles: drop_header_size as u32,
        pt: POINT { x: 0, y: 0 },
        fNC: false.into(),
        fWide: true.into(),
    };
    unsafe {
        std::ptr::copy_nonoverlapping(
            &df as *const DROPFILES as *const u8,
            drop_buf.as_mut_ptr(),
            drop_header_size,
        );
        std::ptr::copy_nonoverlapping(
            wide_paths.as_ptr() as *const u8,
            drop_buf.as_mut_ptr().add(drop_header_size),
            wide_paths.len() * 2,
        );

        OpenClipboard(HWND::default()).map_err(|e| anyhow!("OpenClipboard failed: {}", e))?;
        let res = (|| -> Result<()> {
            EmptyClipboard().map_err(|e| anyhow!("EmptyClipboard failed: {}", e))?;

            // Helper to put byte slice into global memory and assign clipboard format
            let put_fmt = |format: u32, data: &[u8]| -> Result<()> {
                let hmem = GlobalAlloc(GMEM_MOVEABLE, data.len())
                    .map_err(|e| anyhow!("GlobalAlloc failed: {}", e))?;
                let ptr = GlobalLock(hmem);
                if ptr.is_null() {
                    return Err(anyhow!("GlobalLock returned null"));
                }
                std::ptr::copy_nonoverlapping(data.as_ptr(), ptr as *mut u8, data.len());
                let _ = GlobalUnlock(hmem);
                SetClipboardData(format, HANDLE(hmem.0))
                    .map_err(|e| anyhow!("SetClipboardData failed: {}", e))?;
                Ok(())
            };

            if let Some(ref dib) = dib_bytes {
                put_fmt(CF_DIB.0 as u32, dib)?;
            }
            put_fmt(CF_HDROP.0 as u32, &drop_buf)?;
            Ok(())
        })();
        let _ = CloseClipboard();
        res
    }
}

#[cfg(not(windows))]
pub fn copy_media_to_clipboard(_items: &[MediaItem]) -> Result<()> {
    Err(anyhow!("Clipboard copy is currently implemented for Windows"))
}
