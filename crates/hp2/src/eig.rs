//! Eigenvectors of a small symmetric matrix, by LAPACK's own steps (dsytd2, dsteqr): the signs of the vectors are then the
//! ones numpy gives, and what is sorted along them comes in the same order.

/// The eigenvalues of `a` (n rows of n; the lower half is read), rising, and the vectors: v[row][k] of the k-th.
pub fn eigh<const N: usize>(mut a: [[f64; N]; N]) -> ([f64; N], [[f64; N]; N]) {
    let (mut d, mut e, mut tau) = ([0.0; N], [0.0; N], [0.0; N]);
    // to three diagonals (dsytd2, UPLO = L)
    for i in 0..N.saturating_sub(1) {
        let below = (i + 2..N).map(|r| a[r][i] * a[r][i]).sum::<f64>().sqrt();
        let alpha = a[i + 1][i];
        let mut t = 0.0;
        e[i] = alpha;
        if below != 0.0 {
            let beta = -length(alpha, below).copysign(alpha);
            t = (beta - alpha) / beta;
            (i + 2..N).for_each(|r| a[r][i] *= 1.0 / (alpha - beta));
            e[i] = beta;
            a[i + 1][i] = 1.0;
            let v: [f64; N] = std::array::from_fn(|r| if r > i { a[r][i] } else { 0.0 });
            // (dsymv, ddot, daxpy, dsyr2: in their order, or a grey picture's axis turns round)
            let mut w = [0.0; N];
            for c in i + 1..N {
                let tv = t * v[c];
                let mut under = 0.0;
                w[c] += tv * a[c][c];
                for r in c + 1..N {
                    w[r] += tv * a[r][c];
                    under += a[r][c] * v[r];
                }
                w[c] += t * under;
            }
            let half = -0.5 * t * (i + 1..N).map(|r| w[r] * v[r]).sum::<f64>();
            (i + 1..N).for_each(|r| w[r] += half * v[r]);
            for c in i + 1..N {
                for r in c..N {
                    a[r][c] = a[r][c] - v[c] * w[r] - w[c] * v[r];
                }
            }
            a[i + 1][i] = e[i];
        }
        d[i] = a[i][i];
        tau[i] = t;
    }
    d[N - 1] = a[N - 1][N - 1];
    let mut z: [[f64; N]; N] = std::array::from_fn(|r| std::array::from_fn(|c| (r == c) as u8 as f64));
    steqr(&mut d, &mut e, &mut z);
    // back from three diagonals: the reflections in turn (dormtr)
    for i in (0..N.saturating_sub(1)).rev() {
        let v: [f64; N] = std::array::from_fn(|r| if r == i + 1 { 1.0 } else if r > i { a[r][i] } else { 0.0 });
        for c in 0..N {
            let s = tau[i] * (i + 1..N).map(|r| v[r] * z[r][c]).sum::<f64>();
            (i + 1..N).for_each(|r| z[r][c] -= v[r] * s);
        }
    }
    (d, z)
}

/// The long side of two (dlapy2).
fn length(a: f64, b: f64) -> f64 {
    let (w, z) = (a.abs().max(b.abs()), a.abs().min(b.abs()));
    if z == 0.0 { w } else { w * (1.0 + (z / w).powi(2)).sqrt() }
}
/// A plane rotation (dlartg).
fn rotation(f: f64, g: f64) -> (f64, f64, f64) {
    if g == 0.0 {
        (1.0, 0.0, f)
    } else if f == 0.0 {
        (0.0, 1f64.copysign(g), g.abs())
    } else {
        let d = (f * f + g * g).sqrt();
        let r = d.copysign(f);
        (f.abs() / d, g / r, r)
    }
}

/// The two eigenvalues of [[a, b], [b, c]] and the vector of the first (dlaev2).
fn two(a: f64, b: f64, c: f64) -> (f64, f64, f64, f64) {
    let (sm, df, tb) = (a + c, a - c, b + b);
    let (adf, ab) = (df.abs(), tb.abs());
    let (most, least) = if a.abs() > c.abs() { (a, c) } else { (c, a) };
    let rt = if adf > ab {
        adf * (1.0 + (ab / adf).powi(2)).sqrt()
    } else if adf < ab {
        ab * (1.0 + (adf / ab).powi(2)).sqrt()
    } else {
        ab * 2f64.sqrt()
    };
    let (rt1, rt2, s1) = if sm < 0.0 {
        let r = 0.5 * (sm - rt);
        (r, (most / r) * least - (b / r) * b, -1)
    } else if sm > 0.0 {
        let r = 0.5 * (sm + rt);
        (r, (most / r) * least - (b / r) * b, 1)
    } else {
        (0.5 * rt, -0.5 * rt, 1)
    };
    let (cs, s2) = if df >= 0.0 { (df + rt, 1) } else { (df - rt, -1) };
    let (mut cs1, mut sn1) = if cs.abs() > ab {
        let ct = -tb / cs;
        let sn = 1.0 / (1.0 + ct * ct).sqrt();
        (ct * sn, sn)
    } else if ab == 0.0 {
        (1.0, 0.0)
    } else {
        let tn = -cs / tb;
        let c = 1.0 / (1.0 + tn * tn).sqrt();
        (c, tn * c)
    };
    if s1 == s2 {
        (cs1, sn1) = (-sn1, cs1);
    }
    (rt1, rt2, cs1, sn1)
}

/// The columns j and j + 1 of z turned (a step of dlasr).
fn turn<const N: usize>(z: &mut [[f64; N]; N], j: usize, c: f64, s: f64) {
    for row in z {
        let t = row[j + 1];
        row[j + 1] = c * t - s * row[j];
        row[j] = s * t + c * row[j];
    }
}

/// Three diagonals to one (dsteqr with its vectors).
fn steqr<const N: usize>(d: &mut [f64; N], e: &mut [f64; N], z: &mut [[f64; N]; N]) {
    let eps = f64::EPSILON / 2.0;
    let (eps2, tiny) = (eps * eps, f64::MIN_POSITIVE);
    let (mut start, mut left) = (0, N * 30);
    while start < N && left > 0 {
        if start > 0 {
            e[start - 1] = 0.0;
        }
        let mut m = start;
        while m < N - 1 {
            let t = e[m].abs();
            if t == 0.0 || t <= d[m].abs().sqrt() * d[m + 1].abs().sqrt() * eps {
                e[m] = 0.0;
                break;
            }
            m += 1;
        }
        let (mut l, mut end) = (start as isize, m as isize);
        start = m + 1;
        if l == end {
            continue;
        }
        if d[end as usize].abs() < d[l as usize].abs() {
            (l, end) = (end, l);
        }
        if end > l {
            while l <= end {
                let lo = l as usize;
                let small = |m: &usize| e[*m] * e[*m] <= (eps2 * d[*m].abs()) * d[m + 1].abs() + tiny;
                let m = (lo..end as usize).find(small).unwrap_or(end as usize);
                if (m as isize) < end {
                    e[m] = 0.0;
                }
                if m == lo {
                    l += 1;
                    continue;
                }
                if m == lo + 1 {
                    let (r1, r2, c, s) = two(d[lo], e[lo], d[lo + 1]);
                    turn(z, lo, c, s);
                    (d[lo], d[lo + 1], e[lo]) = (r1, r2, 0.0);
                    l += 2;
                    continue;
                }
                if left == 0 {
                    break;
                }
                left -= 1;
                let mut p = d[lo];
                let mut g = (d[lo + 1] - p) / (2.0 * e[lo]);
                g = d[m] - p + e[lo] / (g + length(g, 1.0).copysign(g));
                let (mut s, mut c, mut turns) = (1.0, 1.0, Vec::with_capacity(N));
                p = 0.0;
                for i in (lo..m).rev() {
                    let (f, b) = (s * e[i], c * e[i]);
                    let r;
                    (c, s, r) = rotation(g, f);
                    if i != m - 1 {
                        e[i + 1] = r;
                    }
                    g = d[i + 1] - p;
                    let r = (d[i] - g) * s + 2.0 * c * b;
                    p = s * r;
                    d[i + 1] = g + p;
                    g = c * r - b;
                    turns.push((i, c, -s));
                }
                turns.into_iter().for_each(|(i, c, s)| turn(z, i, c, s));
                d[lo] -= p;
                e[lo] = g;
            }
        } else {
            while l >= end {
                let hi = l as usize;
                let small = |m: &usize| e[m - 1] * e[m - 1] <= (eps2 * d[*m].abs()) * d[m - 1].abs() + tiny;
                let m = (end as usize + 1..=hi).rev().find(small).unwrap_or(end as usize);
                if m as isize > end {
                    e[m - 1] = 0.0;
                }
                if m == hi {
                    l -= 1;
                    continue;
                }
                if m + 1 == hi {
                    let (r1, r2, c, s) = two(d[hi - 1], e[hi - 1], d[hi]);
                    turn(z, hi - 1, c, s);
                    (d[hi - 1], d[hi], e[hi - 1]) = (r1, r2, 0.0);
                    l -= 2;
                    continue;
                }
                if left == 0 {
                    break;
                }
                left -= 1;
                let mut p = d[hi];
                let mut g = (d[hi - 1] - p) / (2.0 * e[hi - 1]);
                g = d[m] - p + e[hi - 1] / (g + length(g, 1.0).copysign(g));
                let (mut s, mut c, mut turns) = (1.0, 1.0, Vec::with_capacity(N));
                p = 0.0;
                for i in m..hi {
                    let (f, b) = (s * e[i], c * e[i]);
                    let r;
                    (c, s, r) = rotation(g, f);
                    if i != m {
                        e[i - 1] = r;
                    }
                    g = d[i] - p;
                    let r = (d[i + 1] - g) * s + 2.0 * c * b;
                    p = s * r;
                    d[i] = g + p;
                    g = c * r - b;
                    turns.push((i, c, s));
                }
                turns.into_iter().for_each(|(i, c, s)| turn(z, i, c, s));
                d[hi] -= p;
                e[hi - 1] = g;
            }
        }
    }
    for i in 0..N {
        let k = (i..N).fold(i, |k, j| if d[j] < d[k] { j } else { k });
        if k != i {
            d.swap(i, k);
            z.iter_mut().for_each(|r| r.swap(i, k));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Values and signs as numpy 2 gives them.
    #[test]
    fn the_vectors_have_numpys_signs() {
        let rows: Vec<Vec<f64>> = serde_json::from_str(include_str!("../../../golden/eigh.json")).unwrap();
        assert!(rows.len() > 100);
        for r in rows {
            let a: [[f64; 4]; 4] = std::array::from_fn(|i| std::array::from_fn(|j| r[4 * i + j]));
            let (w, v) = eigh(a);
            for k in 0..4 {
                assert!((w[k] - r[16 + k]).abs() <= 1e-9 * r[19].abs(), "{w:?} {r:?}");
            }
            for i in 0..4 {
                assert!((v[i][3] - r[20 + i]).abs() < 1e-6, "{v:?} {r:?}");
            }
        }
    }
}
