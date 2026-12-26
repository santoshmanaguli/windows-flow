//! Draws the program icon: `cargo run -p taranga-paint --example icon -- crates/shell/taranga.ico`
use taranga_paint::*;

fn main() -> std::io::Result<()> {
    let path = std::env::args().nth(1).expect("where to write the .ico");
    let sizes = [16, 24, 32, 48, 64, 128, 256];
    let (mut head, mut body) = (vec![0u8, 0, 1, 0, sizes.len() as u8, 0], Vec::new());
    for s in sizes {
        let mut px = vec![0u32; (s * s) as usize];
        let mut c = Canvas::new(&mut px, s, s);
        let f = s as f32;
        let r = Rect::new(0.0, 0.0, f, f).grow(-f * 0.04);
        c.gradient(r, f * 0.22, Color::rgb(0x3f63d8), Color::rgb(0x16b3a6));
        logo(&mut c, (f / 2.0, f / 2.0), f * 0.62, Color::WHITE);

        let start = 6 + 16 * sizes.len() + body.len();
        let size = 40 + s * s * 4 + (s + 31) / 32 * 4 * s;
        head.extend([s as u8, s as u8, 0, 0, 1, 0, 32, 0]);
        head.extend((size as u32).to_le_bytes());
        head.extend((start as u32).to_le_bytes());
        for v in [40, s, s * 2, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
            body.extend(v.to_le_bytes());
        }
        // Bottom row first, straight alpha, then an empty mask.
        for row in px.chunks(s as usize).rev() {
            for p in row {
                let a = p >> 24;
                let u = |v: u32| (v * 255 / a.max(1)).min(255) as u8;
                body.extend([u(p & 255), u(p >> 8 & 255), u(p >> 16 & 255), a as u8]);
            }
        }
        body.resize(body.len() + ((s + 31) / 32 * 4 * s) as usize, 0);
    }
    head.extend(body);
    std::fs::write(path, head)
}
