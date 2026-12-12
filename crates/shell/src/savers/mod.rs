//! The screen savers, one module each. A flat saver is a [`Saver`]: it moves on by fixed steps and
//! draws all of itself into a [`Sketch`]; a 3D saver is a [`solid::Scene`]. Both are drawn on the
//! GPU. [`view`] runs one in a box of any size, so the full-screen layer and the Control Panel's
//! preview run the same code. See `src/md/features/screen-savers.md`.

mod aquarium;
mod aurora;
mod bubbles;
mod clock;
mod crystals;
mod flat;
mod gpu;
mod mystify;
mod neon;
mod photos;
mod ribbons;
pub mod solid;
mod starfield;
mod tubes;
mod tunnel;

use crate::settings::{Settings, settings};
use anti_webui::prelude::*;
pub use flat::{Ends, Sketch};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};
pub use svg::Transform as Affine;
pub use svg::kurbo::BezPath;

/// The time of one step, in seconds, unless a saver says otherwise: 30 steps a second.
pub const STEP: f32 = 1.0 / 30.0;
/// After a long wait, as when the screens were off, at most this many steps run to catch up.
const CATCH_UP: u64 = 4;

/// A flat screen saver: what it shows moves on by steps and is drawn again after each.
pub trait Saver {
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
    fn draw(&self, sketch: &mut Sketch);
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
    /// Flat shapes for a box of a width and a height.
    Flat(flat::Make),
    /// A 3D scene.
    Solid(solid::Make),
    /// A view of its own, for a box of a width and a height.
    View(fn(f32, f32) -> Div),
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
        id: "aquarium",
        label: "Aquarium",
        make: Some(Make::Solid(|a, _| Box::new(aquarium::Aquarium::new(a)))),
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
        make: Some(Make::View(clock::view)),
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
        id: "photos",
        label: "Photos",
        make: Some(Make::View(photos::view)),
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

/// The saver `id` running in a box `width` by `height`, with the options of the settings now.
/// An id it does not know, "none" and "blank" show black.
pub fn view(id: &str, width: f32, height: f32) -> Div {
    let options = untrack(|| settings().with(Options::of));
    match KINDS.iter().find(|k| k.id == id).and_then(|k| k.make) {
        None => div().w(width).h(height).overflow_clip().bg(Color::BLACK),
        Some(Make::Flat(make)) => flat::view(make, width, height, &options),
        Some(Make::Solid(make)) => solid::view(make, width, height, &options),
        Some(Make::View(make)) => make(width, height),
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ids_are_unique_and_none_comes_first() {
        assert_eq!(KINDS[0].id, "none");
        for (i, a) in KINDS.iter().enumerate() {
            assert!(KINDS[i + 1..].iter().all(|b| b.id != a.id), "{}", a.id);
        }
    }
}
