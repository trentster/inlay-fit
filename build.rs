//! Pulls each dialog's defaults out of plugin.json at build time, so the dialog hook reads a few
//! kilobytes instead of parsing the whole manifest on every keystroke.
use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=plugin.json");
    let manifest: serde_json::Value = serde_json::from_str(&fs::read_to_string("plugin.json").unwrap()).unwrap();
    let mut out = serde_json::Map::new();
    let mut fields = serde_json::Map::new();
    for e in manifest["runtime"]["entries"].as_array().into_iter().flatten() {
        let names: Vec<serde_json::Value> =
            e["input_schema"]["properties"].as_object().into_iter().flatten().map(|(k, _)| serde_json::json!(k)).collect();
        fields.insert(e["name"].as_str().unwrap_or_default().to_string(), serde_json::Value::Array(names));
        let mut d = serde_json::Map::new();
        for (k, p) in e["input_schema"]["properties"].as_object().into_iter().flatten() {
            if let Some(v) = p.get("default") {
                d.insert(k.clone(), v.clone());
            }
        }
        out.insert(e["name"].as_str().unwrap_or_default().to_string(), serde_json::Value::Object(d));
    }
    let path = Path::new(&env::var("OUT_DIR").unwrap()).join("defaults.json");
    fs::write(path, serde_json::Value::Object(out).to_string()).unwrap();
    // each dialog's field names: a hook reply naming any other field is thrown away whole
    let path = Path::new(&env::var("OUT_DIR").unwrap()).join("fields.json");
    fs::write(path, serde_json::Value::Object(fields).to_string()).unwrap();
}
