//! Clock: the time, large, and the date under it, with a thin line that fills over each minute.
//! The whole drifts slowly and bounces off the edges, so that no pixel stays lit for hours, and
//! its colour turns slowly.

use super::{BezPath, Canvas, Capacity, Label, Paint, Random, Saver, hsla, unit};
use anti_webui::prelude::*;
use anti_webui::shell::prelude::LocalTime;
use std::time::SystemTime;

/// The height of the time, as a part of the smaller side of the screen.
const SIZE: f32 = 0.17;
/// The drift, on a screen 1000 pixels high, in pixels a second; the slowest in the preview.
const SPEED: f32 = 24.0;
const SLOWEST: f32 = 5.0;
/// How fast the colour turns, in turns a second.
const HUE_SPEED: f32 = 0.008;

pub struct Clock {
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
    pub fn new(width: f32, height: f32) -> Self {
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

impl Saver for Clock {
    fn capacity(&self) -> Capacity {
        Capacity {
            shapes: 2,
            labels: 2,
        }
    }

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

    fn draw(&self, canvas: &mut Canvas) {
        let s = self.size;
        let colour = hsla(self.hue, 0.5, 0.78, 0.92);
        canvas.label(Label {
            text: self.time.clone(),
            x: self.x,
            y: self.y,
            size: s,
            weight: FontWeight::LIGHT,
            colour,
        });
        canvas.label(Label {
            text: self.date.clone(),
            x: self.x,
            y: self.y + s * 0.78,
            size: s * 0.22,
            weight: FontWeight::NORMAL,
            colour: hsla(self.hue, 0.35, 0.75, 0.7),
        });
        // The minute: a faint track and what has gone of it.
        let y = (self.y + s * 1.15) as f64;
        let half = (s * 1.2) as f64;
        let x = self.x as f64;
        let width = (s * 0.025).max(1.0);
        let mut track = BezPath::new();
        track.move_to((x - half, y));
        track.line_to((x + half, y));
        canvas.path(track, Paint::stroke(hsla(self.hue, 0.4, 0.7, 0.18), width));
        let mut gone = BezPath::new();
        gone.move_to((x - half, y));
        gone.line_to((x - half + 2.0 * half * self.minute as f64, y));
        canvas.path(gone, Paint::stroke(colour, width));
    }
}
