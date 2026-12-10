//! The screen savers. Each one is a [`Saver`] in its own module: it moves on by fixed steps and
//! draws all of itself onto a [`Canvas`]. [`view`] runs one in a box of any size, so the
//! full-screen layer and the Control Panel's preview run the same code. See
//! `src/md/features/screen-savers.md`.

mod aurora;
mod bubbles;
mod clock;
mod crystals;
mod mystify;
mod neon;
mod ribbons;
pub mod solid;
mod starfield;
mod tubes;
mod tunnel;

use crate::settings::{Settings, settings};
use anti_webui::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};
pub use svg::Transform as Affine;
pub use svg::kurbo::BezPath;

/// The time of one step, in seconds, unless a saver says otherwise: 30 steps a second.
pub const STEP: f32 = 1.0 / 30.0;
/// After a long wait, as when the screens were off, at most this many steps run to catch up.
const CATCH_UP: u64 = 4;

/// A screen saver: what it shows moves on by steps and is drawn again after each.
pub trait Saver {
    /// The most shapes and texts it draws in one step.
    fn capacity(&self) -> Capacity;
    /// What is behind what it draws.
    fn backdrop(&self) -> Color {
        Color::BLACK
    }
    /// The time between two steps, in seconds. Slow motion can take fewer steps: each step
    /// draws again.
    fn step_time(&self) -> f32 {
        STEP
    }
    /// Moves on by `dt` seconds, always `step_time()`.
    fn step(&mut self, dt: f32);
    /// Draws all of itself, back to front.
    fn draw(&self, canvas: &mut Canvas);
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Capacity {
    pub shapes: usize,
    pub labels: usize,
}

/// What the savers take from the settings, read when one starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// How many bubbles Bubbles shows.
    pub bubbles: usize,
    /// Starfield's speed, 1 (slow) to 4 (warp).
    pub star_speed: u8,
}

impl Options {
    pub fn of(s: &Settings) -> Self {
        Self {
            bubbles: s.screensaver_bubbles.clamp(1, 60) as usize,
            star_speed: s.screensaver_star_speed.clamp(1, 4) as u8,
        }
    }
}

/// How a saver is made, which says how it is drawn.
#[derive(Clone, Copy)]
enum Make {
    /// Flat shapes for a box of a width and a height, drawn by the toolkit.
    Flat(fn(f32, f32, &Options) -> Box<dyn Saver>),
    /// A 3D scene, drawn on the GPU.
    Solid(solid::Make),
}

/// A saver as the Control Panel lists it.
pub struct Kind {
    /// As `settings.screensaver` keeps it.
    pub id: &'static str,
    pub label: &'static str,
    /// `None` draws nothing: the screen stays black.
    make: Option<Make>,
}

/// "none" first: no screen saver at all. The others in the order of their names.
pub const KINDS: &[Kind] = &[
    Kind {
        id: "none",
        label: "(None)",
        make: None,
    },
    Kind {
        id: "aurora",
        label: "Aurora",
        make: Some(Make::Flat(|w, h, _| Box::new(aurora::Aurora::new(w, h)))),
    },
    Kind {
        id: "blank",
        label: "Blank",
        make: None,
    },
    Kind {
        id: "bubbles",
        label: "Bubbles",
        make: Some(Make::Flat(|w, h, o| {
            Box::new(bubbles::Bubbles::new(w, h, o.bubbles))
        })),
    },
    Kind {
        id: "clock",
        label: "Clock",
        make: Some(Make::Flat(|w, h, _| Box::new(clock::Clock::new(w, h)))),
    },
    Kind {
        id: "crystals",
        label: "Crystals",
        make: Some(Make::Solid(|a, _| Box::new(crystals::Crystals::new(a)))),
    },
    Kind {
        id: "tunnel",
        label: "Light tunnel",
        make: Some(Make::Solid(|_, _| Box::new(tunnel::Tunnel::new()))),
    },
    Kind {
        id: "mystify",
        label: "Mystify",
        make: Some(Make::Flat(|w, h, _| Box::new(mystify::Mystify::new(w, h)))),
    },
    Kind {
        id: "neon",
        label: "Neon lines",
        make: Some(Make::Flat(|w, h, _| Box::new(neon::Neon::new(w, h)))),
    },
    Kind {
        id: "ribbons",
        label: "Ribbons",
        make: Some(Make::Flat(|w, h, _| Box::new(ribbons::Ribbons::new(w, h)))),
    },
    Kind {
        id: "starfield",
        label: "Starfield",
        make: Some(Make::Flat(|w, h, o| {
            Box::new(starfield::Starfield::new(w, h, o.star_speed))
        })),
    },
    Kind {
        id: "tubes",
        label: "Tubes",
        make: Some(Make::Solid(|a, _| Box::new(tubes::Tubes::new(a)))),
    },
];

/// How the inside and the outline of a shape are painted.
#[derive(Clone, Debug, PartialEq)]
pub struct Paint {
    pub fill: SvgPaint,
    pub stroke: SvgPaint,
    pub width: f32,
    pub cap: LineCap,
    pub join: LineJoin,
}

impl Paint {
    /// The inside only.
    pub fn fill(paint: impl Into<SvgPaint>) -> Self {
        Self {
            fill: paint.into(),
            ..Self::none()
        }
    }

    /// The outline only, `width` wide, with round ends and corners.
    pub fn stroke(paint: impl Into<SvgPaint>, width: f32) -> Self {
        Self {
            stroke: paint.into(),
            width,
            cap: LineCap::Round,
            join: LineJoin::Round,
            ..Self::none()
        }
    }

    fn none() -> Self {
        Self {
            fill: SvgPaint::None,
            stroke: SvgPaint::None,
            width: 1.0,
            cap: LineCap::Butt,
            join: LineJoin::Miter,
        }
    }
}

struct Shape {
    geometry: Rc<BezPath>,
    transform: Affine,
    paint: Paint,
}

/// A line of text, centred on `x, y`.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub weight: FontWeight,
    pub colour: Color,
}

/// What a saver draws in one step, back to front.
#[derive(Default)]
pub struct Canvas {
    shapes: Vec<Shape>,
    labels: Vec<Label>,
    opacity: f32,
}

impl Canvas {
    /// `geometry` moved by `transform`. Keep the same `Rc` for a shape that only moves: its
    /// outline then is not prepared again.
    pub fn shape(&mut self, geometry: &Rc<BezPath>, transform: Affine, paint: Paint) {
        self.shapes.push(Shape {
            geometry: geometry.clone(),
            transform,
            paint,
        });
    }

    /// A path made for this step.
    pub fn path(&mut self, geometry: BezPath, paint: Paint) {
        self.shapes.push(Shape {
            geometry: Rc::new(geometry),
            transform: Affine::IDENTITY,
            paint,
        });
    }

    pub fn label(&mut self, label: Label) {
        self.labels.push(label);
    }

    /// How much of all of it shows, from 0 to 1.
    pub fn opacity(&mut self, opacity: f32) {
        self.opacity = opacity.clamp(0.0, 1.0);
    }

    fn clear(&mut self) {
        self.shapes.clear();
        self.labels.clear();
        self.opacity = 1.0;
    }
}

/// One shape node: each part changes only when the saver drew it differently.
#[derive(Clone, Copy)]
struct ShapeSlot {
    geometry: Signal<Rc<BezPath>>,
    transform: Signal<Affine>,
    paint: Signal<Paint>,
}

#[derive(Clone, Copy)]
struct LabelSlot {
    label: Signal<Option<Label>>,
}

impl ShapeSlot {
    fn new(empty: &Rc<BezPath>) -> Self {
        Self {
            geometry: signal(empty.clone()),
            transform: signal(Affine::IDENTITY),
            paint: signal(Paint::none()),
        }
    }

    fn set(&self, geometry: &Rc<BezPath>, transform: Affine, paint: &Paint) {
        // By pointer first: comparing two outlines point by point is the slow way.
        let same = self
            .geometry
            .with_untracked(|g| Rc::ptr_eq(g, geometry) || **g == **geometry);
        if !same {
            self.geometry.set(geometry.clone());
        }
        self.transform.set_if_changed(transform);
        if self.paint.with_untracked(|p| p != paint) {
            self.paint.set(paint.clone());
        }
    }

    fn view(self) -> impl IntoView {
        let ShapeSlot {
            geometry,
            transform,
            paint,
        } = self;
        svg::path(move || geometry.with(|g| (**g).clone()))
            .dyn_transform(move || transform.get())
            .dyn_style(move |s| {
                paint.with(|p| {
                    s.fill(p.fill.clone())
                        .stroke(p.stroke.clone())
                        .stroke_width(p.width)
                        .line_cap(p.cap)
                        .line_join(p.join)
                })
            })
    }
}

impl LabelSlot {
    fn view(self) -> impl IntoView {
        let label = self.label;
        svg::group()
            .dyn_transform(move || {
                label.with(|l| {
                    l.as_ref().map_or(Affine::IDENTITY, |l| {
                        Affine::translation(l.x as f64, l.y as f64)
                    })
                })
            })
            .child(
                svg::text(move || {
                    label
                        .with(|l| l.as_ref().map(|l| l.text.clone()))
                        .unwrap_or_default()
                })
                .anchor(svg::TextAnchor::Middle)
                .baseline(svg::TextBaseline::Middle)
                .dyn_style(move |s| {
                    let s = s.font_family(crate::ui::font()).whitespace_nowrap();
                    label.with(|l| match l {
                        Some(l) => s.text_size(l.size).font_weight(l.weight).fill(l.colour),
                        None => s.fill(SvgPaint::None),
                    })
                }),
            )
    }
}

/// Gives the slots what the canvas holds now; the slots past it are emptied.
fn show(canvas: &Canvas, shapes: &[ShapeSlot], labels: &[LabelSlot], empty: &Rc<BezPath>) {
    let blank = Paint::none();
    for (i, slot) in shapes.iter().enumerate() {
        match canvas.shapes.get(i) {
            Some(s) => slot.set(&s.geometry, s.transform, &s.paint),
            None => slot.set(empty, Affine::IDENTITY, &blank),
        }
    }
    for (i, slot) in labels.iter().enumerate() {
        slot.label.set_if_changed(canvas.labels.get(i).cloned());
    }
}

/// The saver `id` running in a box `width` by `height`, with the options of the settings now.
/// An id it does not know, "none" and "blank" show black.
pub fn view(id: &str, width: f32, height: f32) -> Div {
    let options = untrack(|| settings().with(Options::of));
    let base = div().w(width).h(height).overflow_clip();
    let saver = match KINDS.iter().find(|k| k.id == id).and_then(|k| k.make) {
        None => return base.bg(Color::BLACK),
        Some(Make::Solid(make)) => return solid::view(make, width, height, &options),
        Some(Make::Flat(make)) => make(width, height, &options),
    };
    let capacity = saver.capacity();
    let backdrop = saver.backdrop();
    let step = saver.step_time();
    let saver = Rc::new(RefCell::new(saver));
    let empty = Rc::new(BezPath::new());
    let shapes: Vec<ShapeSlot> = (0..capacity.shapes)
        .map(|_| ShapeSlot::new(&empty))
        .collect();
    let labels: Vec<LabelSlot> = (0..capacity.labels)
        .map(|_| LabelSlot {
            label: signal(None),
        })
        .collect();
    let opacity = signal(1.0f32);
    let canvas = Rc::new(RefCell::new(Canvas::default()));
    let draw = {
        let (saver, canvas, shapes, labels, empty) = (
            saver.clone(),
            canvas.clone(),
            shapes.clone(),
            labels.clone(),
            empty.clone(),
        );
        move || {
            let mut c = canvas.borrow_mut();
            c.clear();
            // What a saver reads (the clock's format, say) must not start it again.
            untrack(|| saver.borrow().draw(&mut c));
            batch(|| {
                show(&c, &shapes, &labels, &empty);
                opacity.set_if_changed(c.opacity);
            });
        }
    };
    draw();
    steps(step, move |last| {
        saver.borrow_mut().step(step);
        if last.is_some() {
            draw();
        }
    });
    base.bg(backdrop).child(
        svg()
            .w(width)
            .h(height)
            .dyn_style(move |s| s.opacity(opacity.get()))
            .children(shapes.into_iter().map(ShapeSlot::view))
            .children(labels.into_iter().map(LabelSlot::view)),
    )
}

/// Calls `advance` once for each step of `step` seconds gone by, with the number of the step
/// when it is the last one due: what draws goes after that one only. Runs while the calling view
/// lives.
fn steps(step: f32, advance: impl FnMut(Option<u64>) + 'static) {
    pace(Rc::new(Pacer {
        step,
        start: Instant::now(),
        done: Cell::new(0),
        advance: RefCell::new(Box::new(advance)),
        // Goes with the view's owner: the chain of timers and frames below ends with it.
        alive: signal(()),
    }));
}

struct Pacer {
    step: f32,
    start: Instant,
    done: Cell<u64>,
    advance: RefCell<Box<dyn FnMut(Option<u64>)>>,
    alive: Signal<()>,
}

/// Sleeps until the next step is due, then takes it in the next frame. A frame on every refresh
/// of the display (`clock()`) costs about as much as a frame that draws, so a saver of 30 steps
/// wakes the UI 30 times a second, not 60 or 144. Taking the step in a frame keeps it in time
/// with the display. While the screens are off, no frame comes and nothing runs.
fn pace(p: Rc<Pacer>) {
    let next = p.start + Duration::from_secs_f32(p.step * (p.done.get() + 1) as f32);
    set_timeout(next.saturating_duration_since(Instant::now()), move || {
        if !p.alive.is_alive() {
            return;
        }
        request_frame(move |now| {
            if !p.alive.is_alive() {
                return;
            }
            let due = (now.saturating_duration_since(p.start).as_secs_f32() / p.step) as u64;
            let mut done = p.done.get();
            if due > done + CATCH_UP {
                done = due - CATCH_UP;
            }
            untrack(|| {
                let mut advance = p.advance.borrow_mut();
                while done < due {
                    done += 1;
                    advance((done == due).then_some(done));
                }
            });
            p.done.set(done);
            pace(p);
        });
    });
}

/// A small random number source (xorshift), seeded from the clock.
pub struct Random(u64);

impl Random {
    pub fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        Self(nanos | 1)
    }

    /// From 0 to 1.
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }

    /// From `low` to `high`.
    pub fn range(&mut self, low: f32, high: f32) -> f32 {
        low + self.next() * (high - low)
    }

    /// 1 or -1.
    pub fn sign(&mut self) -> f32 {
        if self.next() < 0.5 { -1.0 } else { 1.0 }
    }

    /// From 0 to `n - 1`.
    pub fn index(&mut self, n: usize) -> usize {
        ((self.next() * n as f32) as usize).min(n.saturating_sub(1))
    }
}

/// A colour from hue, saturation and lightness, each from 0 to 1. The hue wraps.
pub fn hsla(hue: f32, saturation: f32, lightness: f32, alpha: f32) -> Color {
    let hue = hue.rem_euclid(1.0);
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let h = hue * 6.0;
    let x = chroma * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (chroma, x, 0.0),
        1 => (x, chroma, 0.0),
        2 => (0.0, chroma, x),
        3 => (0.0, x, chroma),
        4 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let m = lightness - chroma / 2.0;
    Color::new(r + m, g + m, b + m, alpha.clamp(0.0, 1.0))
}

/// How many logical pixels make one "unit" of a saver: 1 on a screen 1000 pixels high, less in
/// the preview, so that it looks the same at any size.
pub fn unit(width: f32, height: f32) -> f32 {
    width.min(height).max(1.0) / 1000.0
}

/// A circle of radius 1 around the origin: the outline to move and scale for round shapes.
pub fn unit_circle() -> BezPath {
    use svg::kurbo::Shape as _;
    svg::kurbo::Circle::new((0.0, 0.0), 1.0).to_path(0.01)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each saver runs a minute of steps in a big and a small box without drawing more than it
    /// said, and draws something.
    #[test]
    fn every_saver_keeps_to_its_capacity() {
        let options = Options {
            bubbles: 36,
            star_speed: 4,
        };
        for kind in KINDS {
            let Some(Make::Flat(make)) = kind.make else {
                continue;
            };
            for (w, h) in [(1920.0, 1080.0), (200.0, 125.0)] {
                let mut saver = make(w, h, &options);
                let capacity = saver.capacity();
                let dt = saver.step_time();
                let mut canvas = Canvas::default();
                for step in 0..1800 {
                    saver.step(dt);
                    if step % 60 == 59 {
                        canvas.clear();
                        saver.draw(&mut canvas);
                        assert!(
                            canvas.shapes.len() <= capacity.shapes,
                            "{} draws {} shapes, more than {}",
                            kind.id,
                            canvas.shapes.len(),
                            capacity.shapes
                        );
                        assert!(canvas.labels.len() <= capacity.labels, "{}", kind.id);
                        assert!(
                            !canvas.shapes.is_empty() || !canvas.labels.is_empty(),
                            "{} draws nothing",
                            kind.id
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_ids_are_unique_and_none_comes_first() {
        assert_eq!(KINDS[0].id, "none");
        for (i, a) in KINDS.iter().enumerate() {
            assert!(KINDS[i + 1..].iter().all(|b| b.id != a.id), "{}", a.id);
        }
    }
}
