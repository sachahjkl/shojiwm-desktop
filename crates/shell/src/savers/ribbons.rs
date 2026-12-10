//! Ribbons: wide bands of colour that curl across the screen. Each band follows its head, which
//! turns by a slowly changing amount; the band twists as it goes, so it narrows and shows its
//! other, darker side, and it fades towards its tail.

use super::{BezPath, Canvas, Capacity, Paint, Random, STEP, Saver, hsla, unit};
use anti_webui::prelude::*;
use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};

const RIBBONS: usize = 3;
/// How long a band is, in seconds of its head's path.
const LENGTH_SECONDS: f32 = 3.2;
/// How many places of the path make one filled piece: the band fades piece by piece.
const PIECE: usize = 12;
/// The width of a band and the speed of its head, on a screen 1000 pixels high.
const WIDTH: f32 = 70.0;
const SPEED: f32 = 230.0;
/// The slowest a head goes in the preview, in pixels a second.
const SLOWEST: f32 = 40.0;
/// How far from the edges a head starts to turn back, as a part of the smaller side.
const MARGIN: f32 = 0.2;
/// How hard a head turns back towards the middle, in radians a second.
const HOMING: f32 = 4.5;
/// The most the band shows, at its head.
const ALPHA: f32 = 0.9;

/// A place of the band's middle line.
#[derive(Clone, Copy)]
struct Place {
    x: f32,
    y: f32,
    /// The direction of travel, in radians.
    heading: f32,
    /// How far the band has twisted, in radians.
    twist: f32,
}

struct Ribbon {
    head: Place,
    /// The places of its path, the newest first.
    path: VecDeque<Place>,
    /// The turn is the sum of two slow waves: their speeds, phases and sizes.
    waves: [(f32, f32, f32); 2],
    twist_speed: f32,
    hue: f32,
}

pub struct Ribbons {
    width: f32,
    height: f32,
    band: f32,
    speed: f32,
    time: f32,
    ribbons: Vec<Ribbon>,
}

impl Ribbons {
    pub fn new(width: f32, height: f32) -> Self {
        let mut random = Random::new();
        let scale = unit(width, height);
        let ribbons = (0..RIBBONS)
            .map(|i| Ribbon {
                head: Place {
                    x: random.range(0.3, 0.7) * width,
                    y: random.range(0.3, 0.7) * height,
                    heading: random.next() * TAU,
                    twist: random.next() * TAU,
                },
                path: VecDeque::new(),
                waves: [
                    (
                        random.range(0.15, 0.35),
                        random.next() * TAU,
                        random.range(1.2, 2.0),
                    ),
                    (
                        random.range(0.5, 0.9),
                        random.next() * TAU,
                        random.range(0.4, 0.9),
                    ),
                ],
                twist_speed: random.range(0.6, 1.3) * random.sign(),
                hue: i as f32 / RIBBONS as f32 + random.range(0.0, 0.1),
            })
            .collect();
        Self {
            width,
            height,
            band: WIDTH * scale,
            speed: (SPEED * scale).max(SLOWEST),
            time: 0.0,
            ribbons,
        }
    }

    /// How many places a band keeps.
    fn length() -> usize {
        (LENGTH_SECONDS / STEP) as usize
    }
}

/// A place of a band as drawn: its middle, both its edges, and its colour there.
struct Edge {
    middle: (f32, f32),
    left: (f64, f64),
    right: (f64, f64),
    colour: Color,
}

/// The smallest turn from `from` to `to`, in radians, from -π to π.
fn turn_between(from: f32, to: f32) -> f32 {
    (to - from + PI).rem_euclid(TAU) - PI
}

impl Saver for Ribbons {
    fn capacity(&self) -> Capacity {
        Capacity {
            shapes: RIBBONS * Self::length().div_ceil(PIECE),
            labels: 0,
        }
    }

    fn step(&mut self, dt: f32) {
        self.time += dt;
        let (w, h, t) = (self.width, self.height, self.time);
        let margin = MARGIN * w.min(h);
        for r in &mut self.ribbons {
            let mut turn: f32 = r
                .waves
                .iter()
                .map(|&(speed, phase, size)| size * (t * speed * TAU + phase).sin())
                .sum();
            let head = &mut r.head;
            // Near an edge, it bends back towards the middle, the harder the closer.
            let out_x = (margin - head.x).max(head.x - (w - margin)).max(0.0);
            let out_y = (margin - head.y).max(head.y - (h - margin)).max(0.0);
            let out = (out_x.max(out_y) / margin).min(2.0);
            if out > 0.0 {
                let home = (h / 2.0 - head.y).atan2(w / 2.0 - head.x);
                turn += turn_between(head.heading, home).signum() * HOMING * out;
            }
            head.heading += turn * dt;
            head.x += head.heading.cos() * self.speed * dt;
            head.y += head.heading.sin() * self.speed * dt;
            head.twist += r.twist_speed * dt;
            r.path.push_front(*head);
            r.path.truncate(Self::length());
            r.hue = (r.hue + 0.015 * dt) % 1.0;
        }
    }

    fn draw(&self, canvas: &mut Canvas) {
        let length = Self::length() as f32;
        for r in &self.ribbons {
            // The edges of the band at each place: the width is what shows of it as it twists.
            let edges: Vec<Edge> = r
                .path
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let facing = p.twist.cos();
                    let half = self.band * 0.5 * (0.15 + 0.85 * facing.abs());
                    let (nx, ny) = (-p.heading.sin() * half, p.heading.cos() * half);
                    let age = i as f32 / length;
                    let fade = (1.0 - age).max(0.0).powf(1.3);
                    Edge {
                        middle: (p.x, p.y),
                        left: ((p.x + nx) as f64, (p.y + ny) as f64),
                        right: ((p.x - nx) as f64, (p.y - ny) as f64),
                        // The back of the band is darker.
                        colour: hsla(r.hue + age * 0.15, 0.85, 0.47 + 0.15 * facing, ALPHA * fade),
                    }
                })
                .collect();
            // The tail first, so that the head is on top where the band crosses itself.
            let pieces: Vec<usize> = (0..edges.len().saturating_sub(1)).step_by(PIECE).collect();
            for &start in pieces.iter().rev() {
                // One more place than the piece: the pieces meet without a gap.
                let end = (start + PIECE).min(edges.len() - 1);
                let mut path = BezPath::new();
                path.move_to(edges[start].left);
                for e in &edges[start + 1..=end] {
                    path.line_to(e.left);
                }
                for e in edges[start..=end].iter().rev() {
                    path.line_to(e.right);
                }
                path.close_path();
                // Along the piece, from the colour where it starts to the colour where it
                // ends: the band fades smoothly, with no step between pieces.
                let (a, b) = (&edges[start], &edges[end]);
                let gradient = Gradient::linear(a.middle.0, a.middle.1, b.middle.0, b.middle.1)
                    .units(GradientUnits::UserSpace)
                    .stop(0.0, a.colour)
                    .stop(1.0, b.colour);
                canvas.path(path, Paint::fill(gradient));
            }
        }
    }
}
