//! Splines drawn through points, followed the way SolidCraft draws them: a cubic through every
//! point, parameterised by the chord lengths between them, with no bend at its two ends (a
//! "natural" spline), or, when closed, as smooth where it closes as anywhere else.
//!
//! Each span comes out as one cubic Bézier, `[a, a + t0/3, b - t1/3, b]`, with
//! `t0 = chord - (2 M(i) + M(i+1)) h²/6` and `t1 = chord + (M(i) + 2 M(i+1)) h²/6`, where `M` are
//! the second derivatives at the points and `h` the chord length.

use crate::shape::P;

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1]]
}
fn mul(a: P, k: f64) -> P {
    [a[0] * k, a[1] * k]
}
fn len(a: P) -> f64 {
    a[0].hypot(a[1])
}

/// The cubic Bézier spans through `points`; `closed` joins the last point back to the first.
pub fn beziers(points: &[P], closed: bool) -> Vec<[P; 4]> {
    let mut p = points.to_vec();
    // a closed spline's last point is its first
    if closed && p.len() > 2 && len(sub(p[0], p[p.len() - 1])) > 1e-9 {
        p.push(p[0]);
    }
    let spans = p.len().saturating_sub(1);
    if spans == 0 {
        return Vec::new();
    }
    let h: Vec<f64> = p.windows(2).map(|w| len(sub(w[1], w[0])).max(1e-9)).collect();
    let slope = |i: usize| mul(sub(p[i + 1], p[i]), 1.0 / h[i]);
    // second derivatives at each point (index = point; a closed spline's last is its first)
    let m: Vec<P> = if closed && spans >= 3 {
        let mut m = cyclic(&h, &(0..spans).map(|i| mul(sub(slope(i), slope((i + spans - 1) % spans)), 6.0)).collect::<Vec<_>>());
        m.push(m[0]);
        m
    } else if spans >= 2 {
        let inner = natural(&h, &(1..spans).map(|i| mul(sub(slope(i), slope(i - 1)), 6.0)).collect::<Vec<_>>());
        let mut m = vec![[0.0; 2]];
        m.extend(inner);
        m.push([0.0; 2]);
        m
    } else {
        vec![[0.0; 2]; 2]
    };
    (0..spans)
        .map(|i| {
            let (a, b, hh) = (p[i], p[i + 1], h[i] * h[i] / 6.0);
            let chord = sub(b, a);
            let t0 = sub(chord, mul(add(mul(m[i], 2.0), m[i + 1]), hh));
            let t1 = add(chord, mul(add(m[i], mul(m[i + 1], 2.0)), hh));
            [a, add(a, mul(t0, 1.0 / 3.0)), sub(b, mul(t1, 1.0 / 3.0)), b]
        })
        .collect()
}

/// The inner second derivatives of a natural spline (Thomas algorithm).
fn natural(h: &[f64], rhs: &[P]) -> Vec<P> {
    let n = rhs.len();
    let mut diag: Vec<f64> = (0..n).map(|i| 2.0 * (h[i] + h[i + 1])).collect();
    let mut r = rhs.to_vec();
    for i in 1..n {
        let w = h[i] / diag[i - 1];
        diag[i] -= w * h[i];
        r[i] = sub(r[i], mul(r[i - 1], w));
    }
    let mut x = vec![[0.0; 2]; n];
    for i in (0..n).rev() {
        let next = if i + 1 < n { mul(x[i + 1], h[i + 1]) } else { [0.0; 2] };
        x[i] = mul(sub(r[i], next), 1.0 / diag[i]);
    }
    x
}

/// The second derivatives of a closed spline: row i is
/// `h(i-1) M(i-1) + 2 (h(i-1) + h(i)) M(i) + h(i) M(i+1) = rhs(i)`, wrapping round
/// (Sherman–Morrison on the corner terms).
fn cyclic(h: &[f64], rhs: &[P]) -> Vec<P> {
    let n = rhs.len();
    let prev = |i: usize| h[(i + n - 1) % n];
    let (a, c) = (prev(0), h[n - 1]); // the corners: row 0 to M(n-1), row n-1 to M(0)
    let gamma = -2.0 * (prev(0) + h[0]);
    let diag: Vec<f64> = (0..n)
        .map(|i| {
            let d = 2.0 * (prev(i) + h[i]);
            if i == 0 {
                d - gamma
            } else if i == n - 1 {
                d - a * c / gamma
            } else {
                d
            }
        })
        .collect();
    // the tridiagonal part: below row i is h(i-1), above is h(i)
    let solve = |b: &[P]| -> Vec<P> {
        let mut d = diag.clone();
        let mut r = b.to_vec();
        for i in 1..n {
            let w = h[i - 1] / d[i - 1];
            d[i] -= w * h[i - 1];
            r[i] = sub(r[i], mul(r[i - 1], w));
        }
        let mut x = vec![[0.0; 2]; n];
        for i in (0..n).rev() {
            let next = if i + 1 < n { mul(x[i + 1], h[i]) } else { [0.0; 2] };
            x[i] = mul(sub(r[i], next), 1.0 / d[i]);
        }
        x
    };
    let y = solve(rhs);
    let mut u = vec![[0.0; 2]; n];
    u[0] = [gamma; 2];
    u[n - 1] = [c; 2];
    let z = solve(&u);
    // v = (1, 0, …, 0, a / gamma)
    let vy = add(y[0], mul(y[n - 1], a / gamma));
    let vz = add(z[0], mul(z[n - 1], a / gamma));
    (0..n)
        .map(|i| [y[i][0] - z[i][0] * vy[0] / (1.0 + vz[0]), y[i][1] - z[i][1] * vy[1] / (1.0 + vz[1])])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(b: &[P; 4], t: f64) -> P {
        let s = 1.0 - t;
        let k = [s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t];
        [0, 1].map(|j| (0..4).map(|i| b[i][j] * k[i]).sum())
    }
    fn d1(b: &[P; 4], t: f64) -> P {
        let s = 1.0 - t;
        [0, 1].map(|j| 3.0 * (s * s * (b[1][j] - b[0][j]) + 2.0 * s * t * (b[2][j] - b[1][j]) + t * t * (b[3][j] - b[2][j])))
    }
    fn d2(b: &[P; 4], t: f64) -> P {
        let s = 1.0 - t;
        [0, 1].map(|j| 6.0 * (s * (b[2][j] - 2.0 * b[1][j] + b[0][j]) + t * (b[3][j] - 2.0 * b[2][j] + b[1][j])))
    }
    fn near(a: P, b: P, e: f64) -> bool {
        len(sub(a, b)) < e
    }

    /// Smooth (same direction and bend, per unit length) where two spans meet.
    fn joins_smoothly(s: &[[P; 4]], i: usize, j: usize, h0: f64, h1: f64) {
        assert!(near(at(&s[i], 1.0), at(&s[j], 0.0), 1e-9));
        assert!(near(mul(d1(&s[i], 1.0), 1.0 / h0), mul(d1(&s[j], 0.0), 1.0 / h1), 1e-9), "slope at {i}/{j}");
        assert!(near(mul(d2(&s[i], 1.0), 1.0 / (h0 * h0)), mul(d2(&s[j], 0.0), 1.0 / (h1 * h1)), 1e-9), "bend at {i}/{j}");
    }

    #[test]
    fn it_passes_through_every_point_smoothly_with_straight_ends() {
        let p = [[0.0, 0.0], [10.0, 5.0], [20.0, 0.0], [30.0, 8.0], [33.0, 20.0]];
        let s = beziers(&p, false);
        assert_eq!(s.len(), 4);
        let h: Vec<f64> = p.windows(2).map(|w| len(sub(w[1], w[0]))).collect();
        for i in 0..3 {
            joins_smoothly(&s, i, i + 1, h[i], h[i + 1]);
        }
        assert!(len(d2(&s[0], 0.0)) < 1e-9 && len(d2(&s[3], 1.0)) < 1e-9, "no bend at the ends");
    }

    #[test]
    fn a_closed_one_is_smooth_where_it_closes() {
        let p = [[0.0, 0.0], [10.0, -2.0], [14.0, 9.0], [5.0, 13.0], [-3.0, 6.0]];
        let s = beziers(&p, true);
        assert_eq!(s.len(), 5);
        let mut q = p.to_vec();
        q.push(p[0]);
        let h: Vec<f64> = q.windows(2).map(|w| len(sub(w[1], w[0]))).collect();
        for i in 0..5 {
            joins_smoothly(&s, i, (i + 1) % 5, h[i], h[(i + 1) % 5]);
        }
    }

    #[test]
    fn points_on_a_line_give_the_line() {
        let s = beziers(&[[0.0, 0.0], [1.0, 1.0], [3.0, 3.0]], false);
        assert!(s.iter().flatten().all(|p| (p[0] - p[1]).abs() < 1e-12));
    }
}
