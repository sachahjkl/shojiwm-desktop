//! Aurora: curtains of light over a starry night and dark hills. Each curtain has a bright lower
//! edge that waves slowly and a glow that fades upwards; its height breathes along its length.

use super::{Affine, BezPath, Canvas, Capacity, Paint, Random, Saver, hsla};
use anti_webui::prelude::*;
use std::f32::consts::TAU;
use std::rc::Rc;

/// The night, from the top of the sky to the horizon.
const SKY: [Color; 3] = [rgb(0x02040b), rgb(0x071328), rgb(0x10263a)];
const HILLS: Color = rgb(0x01030a);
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
/// The shapes of one curtain: its glow, its bright lower part and its rays.
const SHAPES_PER_CURTAIN: usize = 3;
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
    sky: Rc<BezPath>,
    sky_paint: Paint,
    stars: Rc<BezPath>,
    hills: Rc<BezPath>,
}

impl Aurora {
    pub fn new(width: f32, height: f32) -> Self {
        use svg::kurbo::Shape as _;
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
        let sky =
            Rc::new(svg::kurbo::Rect::new(0.0, 0.0, width as f64, height as f64).to_path(0.1));
        let sky_paint = Paint::fill(
            Gradient::linear(0.0, 0.0, 0.0, 1.0)
                .stop(0.0, SKY[0])
                .stop(0.6, SKY[1])
                .stop(1.0, SKY[2]),
        );
        let count = ((width * height * 0.7 / AREA_PER_STAR) as usize).clamp(STARS.0, STARS.1);
        let mut stars = BezPath::new();
        let dot = (width.min(height) / 900.0).clamp(0.5, 1.4) as f64;
        for _ in 0..count {
            let x = random.next() * width;
            // Fewer near the horizon, where the glow is.
            let y = random.next().powf(1.6) * height * 0.75;
            let r = dot * random.range(0.5, 1.0) as f64;
            stars.extend(svg::kurbo::Circle::new((x as f64, y as f64), r).path_elements(0.1));
        }
        Self {
            width,
            height,
            time: 0.0,
            curtains,
            sky,
            sky_paint,
            stars: Rc::new(stars),
            hills: Rc::new(hills(width, height, &mut random)),
        }
    }

    /// The lower edge of a curtain and its height at each point, left to right.
    fn edge(&self, c: &Curtain) -> Vec<(f64, f64, f64)> {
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
                (x as f64, y as f64, tall as f64)
            })
            .collect()
    }
}

/// Low dark hills along the bottom: a few slow waves.
fn hills(width: f32, height: f32, random: &mut Random) -> BezPath {
    let waves: [(f32, f32, f32); 3] = std::array::from_fn(|i| {
        (
            random.range(0.015, 0.03) / (1.0 + i as f32),
            random.range(1.0, 2.0) * (1.0 + 2.0 * i as f32),
            random.next() * TAU,
        )
    });
    let mut path = BezPath::new();
    path.move_to((0.0, height as f64));
    for i in 0..=POINTS {
        let u = i as f32 / POINTS as f32;
        let rise: f32 = waves
            .iter()
            .map(|&(size, length, phase)| size * (u * length * TAU + phase).sin())
            .sum();
        path.line_to(((u * width) as f64, ((0.9 + rise) * height) as f64));
    }
    path.line_to((width as f64, height as f64));
    path.close_path();
    path
}

/// A smooth shape through the points: lines from the middle of each pair, curving at each point.
fn smooth(path: &mut BezPath, points: &[(f64, f64)], start: bool) {
    let mid = |a: (f64, f64), b: (f64, f64)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    if start {
        path.move_to(points[0]);
    } else {
        path.line_to(points[0]);
    }
    for pair in points.windows(2).skip(1) {
        path.quad_to(pair[0], mid(pair[0], pair[1]));
    }
    path.line_to(points[points.len() - 1]);
}

impl Saver for Aurora {
    fn capacity(&self) -> Capacity {
        Capacity {
            shapes: 3 + CURTAINS.len() * SHAPES_PER_CURTAIN,
            labels: 0,
        }
    }

    fn step_time(&self) -> f32 {
        STEP
    }

    fn step(&mut self, dt: f32) {
        self.time += dt;
    }

    fn draw(&self, canvas: &mut Canvas) {
        canvas.shape(&self.sky, Affine::IDENTITY, self.sky_paint.clone());
        canvas.shape(
            &self.stars,
            Affine::IDENTITY,
            Paint::fill(Color::new(0.9, 0.95, 1.0, 0.7)),
        );
        for c in &self.curtains {
            let edge = self.edge(c);
            let bottom: Vec<(f64, f64)> = edge.iter().map(|&(x, y, _)| (x, y)).collect();
            // The glow, faint and tall, and the curtain's bright foot, a third as tall.
            for (share, strength) in [(1.0, 0.55), (0.32, 1.0)] {
                let top: Vec<(f64, f64)> = edge
                    .iter()
                    .rev()
                    .map(|&(x, y, tall)| (x, y - tall * share))
                    .collect();
                let mut path = BezPath::new();
                smooth(&mut path, &bottom, true);
                smooth(&mut path, &top, false);
                path.close_path();
                let alpha = c.strength * strength;
                canvas.path(
                    path,
                    Paint::fill(
                        Gradient::linear(0.0, 1.0, 0.0, 0.0)
                            .stop(0.0, hsla(c.hue, 0.9, 0.62, alpha * 0.8))
                            .stop(0.12, hsla(c.hue, 0.85, 0.55, alpha * 0.55))
                            .stop(0.6, hsla(c.hue + 0.04, 0.8, 0.5, alpha * 0.15))
                            .stop(1.0, hsla(c.hue + 0.08, 0.8, 0.5, 0.0)),
                    ),
                );
            }
            // The rays: thin streaks up from the edge, each its own slowly changing height,
            // which give the curtain its folds.
            let mut rays = BezPath::new();
            for pair in edge.windows(2) {
                let ((x0, y0, t0), (x1, y1, t1)) = (pair[0], pair[1]);
                for k in 0..RAYS_PER_POINT {
                    let f = k as f64 / RAYS_PER_POINT as f64;
                    let (x, y, tall) = (x0 + (x1 - x0) * f, y0 + (y1 - y0) * f, t0 + (t1 - t0) * f);
                    // Heights that change smoothly along the curtain, as its folds do.
                    let u = (x / self.width as f64) as f32;
                    let t = self.time;
                    let reach =
                        0.5 + 0.3 * (u * 23.0 + t * 0.21).sin() + 0.2 * (u * 61.0 - t * 0.13).sin();
                    rays.move_to((x, y));
                    rays.line_to((x, y - tall * reach as f64));
                }
            }
            let spacing = self.width * 1.3 / (POINTS * RAYS_PER_POINT) as f32;
            canvas.path(
                rays,
                Paint {
                    cap: LineCap::Butt,
                    ..Paint::stroke(
                        Gradient::linear(0.0, 1.0, 0.0, 0.0)
                            .stop(0.0, hsla(c.hue, 0.9, 0.72, c.strength * 0.22))
                            .stop(0.5, hsla(c.hue + 0.04, 0.85, 0.6, c.strength * 0.07))
                            .stop(1.0, hsla(c.hue + 0.08, 0.8, 0.5, 0.0)),
                        spacing * RAY_WIDTH,
                    )
                },
            );
        }
        canvas.shape(&self.hills, Affine::IDENTITY, Paint::fill(HILLS));
    }
}
