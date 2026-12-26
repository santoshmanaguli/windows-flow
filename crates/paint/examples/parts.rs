use std::time::Instant;
use taranga_paint::*;
fn main() {
    let (w, h) = (2100, 300);
    let mut px = vec![0u32; (w * h) as usize];
    let icon = Image::new(256, 256, (0..256 * 256).map(|i| 0xff000000 | i as u32).collect());
    let wall: Vec<u32> = (0..240 * 135).map(|i| 0xff000000 | i as u32 * 7).collect();
    let back = Backdrop::new(240, 135, &wall, (2400, 1350), |c| c.at_most(120.0));
    let strip = back.strip(0, 1000, w, h);
    let r = Rect::new(150., 170., 1800., 110.);
    let mut c = Canvas::new(&mut px, w, h);
    let mut go = |n: &str, f: &mut dyn FnMut(&mut Canvas)| {
        let mut v: Vec<f32> = (0..100)
            .map(|_| {
                let t = Instant::now();
                f(&mut c);
                t.elapsed().as_secs_f32() * 1000.
            })
            .collect();
        v.sort_by(f32::total_cmp);
        println!("{n} {:.2}", v[50]);
    };
    go("clear", &mut |c| c.clear());
    go("shadow", &mut |c| c.shadow(r, 38., 24., 8., Color::BLACK.alpha(0.35)));
    go("glass", &mut |c| c.glass(r, 38., &strip));
    go("outline", &mut |c| c.outline(r.grow(1.), 39., 1., Color::BLACK.alpha(0.3)));
    go("gradient", &mut |c| c.gradient(r, 38., Color::WHITE.alpha(0.1), Color::WHITE.alpha(0.0)));
    go("rim", &mut |c| c.rim(r, 38., 1., Color::WHITE.alpha(0.4), Color::WHITE.alpha(0.1)));
    go("icons", &mut |c| {
        for i in 0..18 {
            let s = if (7..11).contains(&i) { 125. } else { 80. };
            c.image(&icon, Rect::new(160.3 + i as f32 * 100., 260.4 - s, s, s), 1.0)
        }
    });
}
