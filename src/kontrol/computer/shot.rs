//! Screenshot: perkecil ke lebar maksimum dan simpan sebagai JPEG.
use super::backend::RawImage;
use anyhow::{anyhow, Result};
use std::{fs, path::Path};

/// Ukuran gambar yang dilihat model; koordinat aksi memakai ruang ini.
pub fn shot_size(sw: i32, sh: i32, max_w: i32) -> (i32, i32) {
    let tw = sw.min(max_w.max(1));
    (tw, ((sh as f64 * tw as f64 / sw as f64).round() as i32).max(1))
}

pub fn encode_jpeg(img: RawImage, tw: u32, th: u32, quality: u8) -> Result<Vec<u8>> {
    let rgb = image::RgbImage::from_raw(img.w, img.h, img.rgb).ok_or_else(|| anyhow!("ukuran buffer gambar tidak cocok"))?;
    let small = if (img.w, img.h) == (tw, th) {
        rgb
    } else {
        image::imageops::resize(&rgb, tw, th, image::imageops::FilterType::Triangle)
    };
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality.clamp(1, 100)).encode(
        small.as_raw(),
        tw,
        th,
        image::ExtendedColorType::Rgb8,
    )?;
    Ok(out)
}

/// Sisakan `keep` screenshot terbaru.
pub fn prune(dir: &Path, keep: usize) {
    let mut files: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "jpg"))
        .collect();
    files.sort();
    let drop = files.len().saturating_sub(keep);
    for f in files.into_iter().take(drop) {
        let _ = fs::remove_file(f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_keep_aspect() {
        assert_eq!(shot_size(2560, 1440, 1280), (1280, 720));
        assert_eq!(shot_size(1024, 768, 1280), (1024, 768));
    }

    #[test]
    fn encodes_and_downscales() {
        let img = RawImage { w: 200, h: 100, rgb: vec![200; 200 * 100 * 3] };
        let jpg = encode_jpeg(img, 100, 50, 70).unwrap();
        assert_eq!(&jpg[..2], &[0xFF, 0xD8], "header JPEG");
        let back = image::load_from_memory(&jpg).unwrap();
        assert_eq!((back.width(), back.height()), (100, 50));
    }

    #[test]
    fn prune_keeps_newest() {
        let dir = std::env::temp_dir().join(format!("zero-shot-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        for i in 0..5 {
            fs::write(dir.join(format!("{i}.jpg")), b"x").unwrap();
        }
        prune(&dir, 2);
        let left: Vec<_> = fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(left.len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }
}
