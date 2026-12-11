//! Replays a fit on a saved `sketch.inspect` reply: `cargo run --example replay -- inspect.json radius`.
use inlay_fit::*;
use serde_json::{json, Value};

struct Saved(Value);
impl Runner for Saved {
    fn run(&mut self, c: &str, _a: Value) -> Result<Value, String> {
        match c {
            "sketch.inspect" => Ok(self.0.clone()),
            "sketch.create" => Ok(json!({"sketch": 9})),
            _ => Ok(json!({})),
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let sk: Value = serde_json::from_str(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let r: f64 = a[2].parse().unwrap();
    let holes: Vec<Value> = sk["profiles"].as_array().unwrap().iter().flat_map(|p| p["holes"].as_array().unwrap().clone()).collect();
    let idx: Vec<Value> = sk["profiles"].as_array().unwrap().iter()
        .filter(|p| !holes.iter().any(|h| { let mut x: Vec<_> = h.as_array().unwrap().clone(); let mut y = p["curves"].as_array().unwrap().clone(); x.sort_by_key(|v| v.to_string()); y.sort_by_key(|v| v.to_string()); x == y }))
        .map(|p| json!({"type": "profile", "sketch": 1, "index": p["index"]})).collect();
    let v = json!({"bit": "custom", "bit_type": "flat", "diameter": 2.0 * r, "shape": idx, "markers": false});
    match fit(&mut Saved(sk), &v) {
        Ok(o) => println!("changes {} radius {}", o["changes"].as_array().unwrap().len(), o["radius_mm"]),
        Err(e) => println!("ERR {e}"),
    }
}
