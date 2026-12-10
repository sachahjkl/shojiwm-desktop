//! Clock: the time, large, and the date under it, with a thin line that fills over each minute.
//! The whole drifts slowly and bounces off the edges, so that no pixel stays lit for hours, and
//! its colour turns slowly. Text is the toolkit's: a view of its own, not a sketch.

use super::{Random, STEP, hsla, steps, unit};
use crate::ui::font;
use anti_webui::prelude::*;
use anti_webui::shell::prelude::LocalTime;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::SystemTime;

/// The height of the time, as a part of the smaller side of the screen.
const SIZE: f32 = 0.17;
/// The drift, on a screen 1000 pixels high, in pixels a second; the slowest in the preview.
const SPEED: f32 = 24.0;
const SLOWEST: f32 = 5.0;
/// How fast the colour turns, in turns a second.
const HUE_SPEED: f32 = 0.008;

struct Clock {
    width: f32,
    height: f32,
    size: f32,
    x: f32,
    y: f32,
    dx: f32,
    dy: f32,
    hue: f32,
    /// The second shown, and its time and date.
    second: i64,
    time: String,
    date: String,
    /// How far into the minute, from 0 to 1.
    minute: f32,
}

impl Clock {
    fn new(width: f32, height: f32) -> Self {
        let mut random = Random::new();
        let size = width.min(height) * SIZE;
        let speed = (SPEED * unit(width, height)).max(SLOWEST);
        let angle = random.range(0.2, 1.2) + random.index(4) as f32 * std::f32::consts::FRAC_PI_2;
        let mut clock = Self {
            width,
            height,
            size,
            x: width / 2.0,
            y: height / 2.0,
            dx: angle.cos() * speed,
            dy: angle.sin() * speed,
            hue: random.next(),
            second: -1,
            time: String::new(),
            date: String::new(),
            minute: 0.0,
        };
        clock.tick();
        clock
    }

    /// Reads the clock; the strings are made again only when the second turns.
    fn tick(&mut self) {
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default();
        let second = now.as_secs() as i64;
        let local = LocalTime::at(second);
        self.minute = (local.second as f32 + now.subsec_millis() as f32 / 1000.0) / 60.0;
        if second != self.second {
            self.second = second;
            self.time = crate::status::short_time(&local);
            self.date = crate::status::long_date(&local);
        }
    }

    /// How far the drawing reaches from its centre: left and right, up, and down.
    fn reach(&self) -> (f32, f32, f32) {
        let s = self.size;
        (s * 1.55, s * 0.6, s * 1.3)
    }
}

impl Clock {
    fn step(&mut self, dt: f32) {
        self.tick();
        let (side, up, down) = self.reach();
        self.x += self.dx * dt;
        self.y += self.dy * dt;
        let (low_x, high_x) = (side, (self.width - side).max(side));
        let (low_y, high_y) = (up, (self.height - down).max(up));
        if self.x < low_x || self.x > high_x {
            self.dx = if self.x < low_x {
                self.dx.abs()
            } else {
                -self.dx.abs()
            };
            self.x = self.x.clamp(low_x, high_x);
        }
        if self.y < low_y || self.y > high_y {
            self.dy = if self.y < low_y {
                self.dy.abs()
            } else {
                -self.dy.abs()
            };
            self.y = self.y.clamp(low_y, high_y);
        }
        self.hue = (self.hue + HUE_SPEED * dt) % 1.0;
    }

    fn shown(&self) -> Shown {
        Shown {
            x: self.x,
            y: self.y,
            hue: self.hue,
            minute: self.minute,
            time: self.time.clone(),
            date: self.date.clone(),
        }
    }
}

/// What the view shows of the clock after a step.
#[derive(Clone, PartialEq)]
struct Shown {
    x: f32,
    y: f32,
    hue: f32,
    minute: f32,
    time: String,
    date: String,
}

/// The clock running in a box `width` by `height`.
pub fn view(width: f32, height: f32) -> Div {
    let clock = Clock::new(width, height);
    let s = clock.size;
    let shown = signal(clock.shown());
    let clock = Rc::new(RefCell::new(clock));
    steps(STEP, move |last| {
        let mut c = clock.borrow_mut();
        c.step(STEP);
        if last.is_some() {
            shown.set_if_changed(c.shown());
        }
    });
    // A line of text centred on (x, y + below).
    let line = move |below: f32,
                     size: f32,
                     weight: FontWeight,
                     colour: fn(f32) -> Color,
                     words: fn(&Shown) -> String| {
        div()
            .absolute()
            .w(width)
            .h(size * 1.6)
            .flex()
            .items_center()
            .justify_center()
            .whitespace_nowrap()
            .text_size(size)
            .font_weight(weight)
            .dyn_style(move |st| {
                shown.with(|v| {
                    st.font_family(font())
                        .left(v.x - width / 2.0)
                        .top(v.y + below - size * 0.8)
                        .text_color(colour(v.hue))
                })
            })
            .child(text(move || shown.with(words)))
    };
    // The minute: a faint track and what has gone of it.
    let thick = (s * 0.025).max(1.0);
    let half = s * 1.2;
    let bar = move |colour: fn(f32) -> Color, gone: bool| {
        div()
            .absolute()
            .h(thick)
            .rounded(thick / 2.0)
            .dyn_style(move |st| {
                shown.with(|v| {
                    let w = if gone {
                        2.0 * half * v.minute
                    } else {
                        2.0 * half
                    };
                    st.left(v.x - half)
                        .top(v.y + s * 1.15 - thick / 2.0)
                        .w(w)
                        .bg(colour(v.hue))
                })
            })
    };
    div()
        .relative()
        .w(width)
        .h(height)
        .overflow_clip()
        .bg(Color::BLACK)
        .child(line(
            0.0,
            s,
            FontWeight::LIGHT,
            |h| hsla(h, 0.5, 0.78, 0.92),
            |v| v.time.clone(),
        ))
        .child(line(
            s * 0.78,
            s * 0.22,
            FontWeight::NORMAL,
            |h| hsla(h, 0.35, 0.75, 0.7),
            |v| v.date.clone(),
        ))
        .child(bar(|h| hsla(h, 0.4, 0.7, 0.18), false))
        .child(bar(|h| hsla(h, 0.5, 0.78, 0.92), true))
}
