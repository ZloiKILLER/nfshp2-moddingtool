//! Numbers as numpy reckons them.

/// The sum of a row: in halves, eights at the bottom.
pub fn sum(a: &[f64]) -> f64 {
    let n = a.len();
    if n < 8 {
        return a.iter().fold(-0.0, |s, x| s + x);
    }
    if n <= 128 {
        let mut r: [f64; 8] = a[..8].try_into().unwrap();
        let whole = n - n % 8;
        a[8..whole].chunks_exact(8).for_each(|c| r.iter_mut().zip(c).for_each(|(r, x)| *r += x));
        let s = ((r[0] + r[1]) + (r[2] + r[3])) + ((r[4] + r[5]) + (r[6] + r[7]));
        return a[whole..].iter().fold(s, |s, x| s + x);
    }
    let half = n / 2 - (n / 2) % 8;
    sum(&a[..half]) + sum(&a[half..])
}
pub fn mean(a: &[f64]) -> f64 {
    sum(a) / a.len() as f64
}
/// The mean of a by the weights w.
pub fn average(a: impl IntoIterator<Item = f64>, w: &[f64]) -> f64 {
    sum(&a.into_iter().zip(w).map(|(a, w)| a * w).collect::<Vec<_>>()) / sum(w)
}
/// The middle one; None of none.
pub fn median(a: impl IntoIterator<Item = f64>) -> Option<f64> {
    let mut a: Vec<f64> = a.into_iter().collect();
    a.sort_by(f64::total_cmp);
    let n = a.len();
    match n {
        0 => None,
        _ if n % 2 == 1 => Some(a[n / 2]),
        _ => Some((a[n / 2 - 1] + a[n / 2]) / 2.0),
    }
}
/// The value q (0..1) of the way up; None of none.
pub fn percentile(a: impl IntoIterator<Item = f64>, q: f64) -> Option<f64> {
    let mut a: Vec<f64> = a.into_iter().collect();
    a.sort_by(f64::total_cmp);
    let at = a.len().checked_sub(1)? as f64 * q;
    let (i, t) = (at.floor() as usize, at - at.floor());
    let (lo, hi) = (a[i], a[(i + 1).min(a.len() - 1)]);
    Some(if t < 0.5 { lo + (hi - lo) * t } else { hi - (hi - lo) * (1.0 - t) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_middle_and_the_way_up() {
        assert_eq!(median([]), None);
        assert_eq!(median([3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(median([4.0, 1.0, 2.0, 3.0]), Some(2.5));
        assert_eq!(percentile([], 0.5), None);
        assert_eq!(percentile([5.0], 0.99), Some(5.0));
        assert_eq!(percentile([1.0, 3.0], 0.25), Some(1.5));
        assert_eq!(percentile([3.0, 1.0, 2.0], 1.0), Some(3.0));
    }
}
