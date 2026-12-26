//! Mission Control's arrangement: every window whole, none over another, as large as fits.

/// Left, top, right, bottom.
pub type Area = [f32; 4];

/// Where each of `windows` goes inside `room`, with `gap` between them.
pub fn spread(windows: &[Area], room: Area, gap: f32) -> Vec<Area> {
    let n = windows.len();
    if n == 0 {
        return Vec::new();
    }
    let size =
        |i: usize| ((windows[i][2] - windows[i][0]).max(1.0), (windows[i][3] - windows[i][1]).max(1.0));
    let (wide, high) = (room[2] - room[0], room[3] - room[1]);
    // Try each number of rows, and keep the one that shrinks the windows least.
    let mut best: (f32, Vec<Vec<usize>>) = (0.0, Vec::new());
    for rows in 1..=n {
        // Windows keep their rough places: upper ones in upper rows, left ones at the left.
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|a, b| (windows[*a][1] + windows[*a][3]).total_cmp(&(windows[*b][1] + windows[*b][3])));
        let mut lines: Vec<Vec<usize>> = Vec::new();
        let mut rest = &order[..];
        for r in 0..rows {
            let take = rest.len().div_ceil(rows - r);
            let (line, later) = rest.split_at(take);
            let mut line = line.to_vec();
            line.sort_by(|a, b| {
                (windows[*a][0] + windows[*a][2]).total_cmp(&(windows[*b][0] + windows[*b][2]))
            });
            lines.push(line);
            rest = later;
        }
        let tall: f32 = lines.iter().map(|l| l.iter().map(|i| size(*i).1).fold(0.0, f32::max)).sum();
        let mut scale = ((high - gap * (rows - 1) as f32) / tall).min(1.0);
        for l in &lines {
            let sum: f32 = l.iter().map(|i| size(*i).0).sum();
            scale = scale.min((wide - gap * (l.len() - 1) as f32) / sum);
        }
        if scale > best.0 {
            best = (scale, lines);
        }
    }
    let (scale, lines) = best;
    let mut out = vec![room; n];
    let heights: Vec<f32> =
        lines.iter().map(|l| l.iter().map(|i| size(*i).1 * scale).fold(0.0, f32::max)).collect();
    let used = heights.iter().sum::<f32>() + gap * (lines.len().max(1) - 1) as f32;
    let mut y = room[1] + (high - used) / 2.0;
    for (l, h) in lines.iter().zip(&heights) {
        let sum = l.iter().map(|i| size(*i).0 * scale).sum::<f32>() + gap * (l.len() - 1) as f32;
        let mut x = room[0] + (wide - sum) / 2.0;
        for i in l {
            let (w, own) = (size(*i).0 * scale, size(*i).1 * scale);
            let top = y + (h - own) / 2.0;
            out[*i] = [x, top, x + w, top + own];
            x += w + gap;
        }
        y += h + gap;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_overlaps_and_all_is_inside() {
        let room = [20.0, 40.0, 1900.0, 900.0];
        for n in 1..=24 {
            let windows: Vec<Area> = (0..n)
                .map(|i| {
                    let (x, y) = ((i * 137 % 900) as f32, (i * 71 % 500) as f32);
                    [x, y, x + 300.0 + (i * 211 % 1100) as f32, y + 200.0 + (i * 97 % 700) as f32]
                })
                .collect();
            let all = spread(&windows, room, 24.0);
            for (i, a) in all.iter().enumerate() {
                assert!(a[0] >= room[0] - 0.5 && a[1] >= room[1] - 0.5, "{n} {a:?}");
                assert!(a[2] <= room[2] + 0.5 && a[3] <= room[3] + 0.5, "{n} {a:?}");
                let (old, new) = (&windows[i], a);
                let shape = |r: &Area| (r[2] - r[0]) / (r[3] - r[1]);
                assert!((shape(old) - shape(new)).abs() < 0.01);
                for b in &all[..i] {
                    let apart =
                        a[0] >= b[2] - 0.5 || b[0] >= a[2] - 0.5 || a[1] >= b[3] - 0.5 || b[1] >= a[3] - 0.5;
                    assert!(apart, "{n}: {a:?} {b:?}");
                }
            }
        }
        assert!(spread(&[], room, 9.0).is_empty());
    }

    #[test]
    fn never_enlarges() {
        let all = spread(&[[5.0, 5.0, 105.0, 55.0]], [0.0, 0.0, 1000.0, 800.0], 20.0);
        assert_eq!((all[0][2] - all[0][0], all[0][3] - all[0][1]), (100.0, 50.0));
    }
}
