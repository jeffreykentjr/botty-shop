---
# Look tokens for the showcase (game-dev contract (c)). src/look.js and style.css read the same values.
version: 1
name: botty-shop-showcase
palette:
  ink: "#1d2329"
  paper: "#f1ece2"
  accent: "#f2b33d"
  world: ["#5d646a", "#454b51", "#b9a46a", "#83924f", "#3f5a47", "#bf4a38", "#dcc07a", "#e5782e", "#9aa4aa", "#8b4e33", "#93bdd6", "#efd6b4"]
ramps:
  bands: 3
  stops: [0.0, 0.4, 0.78]
  shadow_shift: { hue: 228, amount: 0.3 }
outline:
  px: 2
  ink_px: 0
  color: ink
  categories: [building, prop, vegetation]   # cars count as props
material_cap: 40
budgets:
  triangles: 250000
type_scale:
  family_display: "Barlow Condensed"
  family_text: "Barlow"
  base_px: 18
  ratio: 1.333
  steps: [14, 18, 24, 40, 72]
  min_px: 14
motion:
  reduce_motion: true
  shake_max_px: 12
never:
  - id: no-raw-material
    rule: "No material outside look.toon, the outline hull and the fx shaders."
  - id: no-foreign-texture
    rule: "No texture or material survives the import of a part GLB; parts are recolored by material name."
  - id: no-bloom
    rule: "No bloom, depth of field, motion blur or other post pass."
  - id: no-default-font
    rule: "No Inter, Space Grotesk, Roboto, Arial or system sans anywhere."
  - id: no-purple-gradient
    rule: "No purple or violet gradient on any surface or panel."
  - id: no-eyebrow-caps
    rule: "No tracked all-caps label above a heading."
  - id: no-containers
    rule: "No cards, boxed panels or pills; the part list sits on a shade, the HUD on the picture."
  - id: no-second-accent
    rule: "Never use the amber accent for anything but the focused row, the Drive button and the best lap; the refusal red only marks a refused part."
  - id: no-mixed-stage
    rule: "No blockout geometry next to final geometry; the course is all final, the parts are all released."
  - id: no-texture-files
    rule: "No image textures; every surface is a flat color, a vertex color or a procedural stripe."
references:
  - id: ref-paddock
    path: target/showcase-shots/garage.png
    takes: "Value contrast of the car against the paddock apron and the part list shade"
  - id: ref-loop
    path: target/showcase-shots/drive-corner.png
    takes: "Band count and outline weight on the car and barriers at the chase camera"
  - id: ref-slide
    path: target/showcase-shots/drive-drift.png
    takes: "How much smoke and skid a slide leaves: readable, never covering the car"
---

## Subject

A small club test loop in dry late-summer hills, with a pit shed where cars are built from released parts.

- Corrugated tin shed roof, sun-faded, rust at the laps
- Armco rail on dark timber posts, scuffed where cars touched it
- Red and cream curbs, paint worn pale on the apexes
- Straw bales stacked two deep on the outside of the hairpins
- Orange traffic cones with a cream band, knocked about

The garage frame opens on the car on the turntable in front of the shed.

## References

- ref-paddock: the car must stay the brightest, most saturated thing against the apron and the shade.
- ref-loop: three bands and a two-pixel ink line at the chase distance; no thinner, no heavier.
- ref-slide: smoke stays thin enough to see the car and its skid marks through it.

## Palette

Ink is the outline and text color, the shade behind the part list and the dark of tires. Paper is the cream of the curbs, cone bands and the UI text. The accent is amber: it marks what the player acts on (the focused row, Drive) and the best lap. The world colors, in token order: asphalt, tar seams, dry grass, mown grass, pines, curb red, straw, cone orange, tin, rust, sky and the warm haze at the horizon.

## Line and shading

Three toon bands; shadows lean cool blue from the hemisphere fill under a warm sun. Cars, the shed, barriers, props and trees carry a constant two-pixel inverted-hull outline in ink. Neutral tone mapping, MSAA, no post passes.

## Type

Barlow Condensed for car names, values, lap times and speed, the condensed face of signwriting on pit boards. Barlow for labels and key hints. Five steps: 14, 18, 24, 40 and 72 px.

## Motion

Building: the body drops in, wheels slide in from the sides, fittings drop from above, each with a squash on landing. A refused tire slides at the arch, bounces off and slides away. Driving: rotation-only camera shake on wall hits and scrapes, capped at 1.2 degrees. Reduced motion (the setting, or the system preference) makes every build move a cut and turns shake off.

## Never

The list in the tokens is the whole list. no-raw-material, no-foreign-texture and no-texture-files hold because `look.js` is the only material factory and `car.js` disposes every imported material; the playtest's scene report lists materials. The rest are checked by eye in the critique pass on the screenshots.
