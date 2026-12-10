//! Aurora: curtains of light over a starry night and dark hills. Each curtain has a bright lower
//! edge that waves slowly and a glow that fades upwards; its height breathes along its length.

use super::{Ends, Random, Saver, Sketch, hsla};
use anti_webui::prelude::*;
use std::f32::consts::TAU;

/// The night, from the top of the sky to the horizon.
const SKY: [Color; 3] = [rgb(0x02040b), rgb(0x071328), rgb(0x10263a)];
const HILLS: Color = rgb(0x01030a);
const STAR: Color = Color::new(0.9, 0.95, 1.0, 0.7);
/// One star for this many square pixels of sky, within these bounds.
const AREA_PER_STAR: f32 = 9000.0;
const STARS: (usize, usize) = (25, 220);
/// The hue, the strength and the height (as a part of the screen's) of each curtain.
const CURTAINS: [(f32, f32, f32); 4] = [
    (0.36, 0.75, 0.42),
    (0.45, 0.55, 0.34),
    (0.80, 0.30, 0.48),
    (0.33, 0.6, 0.28),
];
/// The time of a step: the curtains move slowly, and 20 steps a second cost two thirds of 30.
const STEP: f32 = 1.0 / 20.0;
/// How many points along a curtain's edge.
const POINTS: usize = 64;
/// How wide a ray is, as a part of the space between two points of the edge.
const RAY_WIDTH: f32 = 0.3;
/// How many rays between two points of the edge.
const RAYS_PER_POINT: usize = 3;

struct Curtain {
    hue: f32,
    strength: f32,
    height: f32,
    /// Where its lower edge is, as a part of the screen's height.
    base: f32,
    /// The waves of the edge: per wave its size (in parts of the height), its length across
    /// the screen (in turns per width) and its speed (in turns a second).
    waves: [(f32, f32, f32, f32); 3],
    /// Its height's breathing: its length across the screen, its speed and its phase.
    breath: (f32, f32, f32),
    /// The part of the width it spans: its middle, which drifts, and its half width.
    middle: f32,
    drift: f32,
    half: f32,
}

pub struct Aurora {
    width: f32,
    height: f32,
    time: f32,
    curtains: Vec<Curtain>,
    /// Where each star is, and its radius.
    stars: Vec<(f32, f32, f32)>,
    /// The top edge of the hills.
    hills: Vec<(f32, f32)>,
}

impl Aurora {
    pub fn new(width: f32, height: f32) -> Self {
        let mut random = Random::new();
        let curtains = CURTAINS
            .iter()
            .map(|&(hue, strength, size)| Curtain {
                hue,
                strength,
                height: size,
                base: random.range(0.5, 0.66),
                waves: std::array::from_fn(|i| {
                    let i = i as f32;
                    (
                        random.range(0.02, 0.05) / (1.0 + i),
                        random.range(0.6, 1.4) * (1.0 + 1.7 * i),
                        random.range(0.015, 0.04) * random.sign() * (1.0 + i * 0.6),
                        random.next() * TAU,
                    )
                }),
                breath: (
                    random.range(1.5, 3.5),
                    random.range(0.02, 0.05) * random.sign(),
                    random.next() * TAU,
                ),
                middle: random.range(0.3, 0.7),
                drift: random.next() * TAU,
                half: random.range(0.4, 0.65),
            })
            .collect();
        let count = ((width * height * 0.7 / AREA_PER_STAR) as usize).clamp(STARS.0, STARS.1);
        let dot = (width.min(height) / 900.0).clamp(0.5, 1.4);
        let stars = (0..count)
            .map(|_| {
                let x = random.next() * width;
                // Fewer near the horizon, where the glow is.
                let y = random.next().powf(1.6) * height * 0.75;
                (x, y, dot * random.range(0.5, 1.0))
            })
            .collect();
        Self {
            width,
            height,
            time: 0.0,
            curtains,
            stars,
            hills: hills(width, height, &mut random),
        }
    }

    /// The lower edge of a curtain and its height at each point, left to right.
    fn edge(&self, c: &Curtain) -> Vec<(f32, f32, f32)> {
        let (w, h, t) = (self.width, self.height, self.time);
        let middle = c.middle + 0.12 * (t * 0.01 * TAU + c.drift).sin();
        (0..=POINTS)
            .map(|i| {
                let u = i as f32 / POINTS as f32;
                // Across its span, from -1 to 1.
                let across = (u * 1.3 - 0.15 - middle) / c.half;
                let x = (u * 1.3 - 0.15) * w;
                let wave: f32 = c
                    .waves
                    .iter()
                    .map(|&(size, length, speed, phase)| {
                        size * ((u * length + t * speed) * TAU + phase).sin()
                    })
                    .sum();
                let y = (c.base + wave) * h;
                // Tall in the middle of its span, nothing at its ends, breathing along it.
                let envelope = (1.0 - across * across).max(0.0).sqrt();
                let breath =
                    0.6 + 0.4 * ((u * c.breath.0 + t * c.breath.1) * TAU + c.breath.2).sin();
                let tall = c.height * h * envelope * breath;
                (x, y, tall)
            })
            .collect()
    }
}

/// Low dark hills along the bottom: a few slow waves, as the points of their top edge.
fn hills(width: f32, height: f32, random: &mut Random) -> Vec<(f32, f32)> {
    let waves: [(f32, f32, f32); 3] = std::array::from_fn(|i| {
        (
            random.range(0.015, 0.03) / (1.0 + i as f32),
            random.range(1.0, 2.0) * (1.0 + 2.0 * i as f32),
            random.next() * TAU,
        )
    });
    (0..=POINTS)
        .map(|i| {
            let u = i as f32 / POINTS as f32;
            let rise: f32 = waves
                .iter()
                .map(|&(size, length, phase)| size * (u * length * TAU + phase).sin())
                .sum();
            (u * width, (0.9 + rise) * height)
        })
        .collect()
}

/// A smooth line through the points: the quadratic curves from the middle of each pair to the
/// next, each at its middle and its end. What each point carries is moved along with it.
fn smooth(points: &[(f32, f32, f32)]) -> Vec<(f32, f32, f32)> {
    let mix = |a: (f32, f32, f32), b: (f32, f32, f32), t: f32| {
        (
            a.0 + (b.0 - a.0) * t,
            a.1 + (b.1 - a.1) * t,
            a.2 + (b.2 - a.2) * t,
        )
    };
    let n = points.len();
    if n < 3 {
        return points.to_vec();
    }
    let mut out = Vec::with_capacity(2 * n);
    out.push(points[0]);
    let mut from = points[0];
    for i in 1..n - 1 {
        let control = points[i];
        let to = mix(points[i], points[i + 1], 0.5);
        // A quadratic curve at its middle.
        let half = mix(mix(from, control, 0.5), mix(control, to, 0.5), 0.5);
        out.extend([half, to]);
        from = to;
    }
    out.push(points[n - 1]);
    out
}

/// The colour of a gradient of `stops` (place from 0 to 1, colour) at `t`.
fn gradient(stops: &[(f32, Color)], t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let after = stops
        .iter()
        .position(|s| s.0 >= t)
        .unwrap_or(stops.len() - 1);
    if after == 0 {
        return stops[0].1;
    }
    let ((t0, a), (t1, b)) = (stops[after - 1], stops[after]);
    let f = if t1 > t0 { (t - t0) / (t1 - t0) } else { 1.0 };
    Color::new(
        a.r + (b.r - a.r) * f,
        a.g + (b.g - a.g) * f,
        a.b + (b.b - a.b) * f,
        a.a + (b.a - a.a) * f,
    )
}

/// The rows of a curtain, from its foot (0) to its top (1): close together near the foot, where
/// its gradient changes fast.
const ROWS: [f32; 7] = [0.0, 0.06, 0.15, 0.3, 0.5, 0.75, 1.0];

impl Saver for Aurora {
    fn step_time(&self) -> f32 {
        STEP
    }

    fn step(&mut self, dt: f32) {
        self.time += dt;
    }

    fn draw(&self, sketch: &mut Sketch) {
        let (w, h) = (self.width, self.height);
        // The sky: a row at each stop of its gradient.
        let sky = [(0.0, SKY[0]), (0.6, SKY[1]), (1.0, SKY[2])];
        sketch.grid(
            sky.len(),
            [0.0, w]
                .into_iter()
                .flat_map(|x| sky.map(|(t, c)| (x, t * h, c))),
        );
        for &(x, y, r) in &self.stars {
            sketch.dot((x, y), r, STAR);
        }
        for c in &self.curtains {
            let edge = smooth(&self.edge(c));
            // The glow, faint and tall, and the curtain's bright foot, a third as tall.
            for (share, strength) in [(1.0, 0.55), (0.32, 1.0)] {
                let alpha = c.strength * strength;
                let stops = [
                    (0.0, hsla(c.hue, 0.9, 0.62, alpha * 0.8)),
                    (0.12, hsla(c.hue, 0.85, 0.55, alpha * 0.55)),
                    (0.6, hsla(c.hue + 0.04, 0.8, 0.5, alpha * 0.15)),
                    (1.0, hsla(c.hue + 0.08, 0.8, 0.5, 0.0)),
                ];
                // The gradient runs up the curtain's bounding box, from its lowest point to its
                // highest, as one gradient over the whole shape.
                let low = edge.iter().map(|p| p.1).fold(f32::MIN, f32::max);
                let high = edge
                    .iter()
                    .map(|p| p.1 - p.2 * share)
                    .fold(f32::MAX, f32::min);
                let span = (low - high).max(1e-3);
                sketch.grid(
                    ROWS.len(),
                    edge.iter().flat_map(|&(x, y, tall)| {
                        ROWS.map(|f| {
                            let at = y - tall * share * f;
                            (x, at, gradient(&stops, (low - at) / span))
                        })
                    }),
                );
            }
            self.rays(sketch, c);
        }
        sketch.grid(
            2,
            self.hills
                .iter()
                .flat_map(|&(x, y)| [(x, y, HILLS), (x, h, HILLS)]),
        );
    }
}

impl Aurora {
    /// The rays: thin streaks up from the edge, each its own slowly changing height, which give
    /// the curtain its folds. Their gradient runs up the bounding box of all of them.
    fn rays(&self, sketch: &mut Sketch, c: &Curtain) {
        let edge = self.edge(c);
        let t = self.time;
        let mut rays = Vec::with_capacity(edge.len() * RAYS_PER_POINT);
        for pair in edge.windows(2) {
            let ((x0, y0, t0), (x1, y1, t1)) = (pair[0], pair[1]);
            for k in 0..RAYS_PER_POINT {
                let f = k as f32 / RAYS_PER_POINT as f32;
                let (x, y, tall) = (x0 + (x1 - x0) * f, y0 + (y1 - y0) * f, t0 + (t1 - t0) * f);
                // Heights that change smoothly along the curtain, as its folds do.
                let u = x / self.width;
                let reach =
                    0.5 + 0.3 * (u * 23.0 + t * 0.21).sin() + 0.2 * (u * 61.0 - t * 0.13).sin();
                rays.push((x, y, y - tall * reach));
            }
        }
        let low = rays.iter().map(|r| r.1).fold(f32::MIN, f32::max);
        let high = rays.iter().map(|r| r.2).fold(f32::MAX, f32::min);
        let span = (low - high).max(1e-3);
        let stops = [
            (0.0, hsla(c.hue, 0.9, 0.72, c.strength * 0.22)),
            (0.5, hsla(c.hue + 0.04, 0.85, 0.6, c.strength * 0.07)),
            (1.0, hsla(c.hue + 0.08, 0.8, 0.5, 0.0)),
        ];
        let width = self.width * 1.3 / (POINTS * RAYS_PER_POINT) as f32 * RAY_WIDTH;
        let at = |y: f32| gradient(&stops, (low - y) / span);
        for (x, foot, top) in rays {
            if foot - top < 0.5 {
                continue;
            }
            // A point where the gradient bends, if the ray passes it.
            let bend = low - span * 0.5;
            let mut points = vec![(x, foot, at(foot))];
            if bend < foot && bend > top {
                points.push((x, bend, at(bend)));
            }
            points.push((x, top, at(top)));
            sketch.stroke_shaded(&points, width, Ends::Butt, false);
        }
    }
}
