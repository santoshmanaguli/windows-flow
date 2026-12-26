use crate::Mask;
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};

/// A typeface drawn from its outlines, unhinted and with letters placed on fractions of
/// a pixel. Text keeps its shape at every size, which system text engines on Windows
/// trade away for sharper stems.
pub struct Face(FontRef<'static>);

impl Face {
    pub fn new(ttf: &'static [u8]) -> Option<Self> {
        FontRef::try_from_slice(ttf).ok().map(Self)
    }

    /// Can every character of `s` be drawn?
    pub fn covers(&self, s: &str) -> bool {
        s.chars().all(|c| self.0.glyph_id(c).0 != 0)
    }

    fn scale(&self, em: f32) -> PxScale {
        PxScale::from(em * self.0.height_unscaled() / self.0.units_per_em().unwrap_or(1000.0))
    }

    /// Inter is set a little wide for small text on screens; draw the letters closer.
    fn tracking(em: f32) -> f32 {
        em * if em < 24.0 { -0.012 } else { -0.018 }
    }

    pub fn width(&self, s: &str, em: f32) -> f32 {
        let f = self.0.as_scaled(self.scale(em));
        s.chars().map(|c| f.h_advance(f.glyph_id(c)) + Self::tracking(em)).sum::<f32>().max(0.0)
    }

    /// `s` with letters `em` pixels big. The mask is as high as a line of text, with
    /// capitals in its middle, so centring the mask centres the text.
    pub fn draw(&self, s: &str, em: f32) -> Mask {
        let scale = self.scale(em);
        let f = self.0.as_scaled(scale);
        let (w, h) = ((self.width(s, em).ceil() as i32 + 2).max(1), f.height().ceil() as i32);
        let mut data = vec![0u8; (w * h) as usize];
        let mut x = 0.5;
        // Whole pixels vertically, so that all lines stand equally sharp.
        let base = f.ascent().round();
        for ch in s.chars() {
            let glyph = f.glyph_id(ch).with_scale_and_position(scale, ab_glyph::point(x, base));
            x += f.h_advance(glyph.id) + Self::tracking(em);
            let Some(shape) = self.0.outline_glyph(glyph) else { continue };
            let at = shape.px_bounds().min;
            shape.draw(|gx, gy, k| {
                let (px, py) = (at.x as i32 + gx as i32, at.y as i32 + gy as i32);
                if (0..w).contains(&px) && (0..h).contains(&py) {
                    let p = &mut data[(py * w + px) as usize];
                    *p = p.saturating_add((k.clamp(0.0, 1.0) * 255.0) as u8);
                }
            });
        }
        Mask { w, h, data }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face() -> Face {
        Face::new(include_bytes!("../../shell/font/Inter-Regular.ttf")).unwrap()
    }

    #[test]
    fn knows_what_it_can_draw() {
        let f = face();
        assert!(f.covers("Sat 26 Dec\u{2026} \u{201c}15% \u{00d7} 2\u{201d}"));
        assert!(!f.covers("ವಿಜಯಪುರ") && !f.covers("गीता"));
    }

    #[test]
    fn capitals_stand_in_the_middle_of_the_line() {
        let m = face().draw("HHH", 40.0);
        let rows: Vec<i32> =
            (0..m.h).filter(|y| (0..m.w).any(|x| m.data[(y * m.w + x) as usize] > 128)).collect();
        let (above, below) = (rows[0], m.h - 1 - rows[rows.len() - 1]);
        assert!((above - below).abs() <= 2, "{above} {below}");
    }

    #[test]
    fn wider_text_is_wider_and_nothing_is_fine() {
        let f = face();
        assert!(f.width("Window", 13.0) > f.width("Win", 13.0));
        assert_eq!(f.draw("", 13.0).w, 2);
    }
}
