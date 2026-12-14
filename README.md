# Inlay Fit

Inlay checking for [SolidCraft](https://github.com/tangency-labs/solidcraft): it checks an inlay
shape against your router bit, shows every spot the bit can't cut, and makes a pocket and a
mirrored plug that the bit can cut, so they fit. Works with TBNs (tapered ball nose bits) at your
inlay depth, inch and mm end mills, or your own bit.

![A hummingbird checked for a 1/16" TBN: red where it's too fine to cut](docs/workshop/02-check.jpg)

## Install

1. Download `inlay-fit-<version>.zip` from the [latest release](../../releases/latest).
2. In SolidCraft, open **File ▸ Plugins…**, click **Install plugin…** and pick the zip.
3. Review what it asks for and approve it. It asks for no files, no network and no clock: only
   ordinary modelling commands, its own data in the design (the check in progress) and your last
   settings.

Or, without downloading: in **File ▸ Plugins…** click **Install from URL…**, paste
`https://github.com/trentster/inlay-fit` and click **Review package**.

SolidCraft offers new versions on the plugin's card in **File ▸ Plugins…** when they're released.

You need SolidCraft 0.60 or newer. Tested on 0.60.2 and 0.63.

## Use

1. Bring your design in: **Insert DXF** (or draw a closed outline in a sketch).
2. Click **Inlay Fit** on the ribbon, click inside one outline, and pick the **Bit type** (TBN,
   End mill (inch), End mill (mm) or Custom) and its **Size**. For a TBN, set the **Inlay depth**
   too. Click **Run**.
3. Look at the result:
   - **red**: the parts of your shape the bit can't make
   - **blue**: the gaps and tight corners that get filled in
   - the thin outline: the shape your bit can cut
4. In the **Check** panel:
   - **Change bit** opens the dialog again with your shape picked. Try another bit and Run: the new
     check replaces the old one, and the panel shows how much is lost and filled, so you can compare.
   - **Apply fix** when you're happy. It asks whether to make the **plug** too and, if so, a
     **Plug fit gap**: the plug is made that much smaller all round, so it presses in without
     forcing. You get the pocket sketch and the plug, and the panel closes.
   - **Discard** takes the check away and leaves your drawing as it was.

While you're checking, everything Inlay Fit makes sits in one group,
**Inlay Fit check (safe to delete)**.

### The pocket and the plug

Apply fix makes `<drawing> pocket · <bit>` and, if you asked for it, `<drawing> plug · <bit>`:
the pocket mirrored (it goes in face down) and set beside it. Your original drawing is kept,
hidden, in an **Original drawing** group.

### An inlay within an inlay

Check each layer on its own, often with a different bit. Clicking the outer outline uses all of it;
the shapes drawn inside it are the next layer's check. A second layer from the same drawing is
numbered (`pocket 2`, `plug 2`), and every layer is mirrored about the same line, so an inner
layer's plug lands inside its outer layer's plug.

### Bits

- **TBNs** are named by tip radius, as they're sold, with their angle **per side**. For a custom
  TBN, enter the angle per side as most makers print it; if yours gives the full (included) angle,
  enter half.
- **Extra rounding** rounds every corner a little more than the bit needs, for an easier fit.
- Your last bit is remembered, and each bit type remembers its own last size.

## How it works

Imagine a coin the size of your bit rolled around the inside of the shape, then around the outside.
Anywhere the coin can't reach, the bit can't cut either:

- sharp points and corners are rounded to the bit's radius
- gaps narrower than the bit are filled
- parts narrower than the bit are trimmed

A TBN gets wider the deeper it cuts, so Inlay Fit rounds to its width at the inlay depth. The fitted
outline is made of fine lines that follow every curve within 0.002 mm, and splines are followed
whether they're drawn with control points or through points.

## Build

You need Rust with the `wasm32-unknown-unknown` target and [wasm-tools](https://github.com/bytecodealliance/wasm-tools).

```sh
./build.sh                                     # dist/inlay-fit/ (plugin.json, plugin.wasm, icons)
cargo test --lib                               # unit tests
SOLIDCRAFT_CLI=solidcraft-cli python3 tests/cli_test.py   # end-to-end, on real DXF drawings
```

Publishing a GitHub release tagged `v<version>` builds the plugin and attaches the zip to it.

## Licence

MIT
