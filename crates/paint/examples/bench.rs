//! Time to paint one dock frame while magnified: 18 icons, 125% scaling.
use std::time::Instant;
use taranga_paint::*;

fn main() {
    let (w, h) = (1700, 230);
    let mut px = vec![0u32; (w * h) as usize];
    let icon = Image::new(256, 256, (0..256 * 256).map(|i| 0xff000000 | i as u32).collect());
    let wall = (0..240 * 135).map(|i| 0xff000000 | i as u32 * 7).collect();
    let back = Backdrop::new(240, 135, wall, (1920, 1080), Color::BLACK.alpha(0.3), 1.4, true);
    let strip = back.strip(0, 800, w, h);
    let mut times: Vec<f32> = (0..300)
        .map(|_| {
            let t = Instant::now();
            let mut c = Canvas::new(&mut px, w, h);
            c.clear();
            let r = Rect::new(120.0, 135.0, 1440.0, 82.0);
            c.shadow(r, 24.0, 24.0, 8.0, Color::BLACK.alpha(0.35));
            c.glass(r, 24.0, &strip);
            c.outline(r.grow(1.0), 25.0, 1.0, Color::BLACK.alpha(0.3));
            c.gradient(r, 24.0, Color::WHITE.alpha(0.1), Color::WHITE.alpha(0.0));
            c.rim(r, 24.0, 1.0, Color::WHITE.alpha(0.4), Color::WHITE.alpha(0.1));
            for i in 0..18 {
                let s = if (7..11).contains(&i) { 95.0 } else { 62.0 };
                c.image(&icon, Rect::new(130.3 + i as f32 * 78.0, 205.4 - s, s, s), 1.0);
            }
            t.elapsed().as_secs_f32() * 1000.0
        })
        .collect();
    times.sort_by(f32::total_cmp);
    println!("median {:.2} ms, 99% {:.2} ms", times[150], times[297]);
}
