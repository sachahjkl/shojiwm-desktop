//! Bubbles: soap bubbles that drift over the dimmed screen, wobble, and bounce off the edges and
//! off each other. Each is a clear disc with a thin rim of shifting colour and two glints.

use super::{Affine, BezPath, Canvas, Capacity, Paint, Random, Saver, hsla, unit, unit_circle};
use anti_webui::prelude::*;
use std::rc::Rc;

/// What shows of the screen under the bubbles: a dimmed screen.
const BACKDROP: Color = Color::new(0.0, 0.0, 0.0, 0.45);
/// The radius of a bubble on a screen 1000 pixels high.
const RADIUS: (f32, f32) = (40.0, 110.0);
/// The speed of a bubble on a screen 1000 pixels high, in pixels a second.
const SPEED: (f32, f32) = (35.0, 95.0);
/// How much a bubble squashes as it wobbles, and how fast, in turns a second.
const WOBBLE: f32 = 0.035;
const WOBBLE_SPEED: (f32, f32) = (0.4, 0.9);
/// The shapes of one bubble: the disc and two glints.
const SHAPES_PER_BUBBLE: usize = 3;

struct Bubble {
    x: f32,
    y: f32,
    dx: f32,
    dy: f32,
    r: f32,
    /// In turns.
    phase: f32,
    wobble_speed: f32,
    body: Paint,
}

pub struct Bubbles {
    width: f32,
    height: f32,
    bubbles: Vec<Bubble>,
    circle: Rc<BezPath>,
    glint: Paint,
}

/// The film: almost clear in the middle, a thin rim whose colour turns along the edge.
fn film(hue: f32) -> Paint {
    Paint::fill(
        Gradient::radial(0.5, 0.5, 0.5)
            .stop(0.0, hsla(hue, 0.6, 0.7, 0.03))
            .stop(0.7, hsla(hue + 0.08, 0.7, 0.65, 0.07))
            .stop(0.88, hsla(hue + 0.2, 0.85, 0.65, 0.22))
            .stop(0.96, hsla(hue + 0.35, 0.95, 0.75, 0.55))
            .stop(1.0, hsla(hue + 0.5, 1.0, 0.85, 0.75)),
    )
}

impl Bubbles {
    pub fn new(width: f32, height: f32, count: usize) -> Self {
        let mut random = Random::new();
        let scale = unit(width, height);
        let mut bubbles: Vec<Bubble> = Vec::with_capacity(count);
        for _ in 0..count {
            let r = random.range(RADIUS.0, RADIUS.1) * scale;
            let speed = random.range(SPEED.0, SPEED.1) * scale.max(0.25);
            let angle = random.next() * std::f32::consts::TAU;
            // A free place if one comes in a few tries; else anywhere, and they push apart.
            let mut place = (0.0, 0.0);
            for _ in 0..20 {
                place = (
                    random.range(r, (width - r).max(r)),
                    random.range(r, (height - r).max(r)),
                );
                let free = bubbles
                    .iter()
                    .all(|b| (b.x - place.0).hypot(b.y - place.1) > b.r + r);
                if free {
                    break;
                }
            }
            bubbles.push(Bubble {
                x: place.0,
                y: place.1,
                dx: angle.cos() * speed,
                dy: angle.sin() * speed,
                r,
                phase: random.next(),
                wobble_speed: random.range(WOBBLE_SPEED.0, WOBBLE_SPEED.1),
                body: film(random.next()),
            });
        }
        Self {
            width,
            height,
            bubbles,
            circle: Rc::new(unit_circle()),
            glint: Paint::fill(
                Gradient::radial(0.5, 0.5, 0.5)
                    .stop(0.0, Color::new(1.0, 1.0, 1.0, 0.85))
                    .stop(1.0, Color::new(1.0, 1.0, 1.0, 0.0)),
            ),
        }
    }

    /// Two bubbles that touch push apart and trade speed along the line between them, the
    /// larger one moving less.
    fn collide(&mut self) {
        let n = self.bubbles.len();
        for i in 0..n {
            for j in i + 1..n {
                let (left, right) = self.bubbles.split_at_mut(j);
                let (a, b) = (&mut left[i], &mut right[0]);
                let (nx, ny) = (b.x - a.x, b.y - a.y);
                let distance = nx.hypot(ny);
                let reach = a.r + b.r;
                if distance >= reach || distance < 0.001 {
                    continue;
                }
                let (nx, ny) = (nx / distance, ny / distance);
                let (ma, mb) = (a.r * a.r, b.r * b.r);
                let overlap = reach - distance;
                a.x -= nx * overlap * mb / (ma + mb);
                a.y -= ny * overlap * mb / (ma + mb);
                b.x += nx * overlap * ma / (ma + mb);
                b.y += ny * overlap * ma / (ma + mb);
                let closing = (a.dx - b.dx) * nx + (a.dy - b.dy) * ny;
                if closing <= 0.0 {
                    continue;
                }
                let push = 2.0 * closing / (ma + mb);
                a.dx -= push * mb * nx;
                a.dy -= push * mb * ny;
                b.dx += push * ma * nx;
                b.dy += push * ma * ny;
            }
        }
    }
}

impl Saver for Bubbles {
    fn capacity(&self) -> Capacity {
        Capacity {
            shapes: self.bubbles.len() * SHAPES_PER_BUBBLE,
            labels: 0,
        }
    }

    fn backdrop(&self) -> Color {
        BACKDROP
    }

    fn step(&mut self, dt: f32) {
        let (width, height) = (self.width, self.height);
        for b in &mut self.bubbles {
            b.x += b.dx * dt;
            b.y += b.dy * dt;
            b.phase = (b.phase + b.wobble_speed * dt) % 1.0;
            if b.x < b.r || b.x > width - b.r {
                b.dx = if b.x < b.r { b.dx.abs() } else { -b.dx.abs() };
                b.x = b.x.clamp(b.r, (width - b.r).max(b.r));
            }
            if b.y < b.r || b.y > height - b.r {
                b.dy = if b.y < b.r { b.dy.abs() } else { -b.dy.abs() };
                b.y = b.y.clamp(b.r, (height - b.r).max(b.r));
            }
        }
        self.collide();
    }

    fn draw(&self, canvas: &mut Canvas) {
        for b in &self.bubbles {
            let squash = WOBBLE * (b.phase * std::f32::consts::TAU).sin();
            let (rx, ry) = ((b.r * (1.0 + squash)) as f64, (b.r * (1.0 - squash)) as f64);
            let (x, y) = (b.x as f64, b.y as f64);
            canvas.shape(
                &self.circle,
                Affine::translation(x, y).then_apply(&Affine::scaling(rx, ry)),
                b.body.clone(),
            );
            // The window's reflection, up and to the left, tilted along the curve.
            let glint = Affine::translation(x - rx * 0.42, y - ry * 0.45)
                .then_apply(&Affine::rotation(-40.0))
                .then_apply(&Affine::scaling(rx * 0.3, ry * 0.16));
            canvas.shape(&self.circle, glint, self.glint.clone());
            let small = Affine::translation(x + rx * 0.5, y + ry * 0.55)
                .then_apply(&Affine::rotation(-40.0))
                .then_apply(&Affine::scaling(rx * 0.12, ry * 0.07));
            canvas.shape(&self.circle, small, self.glint.clone());
        }
    }
}
