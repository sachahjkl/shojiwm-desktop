//! Mystify: two four-sided shapes whose corners bounce off the edges, each leaving a trail of
//! fading copies in slowly changing colours.

use super::{BezPath, Canvas, Capacity, Paint, Random, Saver, hsla, unit};

/// How many copies a shape's trail keeps, itself included.
const TRAIL: usize = 7;
/// How many shapes.
const SHAPES: usize = 2;
/// The width of the lines, in logical pixels.
const LINE_WIDTH: f32 = 1.6;
/// How far the hue goes on in a second.
const HUE_SPEED: f32 = 0.06;
/// How far apart the two shapes' hues are.
const HUE_APART: f32 = 0.45;
const SATURATION: f32 = 0.9;
const LIGHTNESS: f32 = 0.6;
/// The speed of a corner on a screen 1000 pixels high, in pixels a second.
const SPEED: (f32, f32) = (45.0, 105.0);
/// The slowest a corner goes in the preview, in pixels a second: below that it looks stuck.
const SLOWEST: f32 = 12.0;

/// A corner of a shape and its speed, in logical pixels a second.
#[derive(Clone, Copy)]
struct Corner {
    x: f32,
    y: f32,
    dx: f32,
    dy: f32,
}

pub struct Mystify {
    width: f32,
    height: f32,
    shapes: [[Corner; 4]; SHAPES],
    /// Each shape's last places, the newest first.
    trails: [Vec<[(f32, f32); 4]>; SHAPES],
    hue: f32,
}

impl Mystify {
    pub fn new(width: f32, height: f32) -> Self {
        let mut random = Random::new();
        let scale = unit(width, height);
        let speed = |random: &mut Random| {
            (random.range(SPEED.0, SPEED.1) * scale).max(SLOWEST) * random.sign()
        };
        let mut corner = || Corner {
            x: random.next() * width,
            y: random.next() * height,
            dx: speed(&mut random),
            dy: speed(&mut random),
        };
        let shapes = [
            [corner(), corner(), corner(), corner()],
            [corner(), corner(), corner(), corner()],
        ];
        Self {
            width,
            height,
            shapes,
            trails: [Vec::new(), Vec::new()],
            hue: 0.0,
        }
    }
}

impl Saver for Mystify {
    fn capacity(&self) -> Capacity {
        Capacity {
            shapes: SHAPES * TRAIL,
            labels: 0,
        }
    }

    fn step(&mut self, dt: f32) {
        for (shape, trail) in self.shapes.iter_mut().zip(self.trails.iter_mut()) {
            for p in shape.iter_mut() {
                p.x += p.dx * dt;
                p.y += p.dy * dt;
                if p.x < 0.0 || p.x > self.width {
                    p.dx = -p.dx;
                    p.x = p.x.clamp(0.0, self.width);
                }
                if p.y < 0.0 || p.y > self.height {
                    p.dy = -p.dy;
                    p.y = p.y.clamp(0.0, self.height);
                }
            }
            trail.insert(0, (*shape).map(|p| (p.x, p.y)));
            trail.truncate(TRAIL);
        }
        self.hue = (self.hue + HUE_SPEED * dt) % 1.0;
    }

    fn draw(&self, canvas: &mut Canvas) {
        for (index, trail) in self.trails.iter().enumerate() {
            let hue = self.hue + index as f32 * HUE_APART;
            let length = trail.len().max(1) as f32;
            // The oldest first, so that the newest is on top.
            for (copy, corners) in trail.iter().enumerate().rev() {
                let mut path = BezPath::new();
                path.move_to((corners[0].0 as f64, corners[0].1 as f64));
                for &(x, y) in &corners[1..] {
                    path.line_to((x as f64, y as f64));
                }
                path.close_path();
                let alpha = 1.0 - copy as f32 / length;
                canvas.path(
                    path,
                    Paint::stroke(hsla(hue, SATURATION, LIGHTNESS, alpha), LINE_WIDTH),
                );
            }
        }
    }
}
