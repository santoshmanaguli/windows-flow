//! Two or more windows side by side that share the whole screen, as in Split View.

/// Left, top, right, bottom.
pub type Box = [i32; 4];

/// The windows that stand side by side from one end of the screen to the other, from left to
/// right; empty if there is a gap. `all` has the front one first. `free` is the space between
/// the bar and the dock: windows that fill only that count as well.
pub fn side_by_side(all: &[Box], screen: Box, free: Box, slack: i32) -> Vec<usize> {
    let near = |a: i32, b: i32| (a - b).abs() <= slack;
    let mut row: Vec<usize> = Vec::new();
    for (i, w) in all.iter().enumerate() {
        let tall =
            (near(w[1], screen[1]) || near(w[1], free[1])) && (near(w[3], screen[3]) || near(w[3], free[3]));
        let whole = w[2] - w[0] >= screen[2] - screen[0] - slack;
        // Behind one that is in the row already.
        let hidden = row.iter().any(|r| w[0] < all[*r][2] - slack && w[2] > all[*r][0] + slack);
        if tall && !whole && !hidden && w[2] - w[0] > 4 * slack {
            row.push(i);
        }
    }
    row.sort_by_key(|i| all[*i][0]);
    let mut x = screen[0];
    for i in &row {
        if !near(all[*i][0], x) {
            return Vec::new();
        }
        x = all[*i][2];
    }
    if row.len() < 2 || !near(x, screen[2]) {
        row.clear();
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Box = [0, 0, 1920, 1080];
    const FREE: Box = [0, 36, 1920, 1000];

    fn row(all: &[Box]) -> Vec<usize> {
        side_by_side(all, SCREEN, FREE, 12)
    }

    #[test]
    fn halves_and_thirds_below_the_bar_or_on_the_whole_screen() {
        assert_eq!(row(&[[718, 36, 1920, 1080], [0, 36, 718, 1080]]), [1, 0]);
        assert_eq!(row(&[[0, 0, 960, 1080], [960, 0, 1920, 1080]]), [0, 1]);
        assert_eq!(row(&[[0, 36, 640, 1000], [1280, 36, 1920, 1000], [640, 36, 1280, 1000]]), [0, 2, 1]);
    }

    #[test]
    fn others_in_front_or_behind_do_not_matter() {
        let all = [[300, 200, 900, 700], [0, 0, 960, 1080], [955, 0, 1920, 1080], [500, 0, 1400, 1080]];
        assert_eq!(row(&all), [1, 2]);
    }

    #[test]
    fn one_alone_or_with_a_gap_is_none() {
        assert!(row(&[[0, 36, 960, 1000]]).is_empty());
        assert!(row(&[[0, 36, 900, 1000], [960, 36, 1920, 1000]]).is_empty());
        assert!(row(&[[0, 36, 960, 1000], [960, 36, 1920, 600]]).is_empty());
        assert!(row(&[SCREEN]).is_empty());
        assert!(row(&[]).is_empty());
    }
}
