# Changelog

## 1.0.1
- On SolidCraft 0.63 and newer: the **Inlay Fit panel** button opens the panel straight away (no empty dialog first), and the dialogs' buttons say **Check** and **Apply** instead of Run. Older SolidCraft versions work as before.
- One fewer permission asked for: the plugin no longer lists a preview command it never used.

## 1.0.0
First release. Inlay Fit checks an inlay shape against your router bit and fixes it, so the pocket and the plug can both be cut and fit.
- Pick one outline (from an inserted DXF or any sketch) and your bit: a TBN, an inch or mm end mill, or your own.
- See what the bit can't make: red for parts too fine to cut, blue for spots too tight to reach, with the areas in the Check panel.
- Compare bits with Change bit, then Apply fix: you get the pocket and, if you want it, the mirrored plug with an optional fit gap. Your original drawing is kept, hidden.
- Inlays within inlays: check each layer on its own; every layer's plug lands inside the one around it.
- After Apply fix the panel closes: there's nothing left to do.

## 0.4.10
- **Shorter sketch names**: drawing first, then what it is, then the bit, short. `Sketch1 pocket · 1/32" TBN`, `Sketch1 plug · 1/32" TBN`, `Sketch1 pocket 2 · 3 mm EM`. While checking: `Check · 1/8" EM`, `Check · red`, `Check · blue`, in the group "Inlay Fit check (safe to delete)".
- The panel still gives the bit's full name, angle included.

## 0.4.9
- **Bit type, then size.** The bit is picked in two short lists: Bit type (TBN, End mill (inch), End mill (mm), Custom), then Size, which lists only that type's bits, smallest first. The old single list mixed every kind and unit together.
- Each type remembers its own last size; your last bit from 0.4.8 is carried over.
- Custom's own choice is now "Custom bit": End mill or TBN.

## 0.4.8
- TBNs are named by their tip radius, as they're sold: `1/32" TBN · 5.38°`, `1/16" TBN · 3.58°`, `0.25 mm TBN · 5.26°` (0.4.5–0.4.7 gave the tip's diameter, so 1/32" showed as 1/16").

## 0.4.7
- Tapered ball nose shortened to TBN (`1/16" tip TBN · 5.38°`), so more of the name fits SolidCraft 0.60.2's narrow docked dropdown.

## 0.4.6
- Bit names start with the size (`1/8" end mill · 3.175 mm`, `1/16" tip tapered · 5.38°`), so the part SolidCraft 0.60.2's narrow docked dialog shows says which bit it is. The depth label is "Inlay depth" again (a longer label only widened the label column).

## 0.4.5
- Tapered bits are named by their tip's diameter everywhere (the panel and the new sketches' names too), not "R" and a radius.
- Bit names say what the bit is in full: `End mill · 1/8" (3.175 mm)`, `Tapered ball nose · 1/16" tip · 5.38°`.
- "Inlay depth (tapered bits)": the longer label also widens SolidCraft 0.60.2's docked dialog, which sizes itself to its longest label, so the bit names show.

## 0.4.4
- Shorter bit names, the important part first (`1/8" end mill · 3.175 mm`, `R1/16" 3.58° tapered · 1.59 mm`), so they fit SolidCraft 0.60.2's narrower docked dialog.

## 0.4.3
- The stray "apply" button is gone from the ribbon and the Plugins menu. Apply is reached only through the panel's Apply fix.

## 0.4.2
- **Layers' plugs keep their places:** every layer of a drawing is mirrored about the same line, so an inner layer's plug lands inside its outer layer's plug, ready to cut.
- The colour key is back below the panel's table. (The short table was the panel's height: drag it taller once and it stays.)
- The Fixed panel just shows what was made; Check again is gone.

## 0.4.1
- The colour key sits above the panel's table, so the table shows all its lines again (text below a table squeezed it to two rows and the key was cut off).

## 0.4.0
- **Apply fix asks first:** make the mirrored plug too or not, and its fit gap. The fit gap left the check dialog, which is now only about the shape and the bit.
- **Your last bit stays picked** when you pick a shape (picking one used to reset it to 1/8").
- **After Apply, the panel shows what was made** with one button, **Check again**, instead of buttons that no longer did anything.
- **The panel never shows a check that's gone:** pressing a button with no check updates it.
- **Several layers from one drawing:** a second Apply in the same sketch used to fail on a name clash; now its pocket and plug are numbered ("pocket 2").

## 0.3.1
- Splines drawn through points (as some programs export them, e.g. VectorCraft) are followed now, exactly as SolidCraft draws them, instead of being refused.

## 0.3.0
- **Apply fix makes the pocket and the plug.** The plug is mirrored, since it goes in face down, and set beside the pocket.
- **Plug fit gap** (optional): the plug is made that much smaller all round.
- **One outline per check.** For an inlay within an inlay, check each layer on its own; clicking the outer outline uses all of it, not a ring.
- **Apply really hides your original** now. It's kept in an "Original drawing" group.
- After Apply, the panel says what was made, e.g. "Fixed for R1/16\" tapered".
- Clearer words: "Red: 7.5 mm² too fine to cut", "Blue: 4.1 mm² too tight to reach", with a colour key under the panel's table.

## 0.2.1
- The panel opens taller, with room for every line, and its lines are short enough not to be cut off ("1/8\" end mill", "Cuts 3.175 mm wide", "Red: 49.4 mm² can't be made").
- The panel is called "Check", so its title no longer says Inlay Fit twice.
- **Inlay Fit panel** in the ribbon brings the panel back after you close it.
- Changes thinner than 0.02 mm aren't shown: they're lost in the wood, and their ground shadows looked like problems.
- The fitted sketch is named with the bit's short name, e.g. "Sketch1 (fitted for 1/8\" end mill)".

## 0.2.0
- Check, compare, apply. A check shows the problem areas in red and blue; the new Inlay Fit panel lets you **Change bit** (the dialog opens with your shape picked), **Apply fix** (one fitted sketch named for the bit, your original kept hidden) or **Discard**.
- Checking again replaces the last check instead of piling up.
- Everything a check makes sits in one group, "Inlay Fit preview (safe to delete)", in the timeline and the browser.
- The panel shows the area lost and filled, so a finer bit plainly shows smaller numbers.
- "Show what changes" is gone: the colours always show (it may come back with a live preview).

## 0.1.5
- What changes is shown in solid colour, not just outlines: red for the parts your bit can't make, blue for what gets filled in. Easy to spot even in small corners.
- A stronger blue, so it can't be mistaken for grey.

## 0.1.4
- No Preview box: SolidCraft's preview showed nothing for new sketches, so the box did nothing. Run shows the result.

## 0.1.3
- Instead of circles, two sketches show exactly what changes: red for the parts your bit can't make, blue for what gets filled in. ("Mark the changes" is now "Show what changes".)

## 0.1.2
- The mark on a trimmed part (a beak, a tail tip) sits on its end, the part that's lost, not part way along it.
- Changes closer together than the bit's width share one mark.
- The dialog has one Fit heading; Inlay depth sits under Bit.

## 0.1.1
- Real artwork works: detailed shapes (bird silhouettes from an EPS) are fitted reliably at every bit size. The rounding is now done on an exact grid, so it can no longer drop part of a shape.
- The fitted outline is drawn as fine lines that follow every curve within 0.002 mm, so even very detailed shapes draw in one go.

## 0.1.0
- First test version: checks a shape against a bit (end mill or tapered ball nose, 20 common sizes or your own), makes the fitted sketch and marks every change.
