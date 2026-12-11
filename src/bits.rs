//! Router bits: the list in the dialog, and the radius each cuts at a given depth.

/// A bit's cutting shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bit {
    /// A flat end mill: the same radius at every depth.
    Flat { diameter: f64 },
    /// A tapered ball nose: a ball tip, then a cone opening at `angle` degrees per side.
    Tapered { tip_radius: f64, angle: f64 },
}

const INCH: f64 = 25.4;

/// The dialog's bits, by id, in the order they're listed (the same as the `bit` choices in
/// plugin.json), each with its short name for the panel and the fitted sketch's name.
pub const PRESETS: &[(&str, Bit, &str)] = &[
    ("tbn-r0.25-5.26", Bit::Tapered { tip_radius: 0.25, angle: 5.26 }, "0.25 mm TBN 5.26°"),
    ("tbn-r1/32-5.38", Bit::Tapered { tip_radius: INCH / 32.0, angle: 5.38 }, "1/32\" TBN 5.38°"),
    ("tbn-r1/16-3.58", Bit::Tapered { tip_radius: INCH / 16.0, angle: 3.58 }, "1/16\" TBN 3.58°"),
    ("em-1", Bit::Flat { diameter: 1.0 }, "1 mm end mill"),
    ("em-1.5", Bit::Flat { diameter: 1.5 }, "1.5 mm end mill"),
    ("em-1/16", Bit::Flat { diameter: INCH / 16.0 }, "1/16\" end mill"),
    ("em-2", Bit::Flat { diameter: 2.0 }, "2 mm end mill"),
    ("em-2.5", Bit::Flat { diameter: 2.5 }, "2.5 mm end mill"),
    ("em-3", Bit::Flat { diameter: 3.0 }, "3 mm end mill"),
    ("em-3.1", Bit::Flat { diameter: 3.1 }, "3.1 mm end mill"),
    ("em-1/8", Bit::Flat { diameter: INCH / 8.0 }, "1/8\" end mill"),
    ("em-4", Bit::Flat { diameter: 4.0 }, "4 mm end mill"),
    ("em-5", Bit::Flat { diameter: 5.0 }, "5 mm end mill"),
    ("em-6", Bit::Flat { diameter: 6.0 }, "6 mm end mill"),
    ("em-1/4", Bit::Flat { diameter: INCH / 4.0 }, "1/4\" end mill"),
    ("em-8", Bit::Flat { diameter: 8.0 }, "8 mm end mill"),
    ("em-3/8", Bit::Flat { diameter: 3.0 * INCH / 8.0 }, "3/8\" end mill"),
    ("em-10", Bit::Flat { diameter: 10.0 }, "10 mm end mill"),
    ("em-12", Bit::Flat { diameter: 12.0 }, "12 mm end mill"),
    ("em-1/2", Bit::Flat { diameter: INCH / 2.0 }, "1/2\" end mill"),
];

/// The dialog's bit types: (Bit type value, the field listing its sizes, that field's default).
/// The fourth type, "custom", has no list.
pub const KINDS: [(&str, &str, &str); 3] =
    [("tbn", "bit_tbn", "tbn-r1/32-5.38"), ("inch", "bit_inch", "em-1/8"), ("mm", "bit_mm", "em-3.1")];

/// The Bit type a listed bit comes under.
pub fn kind_of(id: &str) -> Option<&'static str> {
    match id.split_once('-')? {
        ("tbn", _) => Some("tbn"),
        ("em", size) => Some(if size.contains('/') { "inch" } else { "mm" }),
        _ => None,
    }
}

pub fn preset(id: &str) -> Option<Bit> {
    PRESETS.iter().find(|(k, _, _)| *k == id).map(|(_, b, _)| *b)
}

/// A listed bit's short name.
pub fn preset_name(id: &str) -> Option<&'static str> {
    PRESETS.iter().find(|(k, _, _)| *k == id).map(|(_, _, n)| *n)
}

impl Bit {
    /// The radius the bit cuts at `depth` below the surface (its tip at the bottom).
    pub fn radius_at(&self, depth: f64) -> f64 {
        match *self {
            Bit::Flat { diameter } => diameter / 2.0,
            Bit::Tapered { tip_radius: r, angle } => {
                let a = angle.to_radians();
                // the ball meets the cone where the cone's side is tangent to it
                let join = r * (1.0 - a.sin());
                let d = depth.max(0.0);
                if d <= join {
                    (r * r - (r - d) * (r - d)).max(0.0).sqrt()
                } else {
                    r * a.cos() + (d - join) * a.tan()
                }
            }
        }
    }

    pub fn is_tapered(&self) -> bool {
        matches!(self, Bit::Tapered { .. })
    }

    /// A short name for messages and the new sketch's name.
    pub fn label(&self) -> String {
        match *self {
            Bit::Flat { diameter } => format!("{} end mill", mm(diameter)),
            Bit::Tapered { tip_radius, angle } => format!("{} TBN {}°", mm(tip_radius), trim(angle, 2)),
        }
    }
}

/// A bit's name cut down for sketch names: "1/8\" EM", "1/32\" TBN" (the angle is left to the panel).
pub fn short(name: &str) -> String {
    let n = name.replace(" end mill", " EM");
    match n.find(" TBN") {
        Some(i) => n[..i + 4].to_string(),
        None => n,
    }
}

/// A length for people: "3.175 mm", "4 mm".
pub fn mm(v: f64) -> String {
    format!("{} mm", trim(v, 3))
}

fn trim(v: f64, places: i32) -> String {
    let f = 10f64.powi(places);
    let s = format!("{}", (v * f).round() / f);
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sketch_names_carry_a_short_bit_name() {
        assert_eq!(short("1/8\" end mill"), "1/8\" EM");
        assert_eq!(short("3.1 mm end mill"), "3.1 mm EM");
        assert_eq!(short("1/32\" TBN 5.38°"), "1/32\" TBN");
        assert_eq!(short("0.25 mm TBN 5.26°"), "0.25 mm TBN");
        // a custom bit's name, from its size
        assert_eq!(short(&Bit::Tapered { tip_radius: 0.3, angle: 4.0 }.label()), "0.3 mm TBN");
        assert_eq!(short(&Bit::Flat { diameter: 4.5 }.label()), "4.5 mm EM");
    }

    #[test]
    fn flat_is_half_the_diameter_at_any_depth() {
        let b = Bit::Flat { diameter: 6.0 };
        assert_eq!(b.radius_at(0.0), 3.0);
        assert_eq!(b.radius_at(20.0), 3.0);
    }

    #[test]
    fn tapered_bits_reach_their_shank_at_the_end_of_the_flutes() {
        // each listed tapered bit grows to its 1/4" shank over its cutting length
        for (id, flutes) in [("tbn-r0.25-5.26", 1.25 * INCH), ("tbn-r1/32-5.38", INCH), ("tbn-r1/16-3.58", INCH)] {
            let r = preset(id).unwrap().radius_at(flutes);
            assert!((r - INCH / 8.0).abs() < 0.1, "{id}: {r}");
        }
    }

    #[test]
    fn tapered_starts_on_the_ball_and_is_smooth_where_it_meets_the_cone() {
        let b = Bit::Tapered { tip_radius: 1.0, angle: 10.0 };
        assert_eq!(b.radius_at(0.0), 0.0);
        assert!((b.radius_at(1.0) - 1.0).abs() < 0.02); // near the ball's equator
        let join = 1.0 - 10f64.to_radians().sin();
        let below = b.radius_at(join - 1e-6);
        let above = b.radius_at(join + 1e-6);
        assert!((below - above).abs() < 1e-4);
    }
}
