//! Neon lines: glowing tubes that grow on an unseen grid, mostly straight, turning now and then
//! with a rounded corner, never crossing. When the screen is full enough they fade out together
//! and start again.

use super::{BezPath, Ends, Random, Saver, Sketch, hsla};
use anti_webui::prelude::*;
use std::f32::consts::TAU;

/// The cells along the smaller side of the screen.
const CELLS: f32 = 18.0;
/// How many lines grow at once, and how many before the screen starts again.
const GROWING: usize = 3;
const MOST: usize = 40;
/// How fast a line grows, in cells a second.
const SPEED: f32 = 7.0;
/// How long a line grows at most, in cells.
const LONGEST: (f32, f32) = (14.0, 48.0);
/// The odds of going straight on, against turning one way or the other.
const STRAIGHT: f32 = 0.78;
/// The screen starts again once this part of the cells is taken.
const FULL: f32 = 0.5;
/// Seconds of the full screen still, then of fading out.
const HOLD: f32 = 2.0;
const FADE: f32 = 2.5;
/// The radius of a corner, in cells.
const CORNER: f64 = 0.45;
/// How far the flattened corners stray from their curves, in logical pixels.
const FLAT: f64 = 0.2;
/// The points of the ring where a line starts.
const RING_POINTS: usize = 24;
/// The colours of the tubes.
const HUES: [f32; 7] = [0.5, 0.83, 0.3, 0.12, 0.6, 0.95, 0.72];

type Cell = (i32, i32);

struct Line {
    /// The cells it went through; the last is where it is going.
    cells: Vec<Cell>,
    direction: Cell,
    /// How far it is from the cell before the last to the last, from 0 to 1.
    progress: f32,
    growing: bool,
    longest: usize,
    hue: f32,
    /// Its middle line, as straight pieces.
    shape: Vec<(f32, f32)>,
    /// The ring where it starts.
    ring: Vec<(f32, f32)>,
}

pub struct Neon {
    cell: f32,
    origin: (f32, f32),
    columns: i32,
    rows: i32,
    taken: Vec<bool>,
    lines: Vec<Line>,
    random: Random,
    /// The seconds since the screen was full; `None` while it fills.
    full_since: Option<f32>,
}

impl Neon {
    pub fn new(width: f32, height: f32) -> Self {
        let cell = (width.min(height) / CELLS).max(6.0);
        let columns = ((width / cell) as i32).max(2);
        let rows = ((height / cell) as i32).max(2);
        Self {
            cell,
            origin: (
                (width - columns as f32 * cell) / 2.0 + cell / 2.0,
                (height - rows as f32 * cell) / 2.0 + cell / 2.0,
            ),
            columns,
            rows,
            taken: vec![false; (columns * rows) as usize],
            lines: Vec::new(),
            random: Random::new(),
            full_since: None,
        }
    }

    fn index(&self, (x, y): Cell) -> Option<usize> {
        (x >= 0 && y >= 0 && x < self.columns && y < self.rows)
            .then_some((y * self.columns + x) as usize)
    }

    fn free(&self, cell: Cell) -> bool {
        self.index(cell).is_some_and(|i| !self.taken[i])
    }

    fn take(&mut self, cell: Cell) {
        if let Some(i) = self.index(cell) {
            self.taken[i] = true;
        }
    }

    /// Where a line at `from` goes next: on, left or right, to a free cell; `None` when
    /// boxed in.
    fn next_direction(&mut self, from: Cell, direction: Cell) -> Option<Cell> {
        let left = (direction.1, -direction.0);
        let right = (-direction.1, direction.0);
        let turn = if self.random.next() < 0.5 {
            [left, right]
        } else {
            [right, left]
        };
        let order = if self.random.next() < STRAIGHT {
            [direction, turn[0], turn[1]]
        } else {
            [turn[0], turn[1], direction]
        };
        order
            .into_iter()
            .find(|d| self.free((from.0 + d.0, from.1 + d.1)))
    }

    /// A new line from a free cell that has a free neighbour, if one is found in a few tries.
    fn start_line(&mut self) -> bool {
        const DIRECTIONS: [Cell; 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
        for _ in 0..40 {
            let start = (
                self.random.index(self.columns as usize) as i32,
                self.random.index(self.rows as usize) as i32,
            );
            if !self.free(start) {
                continue;
            }
            let first = DIRECTIONS[self.random.index(4)];
            let Some(direction) = self.next_direction(start, first) else {
                continue;
            };
            let next = (start.0 + direction.0, start.1 + direction.1);
            self.take(start);
            self.take(next);
            let hue = HUES[self.lines.len() % HUES.len()] + self.random.range(-0.02, 0.02);
            let longest = self.random.range(LONGEST.0, LONGEST.1) as usize;
            let (cx, cy) = self.centre(start);
            let r = self.cell * 0.2;
            let ring = (0..RING_POINTS)
                .map(|k| {
                    let (s, c) = (k as f32 / RING_POINTS as f32 * TAU).sin_cos();
                    (cx as f32 + c * r, cy as f32 + s * r)
                })
                .collect();
            self.lines.push(Line {
                ring,
                cells: vec![start, next],
                direction,
                progress: 0.0,
                growing: true,
                longest,
                hue,
                shape: Vec::new(),
            });
            return true;
        }
        false
    }

    fn centre(&self, (x, y): Cell) -> (f64, f64) {
        (
            (self.origin.0 + x as f32 * self.cell) as f64,
            (self.origin.1 + y as f32 * self.cell) as f64,
        )
    }

    /// The line's tube so far: straight runs, a rounded corner at each turn, and the growing end
    /// part of the way to its last cell; flattened.
    fn outline(&self, line: &Line) -> Vec<(f32, f32)> {
        let n = line.cells.len();
        let mut points: Vec<(f64, f64)> = Vec::with_capacity(n);
        for (i, &cell) in line.cells.iter().enumerate().take(n - 1) {
            // Only where it turns: the cells of a straight run add nothing.
            let turns = i == 0 || {
                let (a, b) = (line.cells[i - 1], line.cells[i + 1]);
                (cell.0 - a.0, cell.1 - a.1) != (b.0 - cell.0, b.1 - cell.1)
            };
            if turns {
                points.push(self.centre(cell));
            }
        }
        let (from, to) = (
            self.centre(line.cells[n - 2]),
            self.centre(line.cells[n - 1]),
        );
        let p = line.progress as f64;
        points.push((from.0 + (to.0 - from.0) * p, from.1 + (to.1 - from.1) * p));
        let mut path = BezPath::new();
        path.move_to(points[0]);
        let radius = CORNER * self.cell as f64;
        let last = points.len() - 1;
        for i in 1..last {
            let (a, b, c) = (points[i - 1], points[i], points[i + 1]);
            let into = (b.0 - a.0).hypot(b.1 - a.1);
            let out = (c.0 - b.0).hypot(c.1 - b.1);
            // A run between two corners lends half of itself to each.
            let r = radius
                .min(if i == 1 { into } else { into / 2.0 })
                .min(if i + 1 == last { out } else { out / 2.0 });
            if into < 1e-6 || out < 1e-6 {
                continue;
            }
            path.line_to((b.0 - (b.0 - a.0) / into * r, b.1 - (b.1 - a.1) / into * r));
            path.quad_to(
                b,
                (b.0 + (c.0 - b.0) / out * r, b.1 + (c.1 - b.1) / out * r),
            );
        }
        path.line_to(points[last]);
        let mut flat = Vec::new();
        svg::kurbo::flatten(&path, FLAT, |element| {
            if let svg::kurbo::PathEl::MoveTo(p) | svg::kurbo::PathEl::LineTo(p) = element {
                flat.push((p.x as f32, p.y as f32));
            }
        });
        flat
    }

    fn restart(&mut self) {
        self.lines.clear();
        self.taken.fill(false);
        self.full_since = None;
    }
}

impl Saver for Neon {
    fn step(&mut self, dt: f32) {
        if let Some(since) = &mut self.full_since {
            *since += dt;
            if *since <= HOLD + FADE {
                return;
            }
            self.restart();
        }
        for i in 0..self.lines.len() {
            if !self.lines[i].growing {
                continue;
            }
            self.lines[i].progress += SPEED * dt;
            while self.lines[i].growing && self.lines[i].progress >= 1.0 {
                let line = &self.lines[i];
                let at = line.cells[line.cells.len() - 1];
                let next = if line.cells.len() > line.longest {
                    None
                } else {
                    self.next_direction(at, line.direction)
                };
                let line = &mut self.lines[i];
                match next {
                    Some(direction) => {
                        line.progress -= 1.0;
                        line.direction = direction;
                        let cell = (at.0 + direction.0, at.1 + direction.1);
                        line.cells.push(cell);
                        self.take(cell);
                    }
                    None => {
                        line.progress = 1.0;
                        line.growing = false;
                    }
                }
            }
            let shape = self.outline(&self.lines[i]);
            self.lines[i].shape = shape;
        }
        let growing = self.lines.iter().filter(|l| l.growing).count();
        let taken = self.taken.iter().filter(|t| **t).count() as f32 / self.taken.len() as f32;
        if self.lines.len() >= MOST || taken > FULL {
            if growing == 0 {
                self.full_since = Some(0.0);
            }
            return;
        }
        for _ in growing..GROWING {
            if !self.start_line() {
                self.full_since = Some(0.0);
                break;
            }
        }
    }

    fn draw(&self, sketch: &mut Sketch) {
        if let Some(since) = self.full_since {
            sketch.set_opacity(1.0 - ((since - HOLD) / FADE).clamp(0.0, 1.0));
        }
        let cell = self.cell;
        for line in &self.lines {
            for (colour, width) in [
                (hsla(line.hue, 1.0, 0.55, 0.16), cell * 0.5),
                (hsla(line.hue, 1.0, 0.6, 0.9), cell * 0.14),
                (hsla(line.hue, 0.6, 0.9, 0.9), (cell * 0.04).max(0.8)),
            ] {
                sketch.stroke(&line.shape, width, colour, Ends::Round, false);
            }
            sketch.stroke(
                &line.ring,
                cell * 0.08,
                hsla(line.hue, 1.0, 0.7, 0.9),
                Ends::Round,
                true,
            );
        }
    }
}
