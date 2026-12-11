//! The shape maths, with no SolidCraft in it: loops of lines and arcs in, the fitted loops and
//! the spots that changed out.
//!
//! Think of a coin the size of the bit rolled around inside the shape (where a pocket can be cut),
//! then around the outside of that (where a plug can be cut). What both rolls can reach is a shape
//! the pocket and the plug can be cut from alike.

use cavalier_contours::polyline::{PlineSource, PlineSourceMut, Polyline};
use cavalier_contours::shape_algorithms::Shape;
use std::f64::consts::PI;

pub type P = [f64; 2];

/// One curve of a sketch loop.
#[derive(Clone, Debug)]
pub enum Seg {
    Line(P, P),
    /// Counter-clockwise from `start` to `end` about `center`.
    Arc { center: P, start: P, end: P },
    Circle { center: P, radius: f64 },
    /// A curve SolidCraft gave as points (a spline or ellipse), in order.
    Points(Vec<P>),
}

/// A region: one outer loop and its holes.
#[derive(Clone, Debug)]
pub struct Region {
    pub outer: Vec<Seg>,
    pub holes: Vec<Vec<Seg>>,
}

/// How close two ends must be to count as joined (mm).
const JOIN: f64 = 1e-4;
/// A spot is listed when the outline moved more than this (mm); less is lost in the wood.
pub const MOVED: f64 = 0.05;

fn dist(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// A curve as vertices from its start up to (not including) its end, each with the bulge to the next.
fn pieces(s: &Seg) -> (Vec<(P, f64)>, P) {
    match s {
        Seg::Line(a, b) => (vec![(*a, 0.0)], *b),
        Seg::Arc { center, start, end } => {
            let a0 = (start[1] - center[1]).atan2(start[0] - center[0]);
            let a1 = (end[1] - center[1]).atan2(end[0] - center[0]);
            let mut sweep = a1 - a0;
            while sweep <= 0.0 {
                sweep += 2.0 * PI;
            }
            // (a bulge is for less than a full turn; split big arcs in two)
            if sweep > PI {
                let r = dist(*center, *start);
                let mid = a0 + sweep / 2.0;
                let m = [center[0] + r * mid.cos(), center[1] + r * mid.sin()];
                let b = (sweep / 8.0).tan();
                (vec![(*start, b), (m, b)], *end)
            } else {
                (vec![(*start, (sweep / 4.0).tan())], *end)
            }
        }
        Seg::Circle { center, radius } => {
            let a = [center[0] + radius, center[1]];
            let b = [center[0] - radius, center[1]];
            (vec![(a, 1.0), (b, 1.0)], a)
        }
        Seg::Points(p) => (p[..p.len() - 1].iter().map(|q| (*q, 0.0)).collect(), *p.last().unwrap()),
    }
}

/// The same pieces run the other way.
fn reversed(v: &[(P, f64)], end: P) -> (Vec<(P, f64)>, P) {
    let mut pts: Vec<P> = v.iter().map(|x| x.0).collect();
    pts.push(end);
    let mut out = Vec::new();
    for i in (1..pts.len()).rev() {
        out.push((pts[i], -v[i - 1].1));
    }
    (out, pts[0])
}

/// Joins a loop's curves end to end into one closed polyline (any order, either direction).
pub fn chain(segs: &[Seg]) -> Result<Polyline<f64>, String> {
    let mut left: Vec<(Vec<(P, f64)>, P)> = segs.iter().map(pieces).collect();
    if left.is_empty() {
        return Err("an empty loop".into());
    }
    let (first, mut at) = left.remove(0);
    let start = first[0].0;
    let mut verts = first;
    while !left.is_empty() {
        let next = left.iter().position(|(v, e)| dist(v[0].0, at) < JOIN || dist(*e, at) < JOIN);
        let Some(i) = next else {
            return Err(format!("the outline is open near ({:.2}, {:.2})", at[0], at[1]));
        };
        let (v, e) = left.remove(i);
        let (v, e) = if dist(v[0].0, at) < JOIN { (v, e) } else { reversed(&v, e) };
        verts.extend(v);
        at = e;
    }
    if dist(at, start) > JOIN {
        return Err(format!("the outline is open near ({:.2}, {:.2})", at[0], at[1]));
    }
    let mut p = Polyline::new_closed();
    for (q, b) in verts {
        p.add(q[0], q[1], b);
    }
    // (drops repeated points and points in the middle of a straight run)
    Ok(p.remove_redundant(JOIN).unwrap_or(p))
}

/// Regions as one shape: outer loops counter-clockwise, holes clockwise.
pub fn shape_of(regions: &[Region]) -> Result<Shape<f64>, String> {
    let mut all = Vec::new();
    for r in regions {
        let mut o = chain(&r.outer)?;
        if o.area() < 0.0 {
            o.invert_direction_mut();
        }
        all.push(o);
        for h in &r.holes {
            let mut h = chain(h)?;
            if h.area() > 0.0 {
                h.invert_direction_mut();
            }
            all.push(h);
        }
    }
    Ok(Shape::from_plines(all))
}

/// How closely outlines follow their curves (mm): arcs become short lines no farther than this
/// from the true arc, which is far below anything a router or the wood can show.
pub const TOL: f64 = 0.002;

type Contour = Vec<[f64; 2]>;

/// A loop as points, its arcs in short lines within `TOL`.
fn flatten(p: &Polyline<f64>) -> Contour {
    let mut out = Vec::new();
    for (a, b) in p.iter_segments() {
        out.push([a.x, a.y]);
        if a.bulge.abs() > 1e-12 {
            let (c, r) = arc_center([a.x, a.y], [b.x, b.y], a.bulge);
            let sweep = 4.0 * a.bulge.atan();
            let per = 2.0 * (1.0 - (TOL / r).min(1.0)).acos();
            let n = (sweep.abs() / per.max(1e-3)).ceil().max(1.0) as usize;
            let a0 = (a.y - c[1]).atan2(a.x - c[0]);
            for i in 1..n {
                let t = a0 + sweep * i as f64 / n as f64;
                out.push([c[0] + r * t.cos(), c[1] + r * t.sin()]);
            }
        }
    }
    out
}

/// Drops points that lie within `tol` of the line through their neighbours (Douglas-Peucker on a
/// closed loop).
fn simplify(pts: &[[f64; 2]], tol: f64) -> Contour {
    let n = pts.len();
    if n < 4 {
        return pts.to_vec();
    }
    fn keep_between(pts: &[[f64; 2]], a: usize, b: usize, tol: f64, keep: &mut [bool]) {
        let n = pts.len();
        let (pa, pb) = (pts[a], pts[b % n]);
        let (dx, dy) = (pb[0] - pa[0], pb[1] - pa[1]);
        let len = dx.hypot(dy);
        let (mut best, mut at) = (0.0, a);
        for i in a + 1..b {
            let q = pts[i];
            let d = if len < 1e-12 { (q[0] - pa[0]).hypot(q[1] - pa[1]) } else { ((q[0] - pa[0]) * dy - (q[1] - pa[1]) * dx).abs() / len };
            if d > best {
                best = d;
                at = i;
            }
        }
        if best > tol {
            keep[at] = true;
            keep_between(pts, a, at, tol, keep);
            keep_between(pts, at, b, tol, keep);
        }
    }
    // split the loop at its first point and the point farthest from it
    let far = (1..n).max_by(|&i, &j| dist(pts[i], pts[0]).partial_cmp(&dist(pts[j], pts[0])).unwrap()).unwrap();
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[far] = true;
    keep_between(pts, 0, far, tol, &mut keep);
    keep_between(pts, far, n, tol, &mut keep);
    (0..n).filter(|&i| keep[i]).map(|i| pts[i]).collect()
}

/// The loops as i_overlay shapes: each outer loop followed by the holes inside it.
fn to_shapes(s: &Shape<f64>) -> Vec<Vec<Contour>> {
    use cavalier_contours::core::math::Vector2;
    let mut shapes: Vec<Vec<Contour>> = s.ccw_plines.iter().map(|p| vec![simplify(&flatten(&p.polyline), TOL / 2.0)]).collect();
    for h in &s.cw_plines {
        let v = h.polyline.at(0);
        let owner = s.ccw_plines.iter().position(|o| o.polyline.winding_number(Vector2::new(v.x, v.y)) != 0);
        if let Some(i) = owner {
            shapes[i].push(simplify(&flatten(&h.polyline), TOL / 2.0));
        }
    }
    shapes
}

fn from_shapes(shapes: &[Vec<Contour>]) -> Shape<f64> {
    let mut plines = Vec::new();
    for c in shapes.iter().flatten() {
        let mut c = simplify(c, TOL / 2.0);
        // (no hair-thin spike where the outline doubles back on itself: SolidCraft wouldn't see a
        // closed shape)
        despike(&mut c);
        // (nor two points on top of each other: SolidCraft refuses a line of no length)
        c.dedup_by(|b, a| dist(*a, *b) < 1e-3);
        while c.len() > 1 && dist(c[0], c[c.len() - 1]) < 1e-3 {
            c.pop();
        }
        if c.len() < 3 {
            continue;
        }
        let mut p = Polyline::new_closed();
        for q in &c {
            p.add(q[0], q[1], 0.0);
        }
        plines.push(p);
    }
    Shape::from_plines(plines)
}

/// Removes points where the outline turns straight back on itself, until there are none.
fn despike(c: &mut Contour) {
    loop {
        let n = c.len();
        if n < 4 {
            return;
        }
        let back = (0..n).find(|&i| {
            let (a, b, d) = (c[(i + n - 1) % n], c[i], c[(i + 1) % n]);
            let (u, v) = ([b[0] - a[0], b[1] - a[1]], [d[0] - b[0], d[1] - b[1]]);
            let len = u[0].hypot(u[1]) * v[0].hypot(v[1]);
            len > 0.0 && (u[0] * v[0] + u[1] * v[1]) / len < -0.99
        });
        match back {
            Some(i) => {
                c.remove(i);
            }
            None => return,
        }
    }
}

/// Pieces smaller than this are left out of the changes (mm²): a sliver nobody could see.
const SPECK: f64 = 0.0005;
/// Pieces thinner than this are left out too (mm): a change the wood can't show.
const THIN: f64 = 0.02;

/// What the fit takes away (the parts the bit can't make) and what it fills in, each as a shape,
/// biggest pieces first.
pub fn changes(original: &Shape<f64>, fitted: &Shape<f64>) -> (Vec<Polyline<f64>>, Vec<Polyline<f64>>) {
    use i_overlay::core::fill_rule::FillRule;
    use i_overlay::core::overlay_rule::OverlayRule;
    use i_overlay::float::single::SingleFloatOverlay;
    let (a, b) = (to_shapes(original), to_shapes(fitted));
    let pieces = |rule: OverlayRule| -> Vec<Polyline<f64>> {
        let out = a.overlay(&b, rule, FillRule::NonZero);
        // (a piece's typical thickness: twice its area over its outline's length)
        let thick = |p: &Polyline<f64>| 2.0 * p.area().abs() / p.path_length().max(1e-9);
        let mut p: Vec<Polyline<f64>> = loops(&from_shapes(&out)).filter(|p| p.area().abs() >= SPECK && thick(p) >= THIN).cloned().collect();
        p.sort_by(|x, y| y.area().abs().partial_cmp(&x.area().abs()).unwrap());
        p
    };
    (pieces(OverlayRule::Difference), pieces(OverlayRule::InverseDifference))
}

/// Grows (positive) or shrinks (negative) the shapes by `d`, rounding every corner it makes.
fn grow(shapes: &[Vec<Contour>], d: f64) -> Vec<Vec<Contour>> {
    use i_overlay::mesh::float::outline::offset::OutlineOffset;
    use i_overlay::mesh::float::style::{LineJoin, OutlineStyle};
    // round joins in steps whose chords stay within TOL of the true arc
    let step = 2.0 * (1.0 - (TOL / d.abs()).min(1.0)).acos();
    let style = OutlineStyle::new(d).line_join(LineJoin::Round(step.clamp(0.01, 0.5)));
    shapes.to_vec().outline(&style)
}

/// The x-extent of a shape's outlines.
pub fn extent(s: &Shape<f64>) -> (f64, f64) {
    let (mut x0, mut x1) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in loops(s) {
        for v in p.iter_vertexes() {
            x0 = x0.min(v.x);
            x1 = x1.max(v.x);
        }
    }
    (x0, x1)
}

/// The plug: the shape mirrored left to right (it goes in face down), made `gap` smaller all round,
/// and set beside `drawing` (the x-extent of the whole drawing it came from) with room between.
/// Every layer of one drawing is mirrored about the same line, so the plugs keep the pockets'
/// layout: an inner layer's plug lands inside its outer layer's plug.
pub fn plug(s: &Shape<f64>, gap: f64, drawing: (f64, f64)) -> Shape<f64> {
    let (x0, x1) = drawing;
    let width = x1 - x0;
    // mirrored about the drawing's right edge, so it lands beside it, then moved on a little more
    let shift = width.max(1.0) * 0.1 + 5.0;
    let mirror = |p: &Polyline<f64>| -> Polyline<f64> {
        let mut q = Polyline::new_closed();
        for v in p.iter_vertexes() {
            q.add(2.0 * x1 - v.x + shift, v.y, -v.bulge);
        }
        // (a mirror turns a loop the other way round; turn it back)
        q.invert_direction_mut();
        q
    };
    let flipped = Shape::from_plines(loops(s).map(mirror).collect::<Vec<_>>());
    if gap > 0.0 {
        from_shapes(&grow(&to_shapes(&flipped), -gap))
    } else {
        flipped
    }
}

/// The shape both the pocket and the plug can be cut from with a bit of radius `r`: what a bit
/// rolling inside can reach, then what a bit rolling round the outside of that can leave.
pub fn fit(s: &Shape<f64>, r: f64) -> Shape<f64> {
    if r <= 0.0 {
        return s.clone();
    }
    let pocket = grow(&grow(&to_shapes(s), -r), r);
    from_shapes(&grow(&grow(&pocket, r), -r))
}

pub fn loops(s: &Shape<f64>) -> impl Iterator<Item = &Polyline<f64>> {
    s.ccw_plines.iter().chain(s.cw_plines.iter()).map(|p| &p.polyline)
}

pub fn area(s: &Shape<f64>) -> f64 {
    loops(s).map(|p| p.area()).sum()
}

fn inside(s: &Shape<f64>, q: P) -> bool {
    let w: i32 = loops(s).map(|p| p.winding_number(cavalier_contours::core::math::Vector2::new(q[0], q[1]))).sum();
    w != 0
}

/// Finds how far points are from a shape's outline, looking only at nearby segments.
struct Nearest<'a> {
    loops: Vec<(&'a Polyline<f64>, static_aabb2d_index::StaticAABB2DIndex<f64>)>,
    /// Farther than this counts as this far (mm).
    reach: f64,
}

impl<'a> Nearest<'a> {
    fn new(s: &'a Shape<f64>, reach: f64) -> Self {
        Nearest { loops: loops(s).map(|p| (p, p.create_aabb_index())).collect(), reach }
    }

    fn distance(&self, q: P) -> f64 {
        use cavalier_contours::core::math::Vector2;
        let v = Vector2::new(q[0], q[1]);
        let mut best = self.reach;
        for (p, index) in &self.loops {
            let n = p.vertex_count();
            for i in index.query(q[0] - best, q[1] - best, q[0] + best, q[1] + best) {
                let c = cavalier_contours::polyline::seg_closest_point(p.at(i), p.at((i + 1) % n), v, 1e-9);
                best = best.min((c.x - q[0]).hypot(c.y - q[1]));
            }
        }
        best
    }
}

/// What changed at one spot.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// A point or outside corner rounded off (the plug can't keep it sharp).
    Point,
    /// An inside corner rounded (the pocket can't cut it sharp).
    Corner,
    /// A part narrower than the bit, trimmed away.
    Thin,
    /// A gap narrower than the bit, filled in.
    Gap,
    /// A hole smaller than the bit, filled in.
    Hole,
    /// A whole piece too small to cut, left out.
    Lost,
}

#[derive(Clone, Debug)]
pub struct Spot {
    pub kind: Kind,
    /// Where the outline moved most.
    pub at: P,
    /// How far it moved there (mm).
    pub moved: f64,
}

impl Spot {
    pub fn describe(&self) -> &'static str {
        match self.kind {
            Kind::Point => "Outside corner rounded",
            Kind::Corner => "Inside corner rounded",
            Kind::Thin => "Too thin: trimmed",
            Kind::Gap => "Gap too narrow: filled",
            Kind::Hole => "Hole too small: filled",
            Kind::Lost => "Piece too small: left out",
        }
    }
}

/// Points along a loop about `step` apart, arcs included.
fn samples(p: &Polyline<f64>, step: f64) -> Vec<P> {
    let mut out = Vec::new();
    for seg in p.iter_segments() {
        let (a, b) = (seg.0, seg.1);
        let chord = (b.x - a.x).hypot(b.y - a.y);
        if a.bulge.abs() < 1e-12 {
            let n = (chord / step).ceil().max(1.0) as usize;
            for i in 0..n {
                let t = i as f64 / n as f64;
                out.push([a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t]);
            }
        } else {
            let (c, r) = arc_center([a.x, a.y], [b.x, b.y], a.bulge);
            let sweep = 4.0 * a.bulge.atan();
            let a0 = (a.y - c[1]).atan2(a.x - c[0]);
            let n = ((r * sweep.abs()) / step).ceil().max(1.0) as usize;
            for i in 0..n {
                let t = a0 + sweep * i as f64 / n as f64;
                out.push([c[0] + r * t.cos(), c[1] + r * t.sin()]);
            }
        }
    }
    out
}

/// At most `max` points evenly spaced along a loop (the even spacing SolidCraft's smooth fit
/// asks for), at least every 0.02 mm apart.
fn even(p: &Polyline<f64>, max: usize) -> Vec<P> {
    let dense = samples(p, 0.005);
    let mut along = vec![0.0];
    for i in 1..dense.len() {
        along.push(along[i - 1] + dist(dense[i - 1], dense[i]));
    }
    let total = along[along.len() - 1] + dist(dense[dense.len() - 1], dense[0]);
    let n = ((total / 0.02) as usize).clamp(3, max);
    let mut out = Vec::with_capacity(n);
    let mut j = 0;
    for k in 0..n {
        let s = total * k as f64 / n as f64;
        while j + 1 < along.len() && along[j + 1] <= s {
            j += 1;
        }
        let (a, b, la, lb) = if j + 1 < along.len() {
            (dense[j], dense[j + 1], along[j], along[j + 1])
        } else {
            (dense[j], dense[0], along[j], total)
        };
        let t = if lb > la { (s - la) / (lb - la) } else { 0.0 };
        out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
    }
    out
}

/// The centre and radius of the arc from `a` to `b` with this bulge (tan of a quarter of its sweep).
fn arc_center(a: P, b: P, bulge: f64) -> (P, f64) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let chord = dx.hypot(dy);
    // from the chord's middle, along its left normal
    let d = chord * (1.0 - bulge * bulge) / (4.0 * bulge);
    let c = [(a[0] + b[0]) / 2.0 - dy / chord * d, (a[1] + b[1]) / 2.0 + dx / chord * d];
    (c, (a[0] - c[0]).hypot(a[1] - c[1]))
}

/// The spots where the fitted shape differs from the original, walking each original loop.
pub fn spots(original: &Shape<f64>, fitted: &Shape<f64>, r: f64) -> Vec<Spot> {
    let step = (r / 8.0).clamp(0.02, 0.5);
    // (a spot that moved farther than this is far enough to sort; its exact distance doesn't matter)
    let near = Nearest::new(fitted, (4.0 * r).max(1.0));
    let far = Nearest::new(fitted, f64::MAX / 4.0);
    let mut found = Vec::new();
    for (pl, is_hole) in original
        .ccw_plines
        .iter()
        .map(|p| (&p.polyline, false))
        .chain(original.cw_plines.iter().map(|p| (&p.polyline, true)))
    {
        let pts = samples(pl, step);
        let mut moved: Vec<f64> = pts.iter().map(|q| near.distance(*q)).collect();
        // Points that moved past the reach all read the same; measure those fully, so a mark goes
        // on the tip of a long trimmed part, not anywhere along it.
        for (i, m) in moved.iter_mut().enumerate() {
            if *m >= near.reach {
                *m = far.distance(pts[i]);
            }
        }
        // a loop with nothing left near it went entirely
        if moved.iter().all(|m| *m > MOVED) && moved.iter().cloned().fold(f64::INFINITY, f64::min) > r * 0.5 {
            let (i, m) = moved.iter().cloned().enumerate().fold((0, 0.0), |b, (i, m)| if m > b.1 { (i, m) } else { b });
            let kind = if is_hole { Kind::Hole } else { Kind::Lost };
            let c = centroid(pl);
            found.push(Spot { kind, at: if is_hole { c } else { pts[i] }, moved: m });
            continue;
        }
        // runs of moved samples, wrapping round the loop's start
        let n = pts.len();
        let Some(calm) = (0..n).find(|&i| moved[i] <= MOVED) else { continue };
        let mut run: Vec<usize> = Vec::new();
        for k in 1..=n {
            let i = (calm + k) % n;
            if moved[i] > MOVED {
                run.push(i);
            } else if !run.is_empty() {
                found.push(spot_of(&run, &pts, &moved, fitted, r, step));
                run.clear();
            }
        }
    }
    merge(found, (2.0 * r).max(1.0))
}

/// One mark for changes closer together than `apart`: the one that moved most, keeping the
/// clearer description when a narrow part or gap is among them.
fn merge(mut spots: Vec<Spot>, apart: f64) -> Vec<Spot> {
    let weight = |s: &Spot| match s.kind {
        Kind::Point | Kind::Corner => 0,
        _ => 1,
    };
    spots.sort_by(|a, b| (weight(b), b.moved).partial_cmp(&(weight(a), a.moved)).unwrap());
    let mut kept: Vec<Spot> = Vec::new();
    for s in spots {
        if !kept.iter().any(|k| dist(k.at, s.at) < apart) {
            kept.push(s);
        }
    }
    kept
}

fn spot_of(run: &[usize], pts: &[P], moved: &[f64], fitted: &Shape<f64>, r: f64, step: f64) -> Spot {
    let &top = run.iter().max_by(|a, b| moved[**a].partial_cmp(&moved[**b]).unwrap()).unwrap();
    let at = pts[top];
    let m = moved[top];
    // the original outline sticking out past the fitted one: material the plug can't keep
    let removed = !inside(fitted, at);
    // The corner's angle, seen at the bit's scale: rounding a corner of that angle moves its tip
    // r(1/sin(θ/2) - 1). Moving much more than that means a part or a gap narrower than the bit.
    let n = pts.len();
    let k = ((r / step).round() as usize).clamp(1, (n / 3).max(1));
    let (a, b) = (pts[(top + n - k) % n], pts[(top + k) % n]);
    let (u, w) = ([a[0] - at[0], a[1] - at[1]], [b[0] - at[0], b[1] - at[1]]);
    let cos = (u[0] * w[0] + u[1] * w[1]) / (u[0].hypot(u[1]) * w[0].hypot(w[1])).max(1e-12);
    let half = cos.clamp(-1.0, 1.0).acos() / 2.0;
    let corner = r * (1.0 / half.sin().max(1e-6) - 1.0);
    let narrow = m > corner * 1.25 + 0.05;
    let kind = match (removed, narrow) {
        (true, false) => Kind::Point,
        (true, true) => Kind::Thin,
        (false, false) => Kind::Corner,
        (false, true) => Kind::Gap,
    };
    Spot { kind, at, moved: m }
}

fn centroid(p: &Polyline<f64>) -> P {
    let pts = samples(p, 0.1);
    let n = pts.len() as f64;
    [pts.iter().map(|q| q[0]).sum::<f64>() / n, pts.iter().map(|q| q[1]).sum::<f64>() / n]
}

/// One sketch call that draws part of the result.
#[derive(Clone, Debug, PartialEq)]
pub enum Draw {
    /// Straight lines through these points, in one call.
    Lines(Vec<P>),
    /// An arc from `start` to `end` about `center`, clockwise or not.
    Arc { center: P, start: P, end: P, clockwise: bool },
    /// A whole loop as one smooth curve through these points (closed).
    Smooth(Vec<P>),
}

/// How to draw a shape's loops in at most `budget` calls: exact lines and arcs when they fit,
/// otherwise each loop as one smooth curve within a hair of the exact outline.
pub fn plan(s: &Shape<f64>, budget: usize) -> Vec<Draw> {
    plan_loops(&loops(s).collect::<Vec<_>>(), budget)
}

/// The same for loose loops.
pub fn plan_loops(all: &[&Polyline<f64>], budget: usize) -> Vec<Draw> {
    let mut exact = Vec::new();
    for p in all.iter().copied() {
        let mut run: Vec<P> = Vec::new();
        for (a, b) in p.iter_segments() {
            let (pa, pb) = ([a.x, a.y], [b.x, b.y]);
            if a.bulge.abs() < 1e-12 {
                if run.is_empty() {
                    run.push(pa);
                }
                run.push(pb);
            } else {
                if !run.is_empty() {
                    exact.push(Draw::Lines(std::mem::take(&mut run)));
                }
                let (center, _) = arc_center(pa, pb, a.bulge);
                exact.push(Draw::Arc { center, start: pa, end: pb, clockwise: a.bulge < 0.0 });
            }
        }
        if !run.is_empty() {
            exact.push(Draw::Lines(run));
        }
    }
    if exact.len() <= budget {
        return exact;
    }
    all.iter()
        .map(|p| Draw::Smooth(even(p, 9000)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn poly(pts: &[P]) -> Vec<Seg> {
        (0..pts.len()).map(|i| Seg::Line(pts[i], pts[(i + 1) % pts.len()])).collect()
    }

    fn knife() -> Region {
        let pts = [
            [0., 0.], [120., 0.], [150., 12.], [120., 22.], [0., 22.], [0., 18.], [-6., 18.], [-6., 12.5],
            [-6.8, 12.5], [-6.8, 18.], [-60., 18.], [-62., 11.], [-60., 4.], [-6., 4.], [-6., 0.],
        ];
        let hole = |x: f64| vec![Seg::Circle { center: [x, 11.], radius: 1.2 }];
        Region { outer: poly(&pts), holes: vec![hole(-20.), hole(-40.)] }
    }

    #[test]
    fn chains_curves_given_in_any_order_and_direction() {
        let mut segs = poly(&[[0., 0.], [10., 0.], [10., 10.], [0., 10.]]);
        segs.swap(0, 2);
        if let Seg::Line(a, b) = segs[1] {
            segs[1] = Seg::Line(b, a);
        }
        let p = chain(&segs).unwrap();
        assert!((p.area().abs() - 100.0).abs() < 1e-9);
    }

    #[test]
    fn an_open_outline_says_where() {
        let segs = vec![Seg::Line([0., 0.], [10., 0.]), Seg::Line([10., 0.], [10., 10.])];
        assert!(chain(&segs).unwrap_err().contains("open"));
    }

    #[test]
    fn arcs_keep_their_shape() {
        // a half disc: a 180° arc and its diameter
        let segs = vec![Seg::Arc { center: [0., 0.], start: [5., 0.], end: [-5., 0.] }, Seg::Line([-5., 0.], [5., 0.])];
        let p = chain(&segs).unwrap();
        assert!((p.area().abs() - PI * 12.5).abs() < 1e-6);
    }

    #[test]
    fn the_knife_is_fitted_and_its_problems_found() {
        let s = shape_of(&[knife()]).unwrap();
        let r = 1.5;
        let f = fit(&s, r);
        // fitting again changes nothing: the result really can be cut both ways
        let again = spots(&f, &fit(&f, r), r);
        assert!(again.is_empty(), "{again:?}");
        let found = spots(&s, &f, r);
        let count = |k: Kind| found.iter().filter(|x| x.kind == k).count();
        assert_eq!(count(Kind::Hole), 2, "{found:?}");
        assert_eq!(count(Kind::Gap), 1, "{found:?}");
        assert!(count(Kind::Point) >= 1, "{found:?}");
        // the blade's tip is among the rounded points
        assert!(found.iter().any(|x| x.kind == Kind::Point && x.at[0] > 145.0), "{found:?}");
    }

    #[test]
    fn a_shape_the_bit_can_cut_needs_nothing() {
        // a rounded rectangle with corners bigger than the bit
        let r = 3.0;
        let s = shape_of(&[Region { outer: poly(&[[0., 0.], [40., 0.], [40., 20.], [0., 20.]]), holes: vec![] }]).unwrap();
        let rounded = fit(&s, 4.0);
        assert!(spots(&rounded, &fit(&rounded, r), r).is_empty());
    }

    #[test]
    fn the_plan_draws_lines_and_arcs_that_join_up() {
        let s = shape_of(&[knife()]).unwrap();
        let f = fit(&s, 1.5);
        let steps = plan(&f, 200);
        let ends: Vec<(P, P)> = steps
            .iter()
            .map(|d| match d {
                Draw::Lines(p) => (p[0], *p.last().unwrap()),
                Draw::Arc { start, end, .. } => (*start, *end),
                Draw::Smooth(_) => unreachable!(),
            })
            .collect();
        for i in 0..ends.len() {
            let next = ends[(i + 1) % ends.len()].0;
            assert!(dist(ends[i].1, next) < 1e-9, "a gap after step {i}");
        }
        // each arc's ends sit on its circle
        for d in &steps {
            if let Draw::Arc { center, start, end, .. } = d {
                assert!((dist(*center, *start) - dist(*center, *end)).abs() < 1e-9);
            }
        }
        // too many steps for the budget: one smooth curve per loop
        assert!(matches!(plan(&f, 0)[..], [Draw::Smooth(_)]));
    }

    #[test]
    fn a_long_trimmed_tip_is_marked_at_its_end() {
        // a 40 mm spike 1 mm wide on a block: a 3 mm bit trims it; the mark goes at its far end
        let s = shape_of(&[Region { outer: poly(&[[0., 0.], [20., 0.], [20., 9.5], [60., 9.5], [60., 10.5], [20., 10.5], [20., 20.], [0., 20.]]), holes: vec![] }]).unwrap();
        let f = fit(&s, 1.5);
        let found = spots(&s, &f, 1.5);
        let tip = found.iter().find(|x| x.kind == Kind::Thin).expect("the spike is found");
        assert!(tip.at[0] > 59.0, "{tip:?}");
    }

    #[test]
    fn changes_close_together_get_one_mark() {
        let a = Spot { kind: Kind::Corner, at: [0., 0.], moved: 0.3 };
        let b = Spot { kind: Kind::Gap, at: [1., 0.], moved: 2.0 };
        let c = Spot { kind: Kind::Point, at: [10., 0.], moved: 0.5 };
        let m = merge(vec![a, b, c], 3.0);
        assert_eq!(m.len(), 2);
        assert!(m.iter().any(|s| s.kind == Kind::Gap));
    }

    #[test]
    fn the_changes_are_what_was_lost_and_what_was_filled() {
        let s = shape_of(&[knife()]).unwrap();
        let f = fit(&s, 1.5);
        let (lost, filled) = changes(&s, &f);
        let total = |v: &[Polyline<f64>]| v.iter().map(|p| p.area().abs()).sum::<f64>();
        // what's left plus what's lost, less what's filled, is the original
        let back = area(&f) + total(&lost) - total(&filled);
        assert!((back - area(&s)).abs() < 0.2, "{back} vs {}", area(&s));
        // the slot and the two rivet holes are among the filled pieces; the blade tip among the lost
        assert!(filled.len() >= 3 && !lost.is_empty());
        assert!(lost.iter().any(|p| p.iter_vertexes().any(|v| v.x > 149.0)));
    }

    #[test]
    fn the_plug_is_mirrored_beside_the_pocket_and_smaller_by_the_gap() {
        // an L: its foot points right; the plug's must point left
        let s = shape_of(&[Region { outer: poly(&[[0., 0.], [30., 0.], [30., 10.], [10., 10.], [10., 40.], [0., 40.]]), holes: vec![] }]).unwrap();
        let p = plug(&s, 0.0, extent(&s));
        let xs: Vec<f64> = loops(&p).flat_map(|l| l.iter_vertexes().map(|v| v.x).collect::<Vec<_>>()).collect();
        let (lo, hi) = (xs.iter().cloned().fold(f64::INFINITY, f64::min), xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max));
        assert!(lo > 30.0, "beside the pocket, not on it: {lo}");
        assert!((hi - lo - 30.0).abs() < 1e-9);
        assert!((area(&p) - area(&s)).abs() < 1e-9, "same size");
        assert!(area(&p) > 0.0, "still counter-clockwise");
        // the tall part (x 0..10 in the pocket) is at the right end of the plug
        assert!(loops(&p).flat_map(|l| l.iter_vertexes().map(|v| (v.x, v.y)).collect::<Vec<_>>()).any(|(x, y)| (x - hi).abs() < 1e-9 && (y - 40.0).abs() < 1e-9));
        // with a gap it's smaller all round: 0.1 mm off each side
        let g = plug(&s, 0.1, extent(&s));
        let shrink = area(&s) - area(&g);
        let perimeter = 2.0 * (30.0 + 40.0);
        assert!((shrink - 0.1 * perimeter).abs() < 0.5, "{shrink}");
    }

    #[test]
    fn an_inner_layers_plug_lands_inside_the_outer_plug() {
        let sq = |a: f64, b: f64| shape_of(&[Region { outer: poly(&[[a, a], [b, a], [b, b], [a, b]]), holes: vec![] }]).unwrap();
        let (outer, inner) = (sq(0.0, 40.0), sq(10.0, 20.0));
        let drawing = extent(&outer);
        let (po, pi) = (extent(&plug(&outer, 0.0, drawing)), extent(&plug(&inner, 0.0, drawing)));
        assert!(pi.0 > po.0 && pi.1 < po.1, "{pi:?} inside {po:?}");
        // mirrored: the inner square was left of centre, so its plug is right of centre
        assert!((pi.0 - po.0) > (po.1 - pi.1), "{pi:?} in {po:?}");
    }

    #[test]
    fn hair_thin_changes_are_left_out() {
        // a shape whose edge bends a hair inward: the fit straightens it by microns, nothing to show
        let s = shape_of(&[Region { outer: poly(&[[0., 0.], [20., 0.], [20., 10.], [10., 9.995], [0., 10.]]), holes: vec![] }]).unwrap();
        let f = fit(&s, 1.0);
        let (lost, filled) = changes(&s, &f);
        assert!(lost.iter().chain(filled.iter()).all(|p| 2.0 * p.area().abs() / p.path_length() >= THIN));
    }

    #[test]
    fn spikes_are_removed() {
        let mut c = vec![[0., 0.], [10., 0.], [10., 5.], [10.001, 5.002], [10., 5.0001], [10., 10.], [0., 10.]];
        despike(&mut c);
        // the spike's tip is gone; nothing turns back any more
        assert!(!c.contains(&[10.001, 5.002]), "{c:?}");
    }

    #[test]
    fn arc_centres_are_on_the_correct_side() {
        // a quarter turn counter-clockwise from (1,0) to (0,1) about the origin
        let b = (PI / 2.0 / 4.0).tan();
        let (c, r) = arc_center([1., 0.], [0., 1.], b);
        assert!(dist(c, [0., 0.]) < 1e-12 && (r - 1.0).abs() < 1e-12);
        // three quarters of a turn the same way: the centre is the same point
        let b = (3.0 * PI / 2.0 / 4.0).tan();
        let (c, _) = arc_center([1., 0.], [0., -1.], b);
        assert!(dist(c, [0., 0.]) < 1e-12, "{c:?}");
    }
}
