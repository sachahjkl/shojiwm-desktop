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

Refused: a `gpu_canvas` with shaders. It would be faster per pixel, but every saver would be
WGSL, the preview would need its own GPU path, and vector shapes are cheap enough here.

## Time

`clock()` gives a frame-by-frame time while the view lives. The view steps at the saver's step time
and never runs more than four steps to catch up, as after the screens were off. When the layer
or the Control Panel page closes, its owner goes away, and the clock stops asking for frames: no
timer outlives the saver. Blank draws nothing and starts no clock.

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

Bubbles is the only saver with a see-through backdrop. The saver's layer has the namespace
`no_blur`, so the dimmed desktop shows through it unblurred.

## Options

`settings.rs` keeps `screensaverBubbles` (6 to 36) and `screensaverStarSpeed` (1 to 4). A saver
reads them once, when it starts. The preview starts again when the saver or an option changes.

## Commands

`shojiwm-shell msg screensaver preview` starts the chosen saver at once, as the Preview button
does; moving the mouse ends it.
