export const DSL_REFERENCE = [
  "### Structure and scope",
  "- A UTF-8 file has exactly one `blade { ... }` with at least one surviving mesh and exactly one each of `grip { ... }`, `trail { ... }`, and `on frame { ... }`. All four blocks are required, at most once, in any order. Top-level `let name = value` declarations are optional. Start directly with the source, with no version header.",
  "- Use ASCII names matching `[A-Za-z_][A-Za-z0-9_]*`. `//` comments run to the end of the line. ASCII whitespace can separate tokens, including arguments, arithmetic operators, and calls in a method chain. A chain can continue on the next line with `.move(...)`. Newlines do not end statements. Keep each signed number and unit together (e.g. `-75mm`), and keep identifiers and colors such as `#40C080` intact. Splitting `52` from `mm` with a newline fails. Omit semicolons and trailing commas.",
  "- Declare a user-adjustable number with `param width = 30mm range(20mm, 60mm) step(5mm) label(\"Blade width\")`. The numeric default, range, and step must use matching dimensions. The label is optional. Studio uses the default and PC players can change it in the ScriptSaber menu.",
  "- Global `let` can define numbers, fixed color literals, materials, MatCaps, and texture patterns. Declare values before use. Inside `blade` or `grip`, `let` can define numbers, closed paths, and meshes. A local name can shadow a global name, and locals belong to their own block. Bindings are immutable. Every surviving mesh binding renders automatically. `delete name` removes a live mesh from that block and frees its name and budget for reuse.",
  "",
  "### Geometry and coordinates",
  "- XY is the cross-section plane. Z = 0 is the blade root at the grip boundary, +Z points toward the blade tip, and −Z toward the grip. Typical blade length is 700–1000 mm and typical grip length is 140–180 mm.",
  "- `box(x, y, z)` takes three positional full sizes. `cylinder(radius, length)` takes two positional sizes and runs along Z. Both start centered at the origin. For a 700 mm blade write `.move(z = 350mm)` and for a 150 mm grip write `.move(z = -75mm)`. Calculate the half-length before writing the offset.",
  "- In the same block, bind a path with `let outline = path2(x, y).lineTo(x, y).cubicTo(control1 = (x, y), control2 = (x, y), end = (x, y)).close()`. Use any needed sequence of line and cubic segments, then `.close()`. Cubic points use inline `(x, y)` length pairs, with named arguments in that order. Bind individual coordinates as numbers if you want to reuse them. The completed outline must be a simple non-self-intersecting polygon with nonzero area.",
  "- `outline.extrude(length)` or `outline.extrude(length, endScale = s)` creates a mesh from Z = 0 to +length. The optional decimal `s` scales the tip section around the XY origin, with `0 < s <= 1` and default `1`. The receiver must be an already-bound closed path in that block.",
  "- Primitive sizes and extrusion length are positive length literals. `.move(z = distance)` and its `x` and `y` forms take one to three distinct named axes in any order. Offsets are signed length literals, accumulate across calls, and default to zero for omitted axes. Length units are `mm`, `cm`, and `m`. Use plain decimals such as `0.5mm` with digits before and after any decimal point.",
  "- Static numeric bindings and path coordinates accept earlier in-scope numbers, parentheses, and `+`, `-`, `*`, `/`. Static numeric units also include `deg`, `s`, and `ms`. Addition and subtraction require matching dimensions. Multiplication requires a scalar operand. Division by a nonzero scalar preserves the dimension, division of matching dimensions yields a scalar, and length divided by time yields speed. Use literals for primitive sizes, extrusion length, end scale, and movement offsets.",
  "- Per hand, blade and grip share a budget of 32 live meshes and 20,000 live vertices. Boxes use 24 vertices, cylinders use 132, and an extrusion uses six times the number of points in its closed perimeter. At most 512 points may be sampled per path before closing, including the initial point, one per `.lineTo`, and 24 per `.cubicTo`.",
  "",
  "### Materials, colors, and surfaces",
  "- Fixed colors are six-digit sRGB literals such as `#40C080` or a previous global color binding such as `let green = #40C080`. Mesh and material base colors also accept `context.playerColor`, the default. Emission takes an unsigned unitless decimal from 0 through 8, with default 1.",
  "- Define a global material with `material()` followed by any of `.color(color)`, `.emission(multiplier)`, `.matcap(capName)`, `.texture(colorPattern)`, and `.normalMap(normalPattern)`, at most once each. On a mesh construction use `.material(materialName)`, `.color(color)`, or `.emission(multiplier)` alongside `.move(...)`. Calls apply in order. Applying a material replaces the mesh's current material settings. Use a named material for surface settings.",
  "- `texture.stripes(along = u, repeat = n, colors = (a, b))` takes literal `u` or `v`, an unsigned integer from 1 through 256, and two fixed colors. `texture.noise(scale = length, seed = n)` takes a positive length literal and a 32-bit unsigned integer from 0 through 4294967295.",
  "- Raw noise is a valid color pattern and defaults to range `[0, 1]`. Call `.range(min, max)` on raw noise for a color pattern with decimal bounds `0 <= min <= max <= 1`. Call `.toNormal(height = length)` on raw noise for a normal pattern, using a positive length literal. Use the constructor inline or bind it globally for reuse.",
  "- Define a global `matcap()` with optional `.color(fixedColor)` (default white) and up to two `.light(angle = a, tilt = t, intensity = i, color = fixedColor, width = w)` calls. Use decimal `deg` literals for angle (0–360deg), tilt (0–90deg), and width (`0 < w <= 90deg`, with cosine representable below 1). Intensity is a decimal from 0 through 8. Named surface arguments follow the indicated order.",
  "",
  "### Trail and frame updates",
  "- Inside `trail`, bind `let name = stock`, `plane(...)`, or `line(...)`, or remove a live binding with `delete name`. At most 32 trail bindings may survive. `stock` is the game's standard trail, takes no arguments, cannot be chained, and may be bound once per hand. `plane(bottom = length, top = length, ...)` is a swing-plane ribbon with `bottom >= 0` and `top > bottom`. `line(z = length, width = length, ...)` tracks a point with `z >= 0` and `0 < width <= 100mm`. Optional named arguments in any order are `duration` (default `150ms`, greater than 0 and at most `2s`), `opacity` (0–1, default 1), `color` (default `context.playerColor`), and `emission` (0–8, default 1). An empty `trail {}` disables the game's standard trail and draws no custom trail.",
  "- Inside `on frame`, use numeric `let` bindings and `blade.name.color(...)` or `grip.name.color(...)` to update a mesh that has already survived its geometry block. Frame numbers can read earlier frame-local numbers and `saber.speed` (each hand's speed in m/s). The name `saber` is reserved in this block. Trail color updates are not available yet; the frame block references only blade and grip meshes. Frame literals can be unitless or use `mm`, `cm`, `m`, `ms`, or `s`. Write a speed constant as a length over a time, such as `8m / 1s`.",
  "- Frame numbers support parentheses, division by a positive constant of compatible dimension, and `.clamp(min, max)` on a unitless value with ordered unitless constant bounds. For color, supply a fixed color or `mix(fixedA, fixedB, amount)` with a scalar amount clamped to 0–1 during evaluation. Fixed colors can be global, while frame numerical bindings are local. Frame limits are 128 statement/expression steps and 16 nesting levels.",
  "",
  "### Unsupported features",
  "- The DSL has no loops (`for` or `while`), user-defined functions, rotations such as `.rotate(...)`, `cone(...)`, `circle(...)`, boolean mesh operations, `meta {}`, `param`, `handle {}`, or `context.swingSpeed`.",
  "- For a near-conical or tapered circular shape, approximate a circle with `cubicTo` segments in a closed `path2` and use `.extrude(length, endScale = s)` with a small positive `s`.",
].join("\n");

export const VERIFIED_EXAMPLES = [
  {
    title: "Box blade and cylindrical grip",
    source: `let steel = material().color(#AEBED4).emission(1.1)
let wrap = material().color(#383E4C)

blade {
    // Z spans 0mm to 700mm.
    let body = box(44mm, 12mm, 700mm).move(z = 350mm).material(steel)
}

grip {
    // Z spans -150mm to 0mm.
    let sleeve = cylinder(19mm, 150mm).move(z = -75mm).material(wrap)
}

trail {
    let ribbon = plane(bottom = 0mm, top = 700mm, color = #AEBED4)
}

on frame {}
`,
  },
  {
    title: "Curved taper with a speed-responsive finish",
    source: `let rest = #275AA4
let fast = #7DF7FF
let cap = matcap().color(#B0BBCB)
    .light(angle = 40deg, tilt = 30deg, intensity = 0.8, color = #E6F5FF, width = 40deg)
let grain = texture.noise(scale = 3mm, seed = 7)
let steel = material().color(rest).matcap(cap).texture(grain.range(0.85, 1))
    .normalMap(grain.toNormal(height = 0.12mm))

blade {
    let outline = path2(-18mm, -4mm)
        .lineTo(18mm, -4mm)
        .cubicTo(control1 = (23mm, -4mm), control2 = (23mm, 4mm), end = (18mm, 4mm))
        .lineTo(-18mm, 4mm)
        .cubicTo(control1 = (-23mm, 4mm), control2 = (-23mm, -4mm), end = (-18mm, -4mm))
        .close()
    let body = outline.extrude(780mm, endScale = 0.12).material(steel)
}

grip {}

trail {
    let standard = stock
}

on frame {
    let t = (saber.speed / (8m / 1s)).clamp(0, 1)
    blade.body.color(mix(rest, fast, t))
}
`,
  },
  {
    title: "UV-striped grip and player-colored blade",
    source: `let bands = texture.stripes(along = v, repeat = 12, colors = (#E1C898, #514331))
let wrapFinish = material().color(#E0D2B9).texture(bands)

blade {
    let core = cylinder(6mm, 720mm).move(z = 360mm).color(context.playerColor)
}

grip {
    let wrap = cylinder(18mm, 160mm).move(z = -80mm).material(wrapFinish)
}

trail {
    let tipLine = line(z = 720mm, width = 8mm, color = #E0D2B9)
}

on frame {}
`,
  },
] as const;
