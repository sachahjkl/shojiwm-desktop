# Screen savers

The screen saver runs after the chosen minutes without input, on every screen, until the mouse
moves or a key is pressed (`dialogs/mod.rs`, one overlay layer per screen). The Control Panel's
Lock screen page chooses it, shows it live in a small monitor, and holds its options.

## One saver, one module

Each saver is a module of `crates/shell/src/savers/` that implements `Saver`:

- `new(width, height, options)`: the saver for a box of that size, in logical pixels. Sizes and
  speeds scale with the box, so the preview looks like the full screen.
- `step(dt)`: moves on by `dt` seconds, always its `step_time()`: 30 steps a second, 20 for
  Aurora, whose slow curtains do not need more and cost the most to draw.
- `draw(canvas)`: draws all of itself onto a `Canvas`, as filled or stroked paths and lines of
  text, back to front.
- `capacity()`: the most shapes and texts it draws, and `backdrop()`: the colour behind it.

The solid (3D) savers implement `solid::Scene` instead (see below).

`savers::view(id, width, height)` runs one in a box. The full-screen layer and the preview call
it the same way: there is one code path.

## The canvas is immediate, the tree is retained

A saver draws all of itself at each step. That is simple to write, but AntiWebUI keeps a tree of
`svg` nodes, and work there is proportional to what changes. So `view` makes `capacity()` shape
nodes once and, after each draw, gives each node only what changed: its outline, its transform
or its paint, each a signal set only when different.

- A shape that only moves keeps its outline (`Rc<BezPath>`, compared by pointer first): the
  renderer then reuses its coverage when the move is a whole number of pixels.
- A shape that does not change costs nothing: the bubbles' paints, the stars of Aurora's sky, a
  finished Neon line.
- Many small shapes of one look go into one path (the stars of Starfield in eight brightness
  groups): one node instead of hundreds.

The flat savers stay on this path: vector shapes are cheap enough for them, and porting them to
shaders would make each one WGSL for no visible gain.

## The solid savers draw on the GPU

Tubes, Light tunnel and Crystals are 3D: lit, glossy solids with depth. Vector shapes cannot do
that, so they draw with AntiWebUI's `gpu_canvas`, a box that a wgpu pass fills on the device that
draws the window (`savers/solid/`).

- **A solid saver is a `Scene`**: the same `step(dt)` as a `Saver`, and `draw(frame)` that fills a
  `Frame`: a camera, a background that is also the fog, and instances of a few built-in meshes
  (sphere, open cylinder, hexagonal ring, polyhedra), each with a model matrix, a colour and a
  material. The saver never touches wgpu.
- **One painter draws every scene** (`solid/painter.rs`): one pipeline, one vertex buffer that
  holds all meshes, one instance buffer written once per step, one instanced draw per mesh. The
  shader lights in linear light (two lights, a Blinn-Phong highlight, a rim, an emissive part) and
  fades into the fog with distance.
- **The CPU only moves the scene**: a step builds a few hundred instances and writes them with
  one `write_buffer`. Vertices, lighting and pixels are GPU work. A frame is drawn only when a step
  changed the props (`Shot`, compared by its serial number).
- **4× MSAA, except on a software renderer** (lavapipe, llvmpipe): there each sample is CPU work.
- **Nothing outlives the saver**: the painter (pipeline, buffers, the multisampled and depth
  targets) belongs to the canvas node, which goes with the layer or the Control Panel page. The
  device is the window's own; no other device or surface is made.
- **The preview is the same canvas** in the small monitor: it draws as many pixels as the box
  has, so it costs less than the full screen.

Refused: a layer surface of our own with its own wgpu device. It would duplicate what
`gpu_canvas` gives (presentation, scale, damage) and keep a second device for nothing.

## Time

`steps` in `savers/mod.rs` paces both kinds of saver. A timer sleeps until the next step is
due, then asks for one frame, and the step runs in that frame. The step stays in time with the
display, and the UI wakes once per step.

- Refused: `clock()`, a frame on every refresh of the display. Such a frame costs about as much
  as a frame that draws, so a 30-step saver paid for 60 or 144 frames a second.
- The steps count from the start time. After a long wait, as after the screens were off, at most
  four steps run to catch up. While the screens are off, no frame comes and nothing runs.
- A signal made in the view's owner tells the timer and the frame whether the view still lives.
  When the layer or the Control Panel page closes, the chain stops at its next link. Blank draws
  nothing and starts no timer.

## The savers

| id          | What it shows                                                                                        | Options  |
| ----------- | ---------------------------------------------------------------------------------------------------- | -------- |
| `blank`     | Black.                                                                                               |          |
| `aurora`    | Curtains of green, teal and violet light waving over a starry night and hills.                       |          |
| `bubbles`   | Soap bubbles that drift, wobble and bounce off the edges and each other, over the dimmed screen.     | How many |
| `clock`     | The time and the date, drifting slowly to spare the screen, with a line that fills over each minute. |          |
| `mystify`   | Two four-sided shapes whose corners bounce, with fading trails.                                      |          |
| `neon`      | Neon lines that grow on a grid, turn with rounded corners, then fade and start again.                |          |
| `ribbons`   | Wide bands of colour that curl, twist and fade behind their heads.                                   |          |
| `starfield` | Flying through stars.                                                                                | Speed    |
| `tubes`     | Glossy pipes that grow through a 3D grid with ball joints, fill it, then clear and start again.      |          |
| `tunnel`    | A flight down a winding tunnel of glowing, turning hexagonal rings.                                  |          |
| `crystals`  | Faceted jewels that turn slowly and drift toward the eye out of the dark.                            |          |

Bubbles is the only saver with a see-through backdrop. The saver's layer has the namespace
`no_blur`, so the dimmed desktop shows through it unblurred.

## Options

`settings.rs` keeps `screensaverBubbles` (6 to 36) and `screensaverStarSpeed` (1 to 4). A saver
reads them once, when it starts. The preview starts again when the saver or an option changes.

## Commands

`shojiwm-shell msg screensaver preview` starts the chosen saver at once, as the Preview button
does; moving the mouse ends it.
