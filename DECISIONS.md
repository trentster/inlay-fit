# Decisions

## What it is
- An inlay helper, not a dogbone tool: SolidCraft has had Dogbone built in since 0.58 (Modify), and its Fillet rounds corners. What nothing else does is check a whole inlay shape for a bit and fix it.
- DXF only, through SolidCraft's own Insert DXF: the plugin reads the sketch, so it needs no file access.
- Bits: a list (Mark's own and standard sizes, no brand names) plus Custom. Tapered angles are per side (checked: SpeTool's bits reach their 1/4" shank at the end of their flutes only per side). The last bit is remembered.

## The maths
- Fit = opening then closing by the bit's radius (offset in, out, out, in), with i_overlay (0.1.1). cavalier_contours (0.1.0) kept exact arcs but failed on detailed artwork: on an eagle silhouette 28 of 36 bit sizes lost part of the shape (a debug assert natively, silent garbage in the release build). i_overlay works on an integer grid and passed all 36. Arcs come out as lines within 0.002 mm (TOL); fitting a fitted shape moves nothing more than 0.05 mm.
- Its output is cleaned before drawing: Douglas-Peucker to TOL/2, spikes where the outline doubles back removed (SolidCraft finds no profile otherwise), points closer than 0.001 mm merged (SolidCraft refuses zero-length lines).
- A tapered ball nose's radius at depth d: on the ball sqrt(r² - (r-d)²), then r cos a + (d - r(1 - sin a)) tan a.
- Changes are found by walking the original outline and measuring how far the fitted one is; each run that moved more than 0.05 mm is one spot. Corner or narrow part: compared with how far rounding a corner of that angle should move it (r(1/sin(θ/2) - 1)).

- Changes are shown as areas, not marks (0.1.3): lost = original minus fitted, in red; filled = fitted minus original, in blue (i_overlay booleans). Pieces under 0.0005 mm² are left out; at most 120 pieces are drawn, biggest first. Mark and I chose areas over circles: they show what changes with no working out.
- Spots (still found, for the run's reply and the coming panel): a spot is where the outline moved most. Distances are measured only out to 4r for speed; points past that are measured fully, so ties don't put the mark mid-way along a long trimmed tip. Spots closer than the bit's diameter (at least 1 mm) are merged, keeping the one that moved most, a narrow part or gap before a corner.

- Solid colour (0.1.5): SolidCraft colours a sketch's lines, not its shading, so each change sketch is also filled with flat surface patches (surface.patch) coloured with appearance.assign: red #E0352B, blue #1F6BFF. The change sketches sit 0.02 mm above the drawing so the fills don't flicker against its shading. Surfaces have no volume, so they can't be cut by mistake; delete them when done.

## Dialog
- A section heading shows on every field that names a section, so only the first field of each section names it (Shape, Bit, Fit).

- No Preview box (0.1.4, `x-solidcraft-preview: false`): on 0.60 the preview of a run that only adds sketches drew nothing on Mark's Mac, so the box did nothing. Reported upstream in the next batch.

## Drawing the result
- Insert DXF and Save As DXF are in SolidCraft's "file" group, so the plugin draws with sketch.line: one call per loop. SolidCraft allows 256 calls per run by default; a shape that would need more is drawn as one smooth curve per loop within 0.005 mm.
- Splines are followed adaptively: each span halved until its chords are within 0.002 mm.
- Control-point splines are traced with de Boor from the knots SolidCraft reports. Fit-point splines (rare in DXF) are refused with a clear message.

## Workflow (0.2.0, agreed with Mark)
- Check, then compare bits, then apply: the panel's Change bit reopens the dialog (forms.open) with the check's settings and picks; a new check first clears the last one (its timeline folder and browser groups), so checks never pile up.
- The check in progress is kept in the design (storage, "check"): source sketch, settings, bit, the features and groups it made, and the panel's lines.
- Everything a check makes is in one group, "Inlay Fit preview (safe to delete)": a timeline folder and a group in the browser's sketches and bodies. No sprawl.
- Apply fix: deletes the red and blue (each sketch takes its fill), moves the fitted sketch out of the groups, renames it "<original> (fitted for <bit>)", hides the original. Discard: deletes the folder. Either way the record is cleared and the panel hides.
- The panel shows areas (mm²) lost and filled, not piece counts: a finer bit makes more but tinier slivers, and counts read as worse.
- Panel (0.2.1): titled "Check" (SolidCraft shows "Plugin · Inlay Fit · <title>"), opens 260 pt tall, lines kept under 32 characters; "Inlay Fit panel" in the ribbon brings it back. Bits have short names (PRESETS' third field) for the panel and the fitted sketch's name.
- Changes thinner than 0.02 mm (2 × area / outline length) aren't shown (0.2.1). SolidCraft's ellipse ground shadow puts a dark smudge under every shown body and a plugin can't opt out, so a sliver's shadow looked like a problem; the slivers going removes most of it. Asked upstream for a way to keep a body out of the shadow.
- "Show what changes" was removed: with no working preview its effect only showed after Run, which confused. Bring it back with a working preview.

## Next
- The list of changes in the panel, each lighting up when clicked.

## 0.3.0
- **Pocket and plug.** Apply makes both. The plug is the pocket mirrored left to right (it goes in face down), shrunk by the optional fit gap, placed beside it. Nothing else is shifted.
- **One outline per check.** Inlays within inlays are cut in stages, often with different bits, so a check is one layer. The picked outline is used whole: shapes inside it are not holes here.
- **Hiding the original.** On SolidCraft 0.60 a plugin run's hidden *sketches* are dropped when the run is kept; hidden browser *groups* are kept. So Apply moves the original into a hidden "Original drawing" group. Worth reporting upstream.

## 0.4.0
- **Apply asks about the plug.** Whether you want a plug, and how loose, is decided when you apply, so those settings live in Apply's own dialog (remembered), not in the check's.
- **Two panels.** Panel buttons can't be greyed out (SolidCraft 0.60), so after Apply the check panel is swapped for a "Fixed" panel with only the button that works, Check again.
- **The dialog hook always sends the remembered settings.** Each reply replaces the last one, so an empty reply (as when a shape was picked) put the schema defaults back. Values filled in or changed by hand are never replaced by a default.
- **Names.** Apply looks at the timeline's names and picks the first free number for the pocket and its plug together, so a pair always matches. (A failed command fails the whole run, even when its result is ignored, so names are checked first rather than tried.)

## 0.4.3
- **Keeping Apply off the ribbon.** SolidCraft lists every entry no panel widget runs. Apply is opened through its dialog (by apply-ask), so no button runs it; the Fixed panel's table names it as on-select (rows can't be selected, so it never fires), which marks it a panel helper. A plain way to hide an entry is on the upstream list.

## 0.4.9
- **Bit type, then size.** SolidCraft dropdowns can't show group headings or dividers (checked in its source, 0.60.2), so one sorted list would still be 21 rows with nothing marking TBN, inch and mm apart. Two fields instead: Bit type (`kind`: tbn, inch, mm, custom), then that type's size list (`bit_tbn`, `bit_inch`, `bit_mm`, shown only for their type). Short lists, and short titles that fit the docked dialog's narrow dropdown. The ids (`em-1/8`, `tbn-r1/32-5.38`) are unchanged.
- Settings saved by 0.4.8 (the remembered bit, a check in progress) name the bit in one `bit` field; `upgrade()` moves it into the new fields.

## 1.0.1
- SolidCraft 0.63's `x-solidcraft-dialog: false` (show-panel) and `x-solidcraft-submit-label` (Check, Apply) are used: 0.60.2 accepts and ignores them (checked with its CLI), so no `min_host_version` is needed. `plugin.preview` left `runtime.commands` (never called).
- Not yet `host_ui: false` for Apply: hosts before 0.63 refuse an entry that sets it, which would strand 0.60–0.62 users on an update they can't install. The never-shown "Fixed" panel stays until then.

## 1.0.0
- **The panel closes after Apply** (Mark: a panel with nothing left to do shouldn't stay up). It replaces 0.4.0's "Fixed" panel. That panel stays declared but is never shown: its table naming Apply as on-select is what keeps Apply off the ribbon.

## 0.4.10
- **Sketch names** (agreed with Mark): `<drawing> <what> · <bit>`, so a drawing's pockets and plugs sit together in the list. The bit stays in the name (it's what you need setting up the CAM job), cut down by `bits::short`: "EM" for end mill, a TBN's angle left out (Mark's TBNs each have their own size; the panel keeps the full name). "mirrored" is dropped from the plug's name: every plug is mirrored.
