//! Months as a grid of days.

pub fn days_in(year: i32, month: u32) -> u32 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Day of the week, 0 is Sunday.
pub fn weekday(year: i32, month: u32, day: u32) -> u32 {
    // Sakamoto's method: the year starts in March, so leap days come last.
    const SHIFT: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if month < 3 { year - 1 } else { year };
    let d = y + y / 4 - y / 100 + y / 400 + SHIFT[month as usize - 1] + day as i32;
    d.rem_euclid(7) as u32
}

/// The month `by` months away.
pub fn shift(year: i32, month: u32, by: i32) -> (i32, u32) {
    let m = year * 12 + month as i32 - 1 + by;
    (m.div_euclid(12), m.rem_euclid(12) as u32 + 1)
}

/// Six weeks that contain the month, as (year, month, day); `first` is the weekday that
/// starts a week.
pub fn grid(year: i32, month: u32, first: u32) -> Vec<(i32, u32, u32)> {
    let lead = (weekday(year, month, 1) + 7 - first) % 7;
    let (py, pm) = shift(year, month, -1);
    let (ny, nm) = shift(year, month, 1);
    let before = (0..lead).map(|i| (py, pm, days_in(py, pm) - lead + 1 + i));
    let these = (1..=days_in(year, month)).map(|d| (year, month, d));
    before.chain(these).chain((1..=14).map(|d| (ny, nm, d))).take(42).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_days() {
        assert_eq!(weekday(2026, 12, 26), 6);
        assert_eq!(weekday(2027, 1, 1), 5);
        assert_eq!(weekday(2000, 2, 29), 2);
        assert_eq!((days_in(2028, 2), days_in(2100, 2), days_in(2000, 2)), (29, 28, 29));
    }

    #[test]
    fn a_grid_is_whole_weeks_without_gaps() {
        for first in 0..7 {
            for m in 0..400 {
                let (y, mo) = shift(2000, 1, m);
                let g = grid(y, mo, first);
                assert_eq!(g.len(), 42);
                assert!(g.contains(&(y, mo, 1)) && g.contains(&(y, mo, days_in(y, mo))));
                for (i, d) in g.iter().enumerate() {
                    assert_eq!(weekday(d.0, d.1, d.2), (first + i as u32) % 7, "{d:?}");
                }
            }
        }
    }

    #[test]
    fn months_roll_over_years() {
        assert_eq!(shift(2026, 12, 1), (2027, 1));
        assert_eq!(shift(2026, 1, -1), (2025, 12));
        assert_eq!(shift(2026, 5, -29), (2023, 12));
    }
}
