//! Inlay Fit: checks an inlay shape against a router bit and makes a version that both the
//! pocket and the plug can be cut from.
//!
//! The host side is behind `Runner`, so everything here runs in tests against a fake host or the
//! real SolidCraft CLI.

pub mod bits;
pub mod fit_spline;
pub mod shape;

use bits::Bit;
use serde_json::{json, Value};
use cavalier_contours::shape_algorithms::Shape;
use shape::{Region, Seg, P};
use std::collections::BTreeMap;

pub trait Runner {
    fn run(&mut self, command: &str, args: Value) -> Result<Value, String>;
}

/// A refusal tied to one dialog field: "field: why".
fn field(name: &str, why: impl std::fmt::Display) -> String {
    format!("{name}: {why}")
}

/// The picked bit's id ("custom" for a custom bit) and the field it's in: the size list of the
/// chosen Bit type.
fn bit_id(v: &Value) -> Result<(&str, &'static str), String> {
    let kind = v.get("kind").and_then(Value::as_str).unwrap_or("inch");
    if kind == "custom" {
        return Ok(("custom", "kind"));
    }
    let &(_, list, default) = bits::KINDS.iter().find(|(k, _, _)| *k == kind).ok_or_else(|| field("kind", format!("unknown bit type {kind}")))?;
    Ok((v.get(list).and_then(Value::as_str).unwrap_or(default), list))
}

/// Settings saved by 0.4.8 and earlier name the bit in one "bit" field: put it in the new fields.
pub fn upgrade(v: &mut Value) {
    let Some(obj) = v.as_object_mut() else { return };
    let Some(id) = obj.remove("bit") else { return };
    let id = id.as_str().unwrap_or("");
    match bits::kind_of(id).and_then(|k| bits::KINDS.iter().find(|(kk, _, _)| *kk == k)) {
        Some(&(kind, list, _)) => {
            obj.insert("kind".into(), json!(kind));
            obj.insert(list.into(), json!(id));
        }
        None => {
            obj.insert("kind".into(), json!("custom"));
        }
    }
}

/// The bit the dialog describes.
pub fn bit_of(v: &Value) -> Result<Bit, String> {
    let (id, list) = bit_id(v)?;
    if id != "custom" {
        return bits::preset(id).ok_or_else(|| field(list, format!("unknown bit {id}")));
    }
    let num = |k: &str, d: f64| v.get(k).and_then(Value::as_f64).unwrap_or(d);
    if v.get("bit_type").and_then(Value::as_str) == Some("tapered") {
        let tip_radius = num("tip_radius", 0.25);
        let angle = num("angle", 5.0);
        if !(tip_radius > 0.0) {
            return Err(field("tip_radius", "must be more than 0"));
        }
        if !(angle > 0.0 && angle < 45.0) {
            return Err(field("angle", "must be between 0 and 45°"));
        }
        Ok(Bit::Tapered { tip_radius, angle })
    } else {
        let diameter = num("diameter", 3.175);
        if !(diameter > 0.0) {
            return Err(field("diameter", "must be more than 0"));
        }
        Ok(Bit::Flat { diameter })
    }
}

/// The bit's short name: a listed bit's own, else its size.
pub fn bit_name(v: &Value, bit: &Bit) -> String {
    let id = bit_id(v).map(|(id, _)| id).unwrap_or("");
    bits::preset_name(id).map(String::from).unwrap_or_else(|| bit.label())
}

/// The radius to round to: the bit's radius at the inlay's depth, plus any extra.
pub fn radius_of(v: &Value) -> Result<(Bit, f64), String> {
    let bit = bit_of(v)?;
    let depth = v.get("depth").and_then(Value::as_f64).unwrap_or(3.0);
    let extra = v.get("extra").and_then(Value::as_f64).unwrap_or(0.0).max(0.0);
    let r = bit.radius_at(depth) + extra;
    if r < 1e-3 {
        return Err(field("depth", "the bit is too fine at this depth to round anything"));
    }
    Ok((bit, r))
}

fn pt(v: &Value) -> Option<P> {
    Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?])
}

/// Points along a B-spline (control points, degree, clamped knots, optional weights), no farther
/// than `tol` from it: each span is halved until its chords hug the curve.
pub fn bspline(ctrl: &[P], degree: usize, knots: &[f64], weights: Option<&[f64]>, tol: f64) -> Vec<P> {
    let p = degree;
    let n = ctrl.len();
    let w = |i: usize| weights.map(|w| w[i]).unwrap_or(1.0);
    // de Boor on homogeneous points
    let at = |t: f64| -> P {
        let mut k = p;
        while k + 1 < n && t >= knots[k + 1] {
            k += 1;
        }
        let mut d: Vec<[f64; 3]> = (0..=p)
            .map(|j| {
                let i = k + j - p;
                [ctrl[i][0] * w(i), ctrl[i][1] * w(i), w(i)]
            })
            .collect();
        for r in 1..=p {
            for j in (r..=p).rev() {
                let i = k + j - p;
                let den = knots[i + p + 1 - r] - knots[i];
                let a = if den.abs() < 1e-15 { 0.0 } else { (t - knots[i]) / den };
                for c in 0..3 {
                    d[j][c] = (1.0 - a) * d[j - 1][c] + a * d[j][c];
                }
            }
        }
        [d[p][0] / d[p][2], d[p][1] / d[p][2]]
    };
    // how far `m` is from the chord a-b
    let off = |a: P, b: P, m: P| -> f64 {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = dx.hypot(dy);
        if len < 1e-12 {
            (m[0] - a[0]).hypot(m[1] - a[1])
        } else {
            ((m[0] - a[0]) * dy - (m[1] - a[1]) * dx).abs() / len
        }
    };
    fn halve(t0: f64, t1: f64, a: P, b: P, depth: u32, tol: f64, at: &dyn Fn(f64) -> P, off: &dyn Fn(P, P, P) -> f64, out: &mut Vec<P>) {
        let tm = (t0 + t1) / 2.0;
        let m = at(tm);
        // (two looks inside the piece, so an S-bend whose middle sits on the chord isn't missed)
        let q1 = at((t0 + tm) / 2.0);
        let q3 = at((tm + t1) / 2.0);
        let flat = off(a, b, m) < tol && off(a, b, q1) < tol && off(a, b, q3) < tol;
        if depth >= 14 || (depth >= 1 && flat) {
            out.push(a);
            return;
        }
        halve(t0, tm, a, m, depth + 1, tol, at, off, out);
        halve(tm, t1, m, b, depth + 1, tol, at, off, out);
    }
    let mut spans: Vec<f64> = knots[p..=n].to_vec();
    spans.dedup_by(|a, b| (*a - *b).abs() < 1e-15);
    let mut out = Vec::new();
    for s in spans.windows(2) {
        halve(s[0], s[1], at(s[0]), at(s[1]), 0, tol, &at, &off, &mut out);
    }
    out.push(at(spans[spans.len() - 1]));
    out
}

/// A clamped knot vector with evenly spaced inner knots (what a spline with none given uses).
fn clamped(n: usize, p: usize) -> Vec<f64> {
    let inner = n - p - 1;
    let mut k = vec![0.0; p + 1];
    k.extend((1..=inner).map(|i| i as f64 / (inner + 1) as f64));
    k.extend(vec![1.0; p + 1]);
    k
}

/// One sketch's picked profiles as regions, and the sketch's plane.
pub fn read_sketch<R: Runner>(r: &mut R, sketch: i64, indexes: &[i64]) -> Result<(Vec<Region>, Value, String), String> {
    let s = r.run("sketch.inspect", json!({"sketch": sketch}))?;
    let curves: BTreeMap<String, Value> = s["curves"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| Some((c["id"].as_str()?.to_string(), c.clone())))
        .collect();
    let seg = |id: &str| -> Result<Seg, String> {
        let c = curves.get(id).ok_or_else(|| field("shape", format!("curve {id} is missing")))?;
        let at = |k: &str| pt(&c[k]).ok_or_else(|| field("shape", format!("curve {id} has no {k}")));
        match c["type"].as_str().unwrap_or("") {
            "line" => Ok(Seg::Line(at("start_at")?, at("end_at")?)),
            "arc" => Ok(Seg::Arc { center: at("center_at")?, start: at("start_at")?, end: at("end_at")? }),
            "circle" => Ok(Seg::Circle { center: at("center_at")?, radius: c["radius"].as_f64().unwrap_or(0.0) }),
            "spline" if c["control"].as_bool() == Some(true) && !c["periodic"].as_bool().unwrap_or(false) => {
                let ctrl: Vec<P> = c["points_at"].as_array().into_iter().flatten().filter_map(pt).collect();
                let degree = (c["degree"].as_u64().unwrap_or(3) as usize).min(ctrl.len().saturating_sub(1)).max(1);
                let knots: Vec<f64> = match c["knots"].as_array() {
                    Some(k) => k.iter().filter_map(Value::as_f64).collect(),
                    None => clamped(ctrl.len(), degree),
                };
                let weights: Option<Vec<f64>> = c["weights"].as_array().map(|w| w.iter().filter_map(Value::as_f64).collect());
                if ctrl.len() < 2 || knots.len() != ctrl.len() + degree + 1 || weights.as_ref().is_some_and(|w| w.len() != ctrl.len()) {
                    return Err(field("shape", format!("spline {id} can't be read")));
                }
                Ok(Seg::Points(bspline(&ctrl, degree, &knots, weights.as_deref(), 0.002)))
            }
            // drawn through points: followed as SolidCraft draws it (when its tangent handles
            // haven't been moved; a moved handle bends it in a way not followed yet)
            "spline" if c["control"].as_bool() != Some(true) && c["tangent_handles"].as_array().is_none_or(|t| t.is_empty()) => {
                let fit: Vec<P> = c["points_at"].as_array().into_iter().flatten().filter_map(pt).collect();
                if fit.len() < 2 {
                    return Err(field("shape", format!("spline {id} can't be read")));
                }
                let mut out: Vec<P> = Vec::new();
                for b in fit_spline::beziers(&fit, c["periodic"].as_bool().unwrap_or(false)) {
                    let piece = bspline(&b, 3, &[0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0], None, 0.002);
                    out.extend(piece.into_iter().skip(usize::from(!out.is_empty())));
                }
                Ok(Seg::Points(out))
            }
            "spline" => Err(field(
                "shape",
                "it has a spline whose shape was changed by hand (moved handles or a closed control spline), which Inlay Fit can't follow yet. Redraw that curve, or reset its handles",
            )),
            other => Err(field("shape", format!("it has a curve Inlay Fit can't follow yet ({other})"))),
        }
    };
    let mut regions = Vec::new();
    for &i in indexes {
        let p = s["profiles"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|p| p["index"].as_i64() == Some(i))
            .ok_or_else(|| field("shape", "a picked shape is no longer in its sketch; pick it again"))?;
        let ids = |v: &Value| -> Vec<String> { v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect() };
        let outer = ids(&p["curves"]).iter().map(|id| seg(id)).collect::<Result<Vec<_>, _>>()?;
        let mut holes = Vec::new();
        for h in p["holes"].as_array().into_iter().flatten() {
            holes.push(ids(h).iter().map(|id| seg(id)).collect::<Result<Vec<_>, _>>()?);
        }
        regions.push(Region { outer, holes });
    }
    Ok((regions, s["world_plane"].clone(), s["name"].as_str().unwrap_or("").to_string()))
}

/// Every region of a sketch (its profiles that aren't another's hole), as one shape.
fn whole_sketch<R: Runner>(r: &mut R, sketch: i64) -> Result<(Shape<f64>, Value), String> {
    let s = r.run("sketch.inspect", json!({"sketch": sketch}))?;
    let ids = |v: &Value| -> Vec<String> {
        let mut x: Vec<String> = v.as_array().into_iter().flatten().filter_map(|c| c.as_str().map(String::from)).collect();
        x.sort();
        x
    };
    let profiles = s["profiles"].as_array().cloned().unwrap_or_default();
    let holes: Vec<Vec<String>> = profiles.iter().flat_map(|p| p["holes"].as_array().cloned().unwrap_or_default()).map(|h| ids(&h)).collect();
    let outer: Vec<i64> = profiles.iter().filter(|p| !holes.contains(&ids(&p["curves"]))).filter_map(|p| p["index"].as_i64()).collect();
    let (regions, plane, _) = read_sketch(r, sketch, &outer)?;
    Ok((shape::shape_of(&regions)?, plane))
}

/// The picked profiles, as (sketch, index).
fn picks(v: &Value) -> Vec<(i64, i64)> {
    v.get("shape")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p["sketch"].as_i64()?, p["index"].as_i64()?)))
        .collect()
}

/// Host calls a run may make (SolidCraft's default ceiling).
pub const CALLS: usize = 256;
/// The most pieces of change drawn (the biggest; the rest are slivers).
const PIECES: usize = 120;
/// Lost: red. Filled in: blue. Strong enough to tell apart from the sketch shading.
const LOST: &str = "#E0352B";
const FILLED: &str = "#1F6BFF";
/// How far the coloured areas sit above the drawing (mm), so they don't flicker against its shading.
const LIFT: f64 = 0.02;

/// Starts a new sketch on `plane`, runs `body` in it, finishes it, names it `name` and gives it
/// `color` if any.
fn in_sketch<R: Runner>(r: &mut R, plane: &Value, name: &str, color: Option<&str>, body: impl FnOnce(&mut R) -> Result<(), String>) -> Result<Value, String> {
    let made = r.run("sketch.create", json!({"plane": plane}))?;
    body(r)?;
    r.run("sketch.finish", json!({}))?;
    let id = made.get("sketch").cloned().unwrap_or(Value::Null);
    if let Some(c) = color {
        let _ = r.run("sketch.set_color", json!({"sketch": id, "color": c}));
    }
    let old = made.get("name").and_then(Value::as_str).map(String::from).or_else(|| id.as_i64().map(|i| format!("Sketch{i}")));
    if let Some(old) = old {
        // (a name is a nicety: a sketch that keeps "Sketch3" is still right)
        let _ = r.run("timeline.rename", json!({"feature": old, "name": name}));
    }
    Ok(id)
}

/// The sketch plane `plane` moved `by` mm along its normal.
fn lift(plane: &Value, by: f64) -> Value {
    let v = |k: &str| -> Option<[f64; 3]> {
        let a = plane.get(k)?.as_array()?;
        Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
    };
    let (Some(o), Some(x), Some(y)) = (v("origin"), v("x_dir"), v("y_dir")) else {
        return plane.clone();
    };
    let n = [x[1] * y[2] - x[2] * y[1], x[2] * y[0] - x[0] * y[2], x[0] * y[1] - x[1] * y[0]];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-12);
    json!({"origin": [o[0] + n[0] / len * by, o[1] + n[1] / len * by, o[2] + n[2] / len * by], "x_dir": x, "y_dir": y})
}

/// Draws the planned steps into the open sketch.
fn draw_steps<R: Runner>(r: &mut R, steps: &[shape::Draw]) -> Result<(), String> {
    for d in steps {
        match d {
            shape::Draw::Lines(p) => {
                let closed = p.len() > 2 && p[0] == *p.last().unwrap();
                let pts = if closed { &p[..p.len() - 1] } else { &p[..] };
                r.run("sketch.line", json!({"points": pts, "closed": closed}))?
            }
            shape::Draw::Arc { center, start, end, clockwise } => {
                r.run("sketch.arc.center_point", json!({"center": center, "start": start, "end": end, "clockwise": clockwise}))?
            }
            shape::Draw::Smooth(p) => {
                let pts = if p.len() > 2 && p[0] == *p.last().unwrap() { &p[..p.len() - 1] } else { &p[..] };
                r.run("sketch.spline.fit_tolerance", json!({"points": pts, "tolerance": 0.005, "periodic": true}))?
            }
        };
    }
    Ok(())
}

/// What a check makes is grouped under this name, in the timeline and the browser.
pub const PREVIEW: &str = "Inlay Fit check (safe to delete)";

/// The check in progress, kept in the design: what was picked, with what bit, and what it made.
fn record<R: Runner>(r: &mut R) -> Option<Value> {
    let doc = r.run("storage.get", json!({})).ok()?;
    doc["document"]["check"].as_object().map(|_| doc["document"]["check"].clone())
}

/// The names the timeline's features have now.
fn names_in_use<R: Runner>(r: &mut R) -> Vec<String> {
    r.run("document.inspect", json!({"timeline": true, "measure": false}))
        .map(|d| d["timeline"].as_array().into_iter().flatten().filter_map(|f| f["name"].as_str().map(String::from)).collect())
        .unwrap_or_default()
}

fn forget<R: Runner>(r: &mut R) {
    let _ = r.run("storage.patch", json!({"patch": {"check": null}}));
}

/// Takes away a check's preview (the proposed outline, the red and blue and their fills) and its
/// groups, quietly: anything already deleted by hand is simply gone.
fn clear<R: Runner>(r: &mut R, rec: &Value) {
    if let Some(g) = rec["timeline_group"].as_i64() {
        let _ = r.run("timeline.delete", json!({"groups": [g]}));
    }
    for k in ["sketch_group", "body_group"] {
        if let Some(g) = rec[k].as_i64() {
            let _ = r.run("browser.ungroup", json!({"group": g}));
        }
    }
}

/// Check: read the picked shape, fit it for the bit, and show the result as a preview: the
/// proposed outline, what's lost in red and what's filled in blue, all in one group. A check run
/// again replaces the last one.
pub fn fit<R: Runner>(r: &mut R, v: &Value) -> Result<Value, String> {
    let (bit, radius) = radius_of(v)?;
    let picked = picks(v);
    let Some(&(sketch, index)) = picked.first() else {
        return Err(field("shape", "click inside the shape to fit"));
    };
    if picked.len() > 1 {
        return Err(field("shape", "pick one outline per check; fit an inlay's inner layer in its own check"));
    }
    // One outline, whole: a shape drawn inside it (the next inlay layer) is its own check, so it
    // isn't a hole here.
    let (mut regions, plane, source_name) = read_sketch(r, sketch, &[index])?;
    regions.iter_mut().for_each(|g| g.holes.clear());
    let original = shape::shape_of(&regions).map_err(|e| field("shape", e))?;
    let fitted = shape::fit(&original, radius);
    if fitted.ccw_plines.is_empty() {
        return Err(field("shape", format!("every part of it is narrower than the bit ({} across)", bits::mm(2.0 * radius))));
    }
    if let Some(old) = record(r) {
        clear(r, &old);
    }
    let spots = shape::spots(&original, &fitted, radius);
    let tag = bit_name(v, &bit);
    let depth = v.get("depth").and_then(Value::as_f64).unwrap_or(3.0);
    let (lost, filled) = shape::changes(&original, &fitted);
    let lost: Vec<_> = lost.iter().take(PIECES).collect();
    let filled: Vec<_> = filled.iter().take(PIECES.saturating_sub(lost.len())).collect();
    // (reading and clearing, three sketches' create, finish, rename and colour, two fills with
    // their colour and name, the groups and the record)
    let room = CALLS - 32 - lost.len() - filled.len();
    let steps = shape::plan(&fitted, room);
    let fitted_sketch = in_sketch(r, &plane, &format!("Check · {}", bits::short(&tag)), None, |r| draw_steps(r, &steps))?;
    let lifted = lift(&plane, LIFT);
    let mut features = vec![fitted_sketch.clone()];
    let mut bodies: Vec<Value> = Vec::new();
    // each piece of change: its outline in a coloured sketch, filled with a flat surface in the same colour
    let mut piece_sketch = |r: &mut R, name: &str, color: &str, pieces: &[&cavalier_contours::polyline::Polyline<f64>]| -> Result<Value, String> {
        if pieces.is_empty() {
            return Ok(Value::Null);
        }
        let steps = shape::plan_loops(pieces, pieces.len());
        let id = in_sketch(r, &lifted, name, Some(color), |r| draw_steps(r, &steps))?;
        features.push(id.clone());
        // (the fill is a nicety: the outlines alone still show the change)
        if let Ok(p) = r.run("surface.patch", json!({"sketch": id})) {
            let made = p.get("created_bodies").cloned().unwrap_or(json!([]));
            let _ = r.run("appearance.assign", json!({"bodies": made, "color": color}));
            bodies.extend(made.as_array().cloned().unwrap_or_default());
            if let Some(f) = p.get("feature").cloned() {
                let _ = r.run("timeline.rename", json!({"feature": f, "name": format!("{name} fill")}));
                features.push(f);
            }
        }
        Ok(id)
    };
    let lost_sketch = piece_sketch(r, "Check · red", LOST, &lost)?;
    let filled_sketch = piece_sketch(r, "Check · blue", FILLED, &filled)?;
    // one group for all of it, in the timeline and in the browser's sketches and bodies
    let group = |reply: Result<Value, String>| reply.ok().and_then(|g| g["group"].as_i64());
    let timeline_group = group(r.run("timeline.group", json!({"name": PREVIEW, "features": features})));
    let keys: Vec<String> = features
        .iter()
        .filter(|f| [&fitted_sketch, &lost_sketch, &filled_sketch].contains(f))
        .filter_map(Value::as_i64)
        .map(|i| i.to_string())
        .collect();
    let sketch_group = group(r.run("browser.group", json!({"folder": "sketches", "name": PREVIEW, "items": keys})));
    let body_group = if bodies.is_empty() { None } else { group(r.run("browser.group", json!({"folder": "bodies", "name": PREVIEW, "items": bodies}))) };
    let area = |v: &[&cavalier_contours::polyline::Polyline<f64>]| { use cavalier_contours::polyline::PlineSource; v.iter().map(|p| p.area().abs()).sum::<f64>() };
    let shown = if bit.is_tapered() { format!("{tag} at {} deep", bits::mm(depth)) } else { tag.clone() };
    let summary = summary_of(&shown, radius, area(&lost), area(&filled));
    let rec = json!({
        "source": sketch,
        "source_name": source_name,
        "params": v,
        "bit": tag,
        "fitted": fitted_sketch,
        "parts": [lost_sketch, filled_sketch],
        "timeline_group": timeline_group,
        "sketch_group": sketch_group,
        "body_group": body_group,
        "summary": summary,
    });
    r.run("storage.patch", json!({"patch": {"check": rec}}))?;
    let changes: Vec<Value> = spots
        .iter()
        .map(|s| json!({"what": s.describe(), "at": [round(s.at[0]), round(s.at[1])], "moved_mm": round(s.moved)}))
        .collect();
    Ok(json!({
        "bit": tag,
        "radius_mm": round(radius),
        "fitted_sketch": fitted_sketch,
        "lost_sketch": lost_sketch,
        "filled_sketch": filled_sketch,
        "changes": changes,
        "summary": summary,
        "message": if spots.is_empty() {
            format!("Your bit can cut this shape as it is (rounding to {}).", bits::mm(round(radius)))
        } else {
            format!("{} spot{} changed to suit a {} radius.", spots.len(), if spots.len() == 1 { "" } else { "s" }, bits::mm(round(radius)))
        },
    }))
}

/// The panel's lines for a check, short enough not to be cut off: areas, so a finer bit shows
/// plainly smaller numbers.
fn summary_of(tag: &str, radius: f64, lost: f64, filled: f64) -> Vec<String> {
    let mm2 = |a: f64| if a < 0.1 { "<0.1 mm²".to_string() } else { format!("{:.1} mm²", a) };
    let mut out = vec![tag.to_string(), format!("Cuts {} wide", bits::mm(round(2.0 * radius)))];
    if lost + filled < 0.01 {
        out.push("Cuts this shape as it is".into());
    } else {
        out.push(format!("Red: {} too fine to cut", mm2(lost)));
        out.push(format!("Blue: {} too tight to reach", mm2(filled)));
    }
    out
}

/// The panel's lines when there's no check.
pub fn no_check() -> Vec<String> {
    vec!["No check yet".into(), "Run Inlay Fit on a shape".into()]
}

/// Apply fix: keeps the proposed outline as the shape (named for its bit), hides the original and
/// takes the preview away.
/// `opts`: `make_plug` (default yes) and `plug_gap` (mm, default 0), asked when Apply is clicked.
pub fn apply<R: Runner>(r: &mut R, opts: &Value) -> Result<Value, String> {
    let Some(rec) = record(r) else {
        return Ok(json!({"applied": null}));
    };
    let fitted = rec["fitted"].clone();
    // the red and blue go (each sketch takes its fill with it); the outline leaves the groups
    let parts: Vec<Value> = rec["parts"].as_array().cloned().unwrap_or_default().into_iter().filter(|p| !p.is_null()).collect();
    if !parts.is_empty() {
        let _ = r.run("timeline.delete", json!({"features": parts}));
    }
    let _ = r.run("timeline.move_to_group", json!({"features": [fitted]}));
    if let Some(f) = fitted.as_i64() {
        let _ = r.run("browser.move", json!({"folder": "sketches", "items": [f.to_string()]}));
    }
    clear(r, &json!({"timeline_group": null, "sketch_group": rec["sketch_group"], "body_group": rec["body_group"]}));
    if let Some(g) = rec["timeline_group"].as_i64() {
        let _ = r.run("timeline.ungroup", json!({"group": g}));
    }
    let source = rec["source_name"].as_str().filter(|s| !s.is_empty()).unwrap_or("Shape");
    let bit = rec["bit"].as_str().unwrap_or("your bit");
    let short = bits::short(bit);
    let make_plug = opts["make_plug"].as_bool().unwrap_or(true);
    let gap = opts["plug_gap"].as_f64().unwrap_or(0.0).max(0.0);
    // names no other feature has (a second layer from the same sketch gets "2", and so on; its
    // plug the same number)
    let used = names_in_use(r);
    let named = |n: usize, what: &str| if n == 1 { format!("{source} {what} · {short}") } else { format!("{source} {what} {n} · {short}") };
    let n = (1..).find(|&n| !used.contains(&named(n, "pocket")) && !used.contains(&named(n, "plug"))).unwrap_or(1);
    let (name, plug_name) = (named(n, "pocket"), named(n, "plug"));
    let _ = r.run("timeline.rename", json!({"feature": fitted, "name": name}));
    // the plug: the pocket mirrored (it goes in face down), smaller by the fit gap, beside it
    let plug_sketch = match fitted.as_i64().filter(|_| make_plug).map(|f| whole_sketch(r, f)) {
        Some(Ok((pocket, plane))) => {
            // mirrored about the whole drawing's edge, so every layer's plug keeps its place
            let drawing = rec["source"].as_i64().and_then(|s| whole_sketch(r, s).ok()).map(|(d, _)| shape::extent(&d)).unwrap_or_else(|| shape::extent(&pocket));
            let plug = shape::plug(&pocket, gap, drawing);
            if plug.ccw_plines.is_empty() {
                Value::Null
            } else {
                let steps = shape::plan(&plug, CALLS - 30);
                in_sketch(r, &plane, &plug_name, None, |r| draw_steps(r, &steps)).unwrap_or(Value::Null)
            }
        }
        _ => Value::Null,
    };
    // The original goes into its own group, hidden. (Hiding the sketch itself doesn't last: on
    // SolidCraft 0.60 a plugin run's hidden sketches are dropped when the run is kept, while its
    // hidden groups are kept.)
    // (A second layer from the same drawing finds it already put away.)
    let mut original = r.run("storage.get", json!({})).ok().map(|d| d["document"]["original"].clone()).unwrap_or(Value::Null);
    if let Some(src) = rec["source"].as_i64() {
        let group = match original["group"].as_i64().filter(|_| original["sketch"].as_i64() == Some(src)) {
            Some(g) => Some(g),
            None => r.run("browser.group", json!({"folder": "sketches", "name": "Original drawing", "items": [src.to_string()]})).ok().and_then(|g| g["group"].as_i64()),
        };
        if let Some(g) = group {
            let _ = r.run("browser.visibility", json!({"visible": false, "tree_folders": [format!("c0/g{g}")]}));
            original = json!({"sketch": src, "group": g});
        }
    }
    let _ = r.run("storage.patch", json!({"patch": {"check": null, "original": original}}));
    let gap_note = if gap > 0.0 { format!(", {} smaller", bits::mm(gap)) } else { String::new() };
    let mut lines = vec![format!("Fixed for {bit}"), "Pocket made".to_string()];
    if make_plug {
        lines.push(if plug_sketch.is_null() { "Plug: couldn't be made".to_string() } else { format!("Plug made: mirrored{gap_note}") });
    }
    lines.push("Original: hidden, kept".to_string());
    Ok(json!({"applied": name, "sketch": fitted, "plug": if make_plug { json!(plug_name) } else { Value::Null }, "plug_sketch": plug_sketch, "summary": lines}))
}

/// Discard: takes the preview away and leaves the drawing as it was.
pub fn discard<R: Runner>(r: &mut R) -> Result<Value, String> {
    let Some(rec) = record(r) else {
        return Ok(json!({"discarded": false}));
    };
    clear(r, &rec);
    forget(r);
    Ok(json!({"discarded": true}))
}

/// Change bit: the check's settings, to open the dialog with (None when there's no check).
pub fn last_check<R: Runner>(r: &mut R) -> Option<Value> {
    record(r).map(|rec| {
        let mut p = rec["params"].clone();
        upgrade(&mut p);
        p
    })
}

/// The panel's lines for the check in progress, if any.
pub fn current_summary<R: Runner>(r: &mut R) -> Option<Vec<String>> {
    record(r).and_then(|rec| rec["summary"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()))
}

fn round(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cubic_bezier_runs_from_end_to_end_through_its_middle() {
        let ctrl = [[0., 0.], [10., 20.], [30., 20.], [40., 0.]];
        let pts = bspline(&ctrl, 3, &clamped(4, 3), None, 0.002);
        assert_eq!(pts[0], [0., 0.]);
        assert_eq!(*pts.last().unwrap(), [40., 0.]);
        // halfway along a symmetric Bézier: (20, 15)
        assert!(pts.iter().any(|m| (m[0] - 20.0).abs() < 1e-9 && (m[1] - 15.0).abs() < 1e-9));
        // few points for a gentle curve, none of its chords far from it
        assert!(pts.len() < 200, "{}", pts.len());
    }

    #[test]
    fn equal_weights_change_nothing() {
        let ctrl = [[0., 0.], [10., 20.], [30., 20.], [40., 0.]];
        let k = clamped(4, 3);
        assert_eq!(bspline(&ctrl, 3, &k, None, 0.002), bspline(&ctrl, 3, &k, Some(&[2.0; 4]), 0.002));
    }

    #[test]
    fn the_summary_gives_areas() {
        let s = summary_of("1/8\" end mill", 1.5875, 41.26, 0.04);
        assert_eq!(s, vec!["1/8\" end mill", "Cuts 3.175 mm wide", "Red: 41.3 mm² too fine to cut", "Blue: <0.1 mm² too tight to reach"]);
        assert_eq!(summary_of("x", 1.0, 0.0, 0.0)[2], "Cuts this shape as it is");
        // every line fits the panel
        assert!(s.iter().all(|l| l.chars().count() <= 34), "{s:?}");
    }

    #[test]
    fn lifting_moves_along_the_normal() {
        let p = json!({"origin": [1.0, 2.0, 3.0], "x_dir": [1.0, 0.0, 0.0], "y_dir": [0.0, 0.0, 1.0]});
        // x along X and y along Z: the normal is -Y
        assert_eq!(lift(&p, 0.5)["origin"], json!([1.0, 1.5, 3.0]));
    }

    #[test]
    fn tapered_bits_need_a_depth_and_flat_ones_ignore_it() {
        let flat = radius_of(&json!({"kind": "mm", "bit_mm": "em-6", "depth": 50})).unwrap().1;
        assert_eq!(flat, 3.0);
        let shallow = radius_of(&json!({"kind": "tbn", "bit_tbn": "tbn-r0.25-5.26", "depth": 1})).unwrap().1;
        let deep = radius_of(&json!({"kind": "tbn", "bit_tbn": "tbn-r0.25-5.26", "depth": 6})).unwrap().1;
        assert!(deep > shallow);
        let custom = radius_of(&json!({"kind": "custom", "bit_type": "flat", "diameter": 4, "extra": 0.1})).unwrap().1;
        assert!((custom - 2.1).abs() < 1e-12);
        // only the chosen type's size counts
        let inch = radius_of(&json!({"kind": "inch", "bit_inch": "em-1/4", "bit_mm": "em-12"})).unwrap().1;
        assert_eq!(inch, 3.175);
    }

    #[test]
    fn each_type_lists_its_own_bits_smallest_first() {
        let manifest: Value = serde_json::from_str(include_str!("../plugin.json")).unwrap();
        let fit = manifest["runtime"]["entries"].as_array().unwrap().iter().find(|e| e["name"] == "fit").unwrap();
        let mut listed = 0;
        for (kind, list, default) in bits::KINDS {
            let ids: Vec<&str> = fit["input_schema"]["properties"][list]["oneOf"].as_array().unwrap().iter().map(|o| o["const"].as_str().unwrap()).collect();
            assert!(ids.contains(&default), "{list}'s default");
            let mut last = 0.0;
            for id in &ids {
                assert_eq!(bits::kind_of(id), Some(kind), "{id} under {kind}");
                let size = match bits::preset(id).unwrap() { Bit::Tapered { tip_radius, .. } => tip_radius, Bit::Flat { diameter } => diameter };
                assert!(size > last, "{id} out of order");
                last = size;
            }
            listed += ids.len();
        }
        assert_eq!(listed, bits::PRESETS.len(), "every listed bit is in one of the lists");
    }

    #[test]
    fn settings_from_0_4_8_name_the_bit_in_the_new_fields() {
        let mut v = json!({"bit": "em-1/8", "depth": 3});
        upgrade(&mut v);
        assert_eq!(v, json!({"kind": "inch", "bit_inch": "em-1/8", "depth": 3}));
        let mut v = json!({"bit": "tbn-r1/32-5.38"});
        upgrade(&mut v);
        assert_eq!(v, json!({"kind": "tbn", "bit_tbn": "tbn-r1/32-5.38"}));
        let mut v = json!({"bit": "custom", "bit_type": "tapered"});
        upgrade(&mut v);
        assert_eq!(v, json!({"kind": "custom", "bit_type": "tapered"}));
        let mut v = json!({"kind": "mm", "bit_mm": "em-4"});
        upgrade(&mut v);
        assert_eq!(v, json!({"kind": "mm", "bit_mm": "em-4"}));
    }
}

#[cfg(target_arch = "wasm32")]
mod guest {
    wit_bindgen::generate!({ path: "wit", world: "panel-dialog-plugin" });

    use super::*;
    use craft::plugin::types::{Datum, FieldFailure, PluginError, Value as Cell};
    use craft::plugin::ui::{self, ButtonSpec, Column, Declarations, DockZone, Layout, Node, PanelSpec, SelectionMode, TableSpec, UiEvent, Widget};
    use craft::plugin::{commands, forms, log, user_storage};

    const PANEL: &str = "inlay";
    /// The colour key under the panel's table.
    const KEY: &str = "Red: too fine to cut · Blue: too tight to reach";

    struct Host;
    impl Runner for Host {
        fn run(&mut self, command: &str, args: Value) -> Result<Value, String> {
            match commands::run(command, &args.to_string()) {
                Ok(s) => Ok(serde_json::from_str(&s).unwrap_or(Value::Null)),
                Err(e) => Err(format!("{command}: {}", describe(&e))),
            }
        }
    }

    fn describe(e: &PluginError) -> String {
        match e {
            PluginError::CommandFailed(f) => f.reason.clone(),
            PluginError::InvalidInput(f) | PluginError::InvalidManifest(f) => format!("{}: {}", f.field, f.reason),
            PluginError::PermissionDenied(s) | PluginError::LimitExceeded(s) | PluginError::Trap(s) | PluginError::Unsupported(s) => s.clone(),
            PluginError::Cancelled => "cancelled".into(),
        }
    }

    const FIELDS: [&str; 11] = ["shape", "kind", "bit_tbn", "bit_inch", "bit_mm", "bit_type", "diameter", "tip_radius", "angle", "depth", "extra"];
    /// The bit settings remembered from one run to the next.
    const KEPT: [&str; 10] = ["kind", "bit_tbn", "bit_inch", "bit_mm", "bit_type", "diameter", "tip_radius", "angle", "depth", "extra"];
    /// Apply's own settings, remembered too.
    const APPLY_KEPT: [&str; 2] = ["make_plug", "plug_gap"];
    /// A panel that's never shown: its table names Apply as on-select, which keeps Apply off the
    /// menus and ribbon (see `declarations`).
    const DONE: &str = "inlay-done";

    /// "depth: why" goes next to that field; anything else is a plain failure.
    fn to_error(e: String) -> PluginError {
        match e.split_once(": ") {
            Some((f, why)) if FIELDS.contains(&f) => PluginError::InvalidInput(FieldFailure { field: f.into(), reason: why.into() }),
            _ => PluginError::Trap(e),
        }
    }

    /// Shows the check's lines (or "No check yet") in the check panel. (The never-shown panel is
    /// hidden too, in case an older version left it open.)
    fn refresh(lines: Option<Vec<String>>) -> Result<(), PluginError> {
        let lines = lines.unwrap_or_else(no_check);
        let _ = ui::show_panel(DONE, false);
        ui::clear_data(PANEL)?;
        let mut cells = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            cells.push(Datum { path: format!("/summary/{i}/id"), value: Cell::Text(i.to_string()) });
            cells.push(Datum { path: format!("/summary/{i}/line"), value: Cell::Text(line.clone()) });
        }
        ui::show_panel(PANEL, true)?;
        ui::set_data(PANEL, &cells)
    }

    fn lines_of(v: &Value) -> Option<Vec<String>> {
        v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
    }

    fn stored(key: &str) -> Value {
        user_storage::get(key).ok().flatten().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null)
    }

    struct Plugin;
    impl exports::craft::plugin::entry::Guest for Plugin {
        fn execute(entry: String, params: String) -> Result<String, PluginError> {
            let v: Value = serde_json::from_str(&params).unwrap_or(json!({}));
            match entry.as_str() {
                "fit" => {
                    let out = fit(&mut Host, &v).map_err(to_error)?;
                    let kept: serde_json::Map<String, Value> = KEPT.iter().filter_map(|k| Some((k.to_string(), v.get(*k)?.clone()))).collect();
                    let _ = user_storage::set("last-bit", &Value::Object(kept).to_string());
                    log::log(log::Level::Info, &format!("Inlay Fit: {}", out["message"].as_str().unwrap_or("")));
                    let _ = refresh(lines_of(&out["summary"]));
                    Ok(out.to_string())
                }
                "change-bit" => match last_check(&mut Host) {
                    Some(p) => {
                        forms::open("fit", &p.to_string())?;
                        Ok(json!({"opened": true}).to_string())
                    }
                    None => {
                        let _ = refresh(None);
                        Ok(json!({"opened": false}).to_string())
                    }
                },
                // Apply fix (panel): asks about the plug first
                "apply-ask" => {
                    if last_check(&mut Host).is_some() {
                        forms::open("apply", "{}")?;
                        Ok(json!({"opened": true}).to_string())
                    } else {
                        let _ = refresh(None);
                        Ok(json!({"opened": false}).to_string())
                    }
                }
                "apply" => {
                    let out = apply(&mut Host, &v).map_err(PluginError::Trap)?;
                    let kept: serde_json::Map<String, Value> = APPLY_KEPT.iter().filter_map(|k| Some((k.to_string(), v.get(*k)?.clone()))).collect();
                    let _ = user_storage::set("last-apply", &Value::Object(kept).to_string());
                    // nothing is left to do with the check, so the panel closes
                    let _ = ui::show_panel(PANEL, false);
                    let _ = ui::show_panel(DONE, false);
                    Ok(out.to_string())
                }
                // Inlay Fit panel (the ribbon): the panel back, with the check in progress
                "show-panel" => {
                    let _ = refresh(current_summary(&mut Host));
                    Ok(json!({"shown": true}).to_string())
                }
                "discard" => {
                    let out = discard(&mut Host).map_err(PluginError::Trap)?;
                    let _ = refresh(None);
                    Ok(out.to_string())
                }
                _ => Err(PluginError::Unsupported(format!("unknown entry {entry}"))),
            }
        }
    }

    impl exports::craft::plugin::dialog_provider::Guest for Plugin {
        /// Opens with the settings used last time. Every reply carries them: a reply replaces the
        /// last, so one without them would put the plain defaults back. (Values already filled in,
        /// as Change bit's are, or changed by hand, are never replaced by a default.)
        fn update_fields(entry: String, _values: String) -> Result<String, PluginError> {
            let (mut last, keys): (Value, &[&str]) = if entry == "apply" { (stored("last-apply"), &APPLY_KEPT) } else { (stored("last-bit"), &KEPT) };
            upgrade(&mut last);
            let mut patch = serde_json::Map::new();
            for &k in keys {
                if let Some(x) = last.get(k) {
                    patch.insert(k.into(), json!({"default": x}));
                }
            }
            Ok(Value::Object(patch).to_string())
        }
    }

    /// The Inlay Fit panel; the same as `runtime.ui` in plugin.json.
    pub fn declarations() -> Declarations {
        let button = |label: &str, entry: &str| ButtonSpec { label: label.into(), icon: None, entry: entry.into() };
        let table = TableSpec {
            bind: "/summary".into(),
            row_id: "id".into(),
            columns: vec![Column { key: "line".into(), label: "Result".into(), unit: None }],
            select: SelectionMode::None,
            on_select: None,
            on_edit: None,
        };
        let nodes = vec![
            Node { widget: Widget::Group(vec![1, 2, 3]) },
            Node { widget: Widget::Toolbar(vec![button("Change bit", "change-bit"), button("Apply fix", "apply-ask"), button("Discard", "discard")]) },
            Node { widget: Widget::Table(table.clone()) },
            Node { widget: Widget::Text(KEY.into()) },
        ];
        // The done table names Apply as its on-select so SolidCraft treats Apply as a panel helper
        // and keeps it off the menus and ribbon (it's reached through Apply fix's dialog). Its rows
        // can't be selected, so it never fires.
        let done = vec![Node { widget: Widget::Group(vec![1]) }, Node { widget: Widget::Table(TableSpec { on_select: Some("apply".into()), ..table }) }];
        let zones = || vec![DockZone::Right, DockZone::Left, DockZone::Bottom];
        Declarations {
            ui_version: 1,
            panels: vec![
                PanelSpec { id: PANEL.into(), title: "Check".into(), zones: zones(), layout: Layout { root: 0, nodes } },
                PanelSpec { id: DONE.into(), title: "Fixed".into(), zones: zones(), layout: Layout { root: 0, nodes: done } },
            ],
            workspaces: vec![],
        }
    }

    impl exports::craft::plugin::ui_provider::Guest for Plugin {
        fn describe() -> Declarations {
            declarations()
        }
        fn on_event(_event: UiEvent) -> Result<(), PluginError> {
            Ok(())
        }
        fn on_enter(_workspace: String) -> Result<(), PluginError> {
            Ok(())
        }
        fn on_exit(_workspace: String) -> Result<(), PluginError> {
            Ok(())
        }
    }

    export!(Plugin);
}
