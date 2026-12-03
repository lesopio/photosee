use anyhow::{anyhow, Result};
use image::DynamicImage;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

/// Fast embedded JPEG preview extractor for camera RAW files (CR2/CR3/NEF/ARW/DNG/RAF/ORF/RW2).
/// Scans the first 12MB of the RAW file for embedded JPEG segments (SOI 0xFFD8FF .. EOI 0xFFD9)
/// and selects the largest valid JPEG preview — typically < 5ms per RAW file.
pub fn extract_raw_embedded_jpeg<P: AsRef<Path>>(path: P) -> Result<Vec<u8>> {
    let file = File::open(path.as_ref())?;
    let max_scan = 12 * 1024 * 1024; // 12 MB covers embedded previews in virtually all RAW formats
    let mut buf = Vec::with_capacity(1024 * 1024);
    BufReader::new(file)
        .take(max_scan as u64)
        .read_to_end(&mut buf)?;

    let mut best_slice: Option<&[u8]> = None;
    let mut i = 0usize;
    let len = buf.len();

    while i + 3 < len {
        // JPEG SOI + marker start: FF D8 FF (E0/E1/DB/C0/C4)
        if buf[i] == 0xFF && buf[i + 1] == 0xD8 && buf[i + 2] == 0xFF {
            let m = buf[i + 3];
            if matches!(m, 0xE0 | 0xE1 | 0xDB | 0xC0 | 0xC4 | 0xFE) {
                // Find matching EOI (FF D9) after minimum plausible preview size (4 KB)
                let search_start = (i + 2048).min(len);
                let mut j = search_start;
                while j + 1 < len {
                    if buf[j] == 0xFF && buf[j + 1] == 0xD9 {
                        let candidate = &buf[i..=j + 1];
                        if candidate.len() >= 4096
                            && best_slice.map_or(true, |b| candidate.len() > b.len())
                        {
                            // Quick validation via imagesize (header-only, microseconds)
                            if imagesize::blob_size(candidate).is_ok() {
                                best_slice = Some(candidate);
                            }
                        }
                        break;
                    }
                    j += 1;
                }
            }
        }
        i += 1;
    }

    best_slice
        .map(|s| s.to_vec())
        .ok_or_else(|| anyhow!("No embedded JPEG preview found in RAW file"))
}

/// Decode modern formats (HEIC/HEIF/AVIF) or fallback RAW via Windows Imaging Component (WIC)
/// on Windows, without needing heavy C++ build toolchains.
#[cfg(windows)]
pub fn decode_with_wic<P: AsRef<Path>>(path: P) -> Result<DynamicImage> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICImagingFactory,
        WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };
    use windows::Win32::UI::Shell::SHCreateStreamOnFileEx;
    use windows::Win32::System::Com::STGM_READ;

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let wide_path = HSTRING::from(path.as_ref().as_os_str());
        let stream = SHCreateStreamOnFileEx(
            PCWSTR(wide_path.as_ptr()),
            STGM_READ.0,
            0,
            false,
            None,
        )?;
        let decoder = factory.CreateDecoderFromStream(
            &stream,
            std::ptr::null(),
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = decoder.GetFrame(0)?;
        let mut width = 0u32;
        let mut height = 0u32;
        frame.GetSize(&mut width, &mut height)?;

        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppRGBA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;

        let stride = width * 4;
        let mut pixels = vec![0u8; (stride * height) as usize];
        converter.CopyPixels(std::ptr::null(), stride, &mut pixels)?;

        let rgba = image::RgbaImage::from_raw(width, height, pixels)
            .ok_or_else(|| anyhow!("Failed to construct RGBA image from WIC buffer"))?;
        Ok(DynamicImage::ImageRgba8(rgba))
    }
}

#[cfg(not(windows))]
pub fn decode_with_wic<P: AsRef<Path>>(_path: P) -> Result<DynamicImage> {
    Err(anyhow!("WIC decoder is only available on Windows"))
}
