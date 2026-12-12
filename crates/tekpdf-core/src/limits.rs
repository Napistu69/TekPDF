//! Safety limits. A hostile or broken PDF should get a clear message, never a hang or a crash.

/// Largest file TekPDF will open (512 MB).
pub const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;
/// Most pages in one document.
pub const MAX_PAGES: usize = 20_000;
/// Largest page side, in points (PDF's own limit is 14,400 pt = 200 inches).
pub const MAX_PAGE_SIDE_PT: f64 = 14_400.0;
/// Most pixels in one rendered page bitmap (about 8000 x 5000).
pub const MAX_RENDER_PIXELS: u64 = 40_000_000;
/// Largest side of one rendered bitmap.
pub const MAX_RENDER_SIDE: u32 = 12_000;
/// Most search hits returned at once.
pub const MAX_SEARCH_HITS: usize = 5_000;
/// Largest signature image accepted (bytes and pixels per side).
pub const MAX_SIGNATURE_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_SIGNATURE_SIDE: u32 = 4096;
/// Most documents merged at once.
pub const MAX_MERGE_FILES: usize = 200;
/// Most undo steps kept per document.
pub const MAX_UNDO: usize = 30;

pub fn check_file_size(len: u64) -> Result<(), String> {
    if len > MAX_FILE_BYTES {
        return Err(format!("This file is {} MB. TekPDF opens files up to {} MB.", len / (1024 * 1024), MAX_FILE_BYTES / (1024 * 1024)));
    }
    Ok(())
}

pub fn check_page_count(n: usize) -> Result<(), String> {
    if n == 0 {
        return Err("This PDF has no pages.".into());
    }
    if n > MAX_PAGES {
        return Err(format!("This PDF has {n} pages. TekPDF opens up to {MAX_PAGES} pages."));
    }
    Ok(())
}

/// Bitmap size for a render request, refusing anything absurd.
pub fn check_render(w: u32, h: u32) -> Result<(), String> {
    if w == 0 || h == 0 {
        return Err("Nothing to draw (zero-size page).".into());
    }
    if w > MAX_RENDER_SIDE || h > MAX_RENDER_SIDE || (w as u64) * (h as u64) > MAX_RENDER_PIXELS {
        return Err(format!("That zoom would need a {w} x {h} pixel picture, which is over the safety limit. Zoom out a little."));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_refuse_the_absurd_and_allow_the_normal() {
        assert!(check_file_size(10 * 1024 * 1024).is_ok());
        assert!(check_file_size(MAX_FILE_BYTES + 1).is_err());
        assert!(check_page_count(0).is_err());
        assert!(check_page_count(500).is_ok());
        assert!(check_page_count(MAX_PAGES + 1).is_err());
        assert!(check_render(2550, 3300).is_ok()); // Letter at 300 dpi
        assert!(check_render(0, 10).is_err());
        assert!(check_render(12_001, 10).is_err());
        assert!(check_render(9000, 9000).is_err());
    }
}
