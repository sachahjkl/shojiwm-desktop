//! Starfield: flying through stars. Each star comes from far away towards the viewer, brighter
//! and wider as it nears, as a short streak along its way that grows with the speed. The stars of
//! one brightness are one path, so the whole sky is eight shapes.

use super::{BezPath, Canvas, Capacity, Paint, Random, Saver, unit};
use anti_webui::prelude::*;

/// How many groups of brightness.
const GROUPS: usize = 8;
/// One star for this many square pixels, within these bounds.
const AREA_PER_STAR: f32 = 4500.0;
const STARS: (usize, usize) = (60, 480);
/// How near a star comes before it starts again far away (1 is the farthest).
const NEAREST: f32 = 0.03;
/// How fast the stars come, in depth a second, at the speeds 1 to 4.
const SPEEDS: [f32; 4] = [0.08, 0.18, 0.36, 0.75];
/// How long the streak of a star is, in seconds of its way.
const STREAK: f32 = 0.07;
/// The width of the nearest stars, on a screen 1000 pixels high.
const WIDEST: f32 = 4.0;
/// The faintest star shows this much.
const FAINTEST: f32 = 0.18;
/// A faint blue in the white.
const STAR: (f32, f32, f32) = (0.86, 0.92, 1.0);

#[derive(Clone, Copy)]
struct Star {
    /// Across the view, from -1 to 1 (x up to the width's share).
    x: f32,
    y: f32,
    /// From `NEAREST` to 1.
    z: f32,
}

pub struct Starfield {
    width: f32,
    height: f32,
    stars: Vec<Star>,
    speed: f32,
    random: Random,
    /// The width of the lines of each group.
    widths: [f32; GROUPS],
}

impl Starfield {
    pub fn new(width: f32, height: f32, speed: u8) -> Self {
        let mut random = Random::new();
        let count = ((width * height / AREA_PER_STAR) as usize).clamp(STARS.0, STARS.1);
        let aspect = width / height.max(1.0);
        let stars = (0..count)
            .map(|_| Star {
                x: random.range(-aspect, aspect),
                y: random.range(-1.0, 1.0),
                z: random.range(NEAREST, 1.0),
            })
            .collect();
        let widest = (WIDEST * unit(width, height)).max(1.0);
        let widths = std::array::from_fn(|g| {
            let near = (g + 1) as f32 / GROUPS as f32;
            (widest * near * near).max(0.6)
        });
        Self {
            width,
            height,
            stars,
            speed: SPEEDS[(speed.clamp(1, 4) - 1) as usize],
            random,
            widths,
        }
    }

    /// Where a point at depth `z` shows, in logical pixels.
    fn project(&self, x: f32, y: f32, z: f32) -> (f32, f32) {
        let half = self.height / 2.0;
        (self.width / 2.0 + x / z * half, half + y / z * half)
    }
}

impl Saver for Starfield {
    fn capacity(&self) -> Capacity {
        Capacity {
            shapes: GROUPS,
            labels: 0,
        }
    }

    fn step(&mut self, dt: f32) {
        let aspect = self.width / self.height.max(1.0);
        for i in 0..self.stars.len() {
            let mut s = self.stars[i];
            s.z -= self.speed * dt;
            let (px, py) = self.project(s.x, s.y, s.z.max(NEAREST));
            let gone = px < 0.0 || px > self.width || py < 0.0 || py > self.height;
            if s.z <= NEAREST || gone {
                s = Star {
                    x: self.random.range(-aspect, aspect),
                    y: self.random.range(-1.0, 1.0),
                    z: 1.0,
                };
            }
            self.stars[i] = s;
        }
    }

    fn draw(&self, canvas: &mut Canvas) {
        let mut paths: [BezPath; GROUPS] = std::array::from_fn(|_| BezPath::new());
        for s in &self.stars {
            let near = 1.0 - s.z;
            let group = ((near * GROUPS as f32) as usize).min(GROUPS - 1);
            let head = self.project(s.x, s.y, s.z);
            let tail = self.project(s.x, s.y, (s.z + self.speed * STREAK).min(1.2));
            let path = &mut paths[group];
            path.move_to((tail.0 as f64, tail.1 as f64));
            // A star that barely moves is a dot: the round ends of a line a hair long.
            let (dx, dy) = (head.0 - tail.0, head.1 - tail.1);
            if dx.hypot(dy) < 0.1 {
                path.line_to((tail.0 as f64 + 0.1, tail.1 as f64));
            } else {
                path.line_to((head.0 as f64, head.1 as f64));
            }
        }
        for (group, path) in paths.into_iter().enumerate() {
            let near = (group + 1) as f32 / GROUPS as f32;
            let alpha = FAINTEST + (1.0 - FAINTEST) * near;
            canvas.path(
                path,
                Paint::stroke(
                    Color::new(STAR.0, STAR.1, STAR.2, alpha),
                    self.widths[group],
                ),
            );
        }
    }
}
