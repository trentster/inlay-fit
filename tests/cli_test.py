#!/usr/bin/env python3
"""End-to-end test: inserts DXF drawings into SolidCraft, runs Inlay Fit through solidcraft-cli and
checks what it drew.

    SOLIDCRAFT_CLI=/path/to/solidcraft-cli tests/cli_test.py [package-dir]
"""
import json, os, subprocess, sys, tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CLI = os.environ.get("SOLIDCRAFT_CLI", "solidcraft-cli")
PKG = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "dist", "inlay-fit"))
DXF = os.path.join(ROOT, "tests", "dxf")
TMP = tempfile.mkdtemp(prefix="inlay-test-")
failed = False


def run(steps, design=None, save=None):
    script, out = os.path.join(TMP, "s.json"), os.path.join(TMP, "o.json")
    json.dump(steps, open(script, "w"))
    if os.path.exists(out):
        os.remove(out)
    env = dict(os.environ, SOLIDCRAFT_SETTINGS_DIR=tempfile.mkdtemp(prefix="inlay-settings-"))
    cmd = [CLI, "run", script, "--results", "--quiet", "--json-out", out]
    if design:
        cmd += ["--in", design]
    if save:
        cmd += ["--save", save]
    p = subprocess.run(cmd, capture_output=True, text=True, env=env)
    res = json.load(open(out)) if os.path.exists(out) else None
    if isinstance(res, dict):
        res = res.get("results", res)
    if p.returncode != 0:
        return None, (p.stderr[-1500:] + p.stdout[-500:])
    return res, None


APPROVAL = run([{"command": "plugin.inspect", "params": {"path": PKG}}])[0][0]["approval"]


def check(name, ok, detail=""):
    global failed
    print(("PASS " if ok else "FAIL ") + name + ("  " + detail if detail else ""), flush=True)
    failed |= not ok


def picked(params):
    """The dialog's fields for a bit named by its id: its Bit type and that type's size list."""
    params = dict(params)
    bit = params.pop("bit", None)
    if bit == "custom":
        params["kind"] = "custom"
    elif bit:
        kind = "tbn" if bit.startswith("tbn-") else "inch" if "/" in bit else "mm"
        params["kind"], params["bit_" + kind] = kind, bit
    return params


def fit(dxf, profiles, **params):
    """Inserts the drawing as sketch 1 and runs the fit on its profiles. Returns
    [insert, finish, run, fitted sketch, lost sketch, filled sketch] (the last two when made)."""
    shape = [{"type": "profile", "sketch": 1, "index": i} for i in profiles]
    design = os.path.join(TMP, "fit.sc")
    res, err = run([
        {"command": "sketch.insert_dxf", "params": {"path": os.path.join(DXF, dxf)}},
        {"command": "sketch.finish", "params": {}},
        {"command": "plugin.run", "params": {"path": PKG, "approval": APPROVAL, "entry": "fit", "params": dict(picked(params), shape=shape)}},
    ], save=design)
    if err:
        return None, err
    out = res[2]["result"]
    made = [out["fitted_sketch"]] + [s for s in (out.get("lost_sketch"), out.get("filled_sketch")) if s is not None]
    sketches, err = run([{"command": "sketch.inspect", "params": {"sketch": s}} for s in made], design=design)
    if err:
        return None, err
    return res + sketches, None


def area(sk):
    return sum(p["area_mm2"] for p in sk["profiles"] if not any(p["curves"] == h for q in sk["profiles"] for h in q["holes"]))


def outer_area(sk):
    # the profiles that aren't some other profile's hole
    holes = {tuple(sorted(h)) for p in sk["profiles"] for h in p["holes"]}
    return sum(p["area_mm2"] for p in sk["profiles"] if tuple(sorted(p["curves"])) not in holes)


# 1. The knife with a 1/8" end mill: rivets dropped, slot filled, tip rounded; arcs drawn exactly.
res, err = fit("knife.dxf", [0], bit="em-1/8")
check("knife fits", err is None, err or "")
if res:
    out, fitted = res[2]["result"], res[3]
    kinds = [c["what"] for c in out["changes"]]
    check("knife: radius is half of 1/8\"", abs(out["radius_mm"] - 1.588) < 0.001, str(out["radius_mm"]))
    check("knife: its rivet holes are left for their own check", kinds.count("Hole too small: filled") == 0, str(kinds))
    check("knife: the narrow slot found", kinds.count("Gap too narrow: filled") == 1, str(kinds))
    check("knife: the blade tip found", any(c["what"] == "Outside corner rounded" and c["at"][0] > 145 for c in out["changes"]), str(out["changes"]))
    types = sorted({c["type"] for c in fitted["curves"]})
    check("knife: drawn as lines", types == ["line"], str(types))
    check("knife: one closed outline, no holes", len(fitted["profiles"]) == 1 and fitted["profiles"][0]["holes"] == [], str(len(fitted["profiles"])))
    check("knife: area close to the original", abs(fitted["profiles"][0]["area_mm2"] - 3834.55) < 40, str(fitted["profiles"][0]["area_mm2"]))
    if len(res) > 5:
        lost, filled = res[4], res[5]
        check("knife: the lost pieces include the blade tip", any(max(c["start_at"][0], c["end_at"][0]) > 149 for c in lost["curves"]), "")
        check("knife: the filled pieces include the slot", len(filled["profiles"]) >= 1, str(len(filled["profiles"])))
        lost_area = sum(p["area_mm2"] for p in lost["profiles"]); filled_area = sum(p["area_mm2"] for p in filled["profiles"])
        check("knife: fitted + lost - filled = original", abs(fitted["profiles"][0]["area_mm2"] + lost_area - filled_area - 3843.50) < 0.5, f'{fitted["profiles"][0]["area_mm2"] + lost_area - filled_area:.2f}')

# 2. A tapered bit deeper cuts rounder corners than shallower.
r1 = fit("knife.dxf", [0], bit="tbn-r0.25-5.26", depth=1)[0]
r6 = fit("knife.dxf", [0], bit="tbn-r0.25-5.26", depth=6)[0]
check("tapered: deeper needs a bigger radius", r1 and r6 and r6[2]["result"]["radius_mm"] > r1[2]["result"]["radius_mm"], f'{r1 and r1[2]["result"]["radius_mm"]} / {r6 and r6[2]["result"]["radius_mm"]}')

# 3. A shape the bit can already cut needs nothing.
res, err = fit("rounded.dxf", [0], bit="em-6")
check("rounded square: nothing to change", res is not None and res[2]["result"]["changes"] == [], err or str(res and res[2]["result"]["changes"]))

# 4. Splines from a DXF are followed.
res, err = fit("spline.dxf", [0], bit="em-3")
check("spline shape fits", err is None, err or "")
# Splines drawn through points (open, and closed on itself) are followed as SolidCraft draws them:
# a bit far finer than the shape finds nothing to change.
for name in ("fit-spline-open.dxf", "fit-spline-closed.dxf"):
    res, err = fit(name, [0], bit="custom", bit_type="flat", diameter=0.1)
    check(f"{name}: followed exactly", res is not None and res[2]["result"]["changes"] == [], err or str(res and res[2]["result"]["changes"]))

# 5. Too small for the bit at all: a clear refusal on Shape.
res, err = fit("tiny.dxf", [0], bit="em-12")
check("too small: refused on Shape", err is not None and "narrower than the bit" in err, (err or "")[-300:])

# 6. Real artwork: bird silhouettes (Bézier splines from an EPS), every bit gives one closed outline.
for bird in ["flamingo", "songbird", "gull", "eagle"]:
    for bit, depth in [("em-1/8", 3), ("tbn-r0.25-5.26", 3)]:
        res, err = fit(f"bird-{bird}.dxf", [0], bit=bit, depth=depth)
        ok = err is None and len(res[3]["profiles"]) >= 1
        check(f"{bird} with {bit}", ok, err or f'{len(res[3]["profiles"])} profiles')

# 7. The workflow: check, check again with another bit (replaces the first), then apply or discard.
def timeline(design):
    res, err = run([{"command": "document.inspect", "params": {"timeline": "summary"}}], design=design)
    return [f["name"] for f in res[0]["timeline"]] if res else [err]


start, one, two = (os.path.join(TMP, n) for n in ("w0.sc", "w1.sc", "w2.sc"))
shape = [{"type": "profile", "sketch": 1, "index": 0}]
plug = lambda entry, params: {"command": "plugin.run", "params": {"path": PKG, "approval": APPROVAL, "entry": entry, "params": picked(params)}}
run([{"command": "sketch.insert_dxf", "params": {"path": os.path.join(DXF, "bird-songbird.dxf")}}, {"command": "sketch.finish", "params": {}}], save=start)
res, err = run([plug("fit", {"bit": "em-1/8", "shape": shape})], design=start, save=one)
first = res and res[0]["result"]["summary"]
res, err = run([plug("fit", {"bit": "tbn-r0.25-5.26", "depth": 3, "shape": shape})], design=one, save=two)
second = res and res[0]["result"]["summary"]
names = timeline(two)
check("checking again replaces the first check", len(names) == 6 and not any("3.175" in n for n in names), str(names))
lost = lambda s: float(next(l for l in s if l.startswith("Red: "))[5:].split(" mm²")[0])
check("a finer bit loses less", first and second and lost(second) < lost(first), f"{first} / {second}")
res, err = run([plug("apply", {})], design=two, save=os.path.join(TMP, "w3.sc"))
names = timeline(os.path.join(TMP, "w3.sc"))
check("apply leaves the original, the pocket and the plug", len(names) == 3 and "pocket" in names[1] and " plug · " in names[2], str(names))
check("apply tells the panel what it made", res and res[0]["result"]["summary"][0].startswith("Fixed for"), str(res and res[0]["result"]))
res, err = run([{"command": "document.inspect", "params": {"timeline": False}}], design=os.path.join(TMP, "w3.sc"))
shown = {s["name"]: s["visible"] for s in res[0]["sketches"]} if res else {}
check("the original is hidden once the run is kept", shown.get("Sketch1") is False and sum(shown.values()) == 2, str(shown))
sk = lambda d, i: run([{"command": "sketch.inspect", "params": {"sketch": i}}], design=d)[0]
p = [x for x in res[0]["sketches"]] if res else []
pocket, plugsk = (sk(os.path.join(TMP, "w3.sc"), x["id"]) for x in p[1:3]) if len(p) == 3 else (None, None)
area = lambda r: sum(abs(x.get("area_mm2", 0)) for x in r[0]["profiles"]) if r else 0
check("the plug is the pocket's size", pocket and plugsk and abs(area(pocket) - area(plugsk)) < 0.01 * area(pocket), f"{area(pocket)} / {area(plugsk)}")
res, err = run([plug("fit", {"bit": "tbn-r0.25-5.26", "depth": 3, "shape": shape}), plug("apply", {"plug_gap": 0.1})], design=start, save=os.path.join(TMP, "w5.sc"))
gapped = run([{"command": "document.inspect", "params": {"timeline": False}}], design=os.path.join(TMP, "w5.sc"))[0]
q = [sk(os.path.join(TMP, "w5.sc"), x["id"]) for x in gapped[0]["sketches"][1:3]] if gapped else []
check("a fit gap makes the plug smaller", len(q) == 2 and area(q[1]) < area(q[0]) * 0.995, str([area(x) for x in q]))
res, err = run([plug("apply", {"make_plug": False})], design=two, save=os.path.join(TMP, "w6.sc"))
names = timeline(os.path.join(TMP, "w6.sc"))
check("apply without the plug makes only the pocket", len(names) == 2 and "pocket" in names[1], str(names))
# An inlay within an inlay: both layers are in one sketch; each check and apply gets its own names.
nest = os.path.join(TMP, "n0.sc")
run([{"command": "sketch.insert_dxf", "params": {"path": os.path.join(DXF, "nested.dxf")}}, {"command": "sketch.finish", "params": {}}], save=nest)
layer = lambda i: [{"type": "profile", "sketch": 1, "index": i}]
res, err = run([plug("fit", {"bit": "em-3", "shape": layer(0)}), plug("apply", {}), plug("fit", {"bit": "em-3", "shape": layer(1)}), plug("apply", {})], design=nest, save=os.path.join(TMP, "n1.sc"))
names = timeline(os.path.join(TMP, "n1.sc"))
check("two layers from one sketch both apply, numbered", err is None and len(names) == 5 and len(set(names)) == 5 and any("pocket 2" in n for n in names) and any("plug 2 · " in n for n in names), err or str(names))
doc = run([{"command": "document.inspect", "params": {"timeline": False}}], design=os.path.join(TMP, "n1.sc"))[0]
def box(i):
    r = run([{"command": "sketch.inspect", "params": {"sketch": i}}], design=os.path.join(TMP, "n1.sc"))[0]
    pts = [p for c in r[0]["curves"] for k in ("start_at", "end_at") if k in c for p in [c[k]]]
    return min(p[0] for p in pts), max(p[0] for p in pts), min(p[1] for p in pts), max(p[1] for p in pts)
plugs = [box(x["id"]) for x in doc[0]["sketches"] if "plug" in x["name"]] if doc else []
inside = len(plugs) == 2 and any(all((a[0] < b[0], a[1] > b[1], a[2] < b[2], a[3] > b[3])) for a, b in (plugs, plugs[::-1]))
check("an inner layer's plug lands inside the outer plug", inside, str(plugs))
res, err = run([plug("discard", {})], design=two, save=os.path.join(TMP, "w4.sc"))
check("discard leaves the drawing as it was", timeline(os.path.join(TMP, "w4.sc")) == ["Sketch1"], str(timeline(os.path.join(TMP, "w4.sc"))))

sys.exit(1 if failed else 0)
