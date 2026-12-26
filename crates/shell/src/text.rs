//! Turns text into masks and remembers them. Latin text is set in Inter, which comes with
//! the program; everything else is left to Windows, which knows all scripts.

use crate::win::wide;
use std::{collections::HashMap, rc::Rc};
use taranga_paint::{Face, Mask};
use windows::{
    core::w,
    Win32::{Foundation::SIZE, Graphics::Gdi::*},
};

pub struct Text {
    faces: [Option<Face>; 2],
    fonts: HashMap<(i32, bool), HFONT>,
    done: HashMap<(String, i32, bool, i32), Rc<Mask>>,
}

impl Default for Text {
    fn default() -> Self {
        let regular = Face::new(include_bytes!("../font/Inter-Regular.ttf"));
        let bold = Face::new(include_bytes!("../font/Inter-SemiBold.ttf"));
        Self { faces: [regular, bold], fonts: HashMap::new(), done: HashMap::new() }
    }
}

/// The longest start of `s` that fits, with an ellipsis if something had to go.
fn fit(s: &str, max: f32, width: impl Fn(&str) -> f32) -> String {
    if width(s) <= max {
        return s.to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    let cut = |n: usize| chars[..n].iter().collect::<String>().trim_end().to_string() + "\u{2026}";
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if width(&cut(mid)) <= max {
            lo = mid
        } else {
            hi = mid - 1
        }
    }
    cut(lo)
}

impl Text {
    /// A mask of `s` at `size` pixels, cut with "..." where it would pass `max` pixels.
    pub fn get(&mut self, s: &str, size: f32, bold: bool, max: f32) -> Rc<Mask> {
        let key = (s.to_string(), (size * 4.0).round() as i32, bold, max.min(8000.0) as i32);
        if let Some(m) = self.done.get(&key) {
            return m.clone();
        }
        // Typing in search makes many short-lived texts.
        if self.done.len() > 300 {
            self.done.clear();
        }
        let m = match self.faces[bold as usize].as_ref().filter(|f| f.covers(s)) {
            Some(face) => {
                let text = fit(s, max.min(8000.0), |t| face.width(t, size));
                face.draw(&text, size)
            }
            None => self.make(s, size.round() as i32, bold, key.3),
        };
        let m = Rc::new(m);
        self.done.insert(key, m.clone());
        m
    }

    /// Forget everything, for a new display scaling.
    pub fn reset(&mut self) {
        self.done.clear();
        for (_, f) in self.fonts.drain() {
            unsafe {
                let _ = DeleteObject(f.into());
            }
        }
    }

    fn font(&mut self, size: i32, bold: bool) -> HFONT {
        *self.fonts.entry((size, bold)).or_insert_with(|| unsafe {
            CreateFontW(
                -size,
                0,
                0,
                0,
                if bold { 600 } else { 400 },
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_TT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                0,
                w!("Segoe UI"),
            )
        })
    }

    fn make(&mut self, s: &str, size: i32, bold: bool, max: i32) -> Mask {
        let empty = Mask { w: 0, h: 0, data: Vec::new() };
        let font = self.font(size, bold);
        unsafe {
            let dc = CreateCompatibleDC(None);
            let old_font = SelectObject(dc, font.into());
            let measure = |s: &str| {
                let (t, mut size) = (wide(s), SIZE::default());
                let _ = GetTextExtentPoint32W(dc, &t[..t.len() - 1], &mut size);
                size
            };
            let text = fit(s, max as f32, |t| measure(t).cx as f32);
            let extent = measure(&text);
            let (w, h) = (extent.cx + 2, extent.cy);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let mut mask = empty;
            if w > 2 && h > 0 {
                let made = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0);
                if let Ok(bitmap) = made {
                    let old = SelectObject(dc, bitmap.into());
                    SetBkMode(dc, TRANSPARENT);
                    SetTextColor(dc, windows::Win32::Foundation::COLORREF(0xffffff));
                    let t = wide(&text);
                    let _ = TextOutW(dc, 0, 0, &t[..t.len() - 1]);
                    let _ = GdiFlush();
                    let px = std::slice::from_raw_parts(bits as *const u32, (w * h) as usize);
                    let data = px.iter().map(|p| (p >> 8) as u8).collect();
                    mask = Mask { w, h, data };
                    SelectObject(dc, old);
                    let _ = DeleteObject(bitmap.into());
                }
            }
            SelectObject(dc, old_font);
            let _ = DeleteDC(dc);
            mask
        }
    }
}
