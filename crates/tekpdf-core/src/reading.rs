//! Reading modes, applied to the rendered pixels (not a CSS filter over the whole window).
//! Dark mode flips brightness but keeps colour: red stays red, a photo keeps its hues.

pub const MODES: [&str; 3] = ["normal", "dark", "sepia"];

/// Paper and ink for sepia, and the darkest/lightest tones dark mode uses.
const SEPIA_PAPER: [f32; 3] = [244.0, 234.0, 212.0];
const SEPIA_INK: [f32; 3] = [58.0, 42.0, 28.0];
const DARK_FLOOR: f32 = 24.0;
const DARK_CEIL: f32 = 228.0;

pub fn apply(mode: &str, rgba: &mut [u8]) {
    match mode {
        "dark" => rgba.chunks_exact_mut(4).for_each(|p| {
            let (r, g, b) = (p[0] as f32, p[1] as f32, p[2] as f32);
            let y = 0.299 * r + 0.587 * g + 0.114 * b;
            let shift = 255.0 - 2.0 * y;
            for (i, c) in [r, g, b].iter().enumerate() {
                let v = (c + shift).clamp(0.0, 255.0);
                p[i] = (DARK_FLOOR + v * (DARK_CEIL - DARK_FLOOR) / 255.0).round() as u8;
            }
        }),
        "sepia" => rgba.chunks_exact_mut(4).for_each(|p| {
            let y = (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32) / 255.0;
            for i in 0..3 {
                let tone = SEPIA_INK[i] + (SEPIA_PAPER[i] - SEPIA_INK[i]) * y;
                // Keep a little of the original colour so highlights stay visible.
                p[i] = (tone * 0.8 + p[i] as f32 * 0.2 * (SEPIA_PAPER[i] / 255.0)).clamp(0.0, 255.0).round() as u8;
            }
        }),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(mode: &str, c: [u8; 3]) -> [u8; 3] {
        let mut v = vec![c[0], c[1], c[2], 255];
        apply(mode, &mut v);
        [v[0], v[1], v[2]]
    }

    #[test]
    fn dark_mode_flips_brightness_and_keeps_hue() {
        let white = px("dark", [255, 255, 255]);
        let black = px("dark", [0, 0, 0]);
        assert!(white.iter().all(|&c| c < 40), "paper should go dark: {white:?}");
        assert!(black.iter().all(|&c| c > 200), "ink should go light: {black:?}");
        let red = px("dark", [200, 30, 30]);
        assert!(red[0] > red[1] + 60 && red[0] > red[2] + 60, "red stays red: {red:?}");
        let yellow = px("dark", [255, 212, 0]);
        assert!(yellow[0] > yellow[2] + 60, "highlight yellow stays warm: {yellow:?}");
    }

    #[test]
    fn sepia_is_warm_paper_and_normal_is_untouched() {
        let w = px("sepia", [255, 255, 255]);
        assert!(w[0] > w[2] + 15 && w[0] > 220, "warm paper: {w:?}");
        let k = px("sepia", [0, 0, 0]);
        assert!(k.iter().all(|&c| c < 70), "dark ink: {k:?}");
        assert_eq!(px("normal", [1, 2, 3]), [1, 2, 3]);
        let mut alpha = vec![0, 0, 0, 77];
        apply("dark", &mut alpha);
        assert_eq!(alpha[3], 77);
    }
}
