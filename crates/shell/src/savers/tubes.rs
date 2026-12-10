//! Tubes: glossy pipes that grow cell by cell through a 3D grid, mostly straight, with a ball at
//! each turn, never crossing. When the grid is full enough they sink into the dark together and
//! the grid starts again.

use super::Random;
use super::solid::math::{V3, basis};
use super::solid::{Frame, Material, Mesh, Scene};
use std::f32::consts::TAU;

/// The cells of the grid up and down and front to back; across, as many as the box is wider.
const CELLS: i32 = 10;
/// How fast a pipe grows, in cells a second.
const SPEED: f32 = 5.0;
/// How many pipes grow at once, and how many before the grid starts again.
const GROWING: usize = 4;
const MOST: usize = 24;
/// Seconds between two new pipes.
const STAGGER: f32 = 0.6;
/// The odds of going straight on, when it can.
const STRAIGHT: f32 = 0.7;
/// The grid starts again once this part of its cells is taken.
const FULL: f32 = 0.3;
/// Seconds of the full grid still, then of sinking into the dark.
const HOLD: f32 = 3.0;
const FADE: f32 = 2.0;
/// The radius of a pipe and of the ball at a turn, in cells.
const RADIUS: f32 = 0.26;
const JOINT: f32 = 0.34;
const MATERIAL: Material = Material {
    shine: 60.0,
    gloss: 0.9,
    glow: 0.0,
};
/// Enamelled colours, in sRGB.
const COLOURS: [[f32; 3]; 8] = [
    [0.85, 0.12, 0.1],
    [0.1, 0.65, 0.2],
    [0.12, 0.3, 0.9],
    [0.95, 0.75, 0.1],
    [0.1, 0.75, 0.8],
    [0.8, 0.2, 0.75],
    [0.95, 0.45, 0.1],
    [0.8, 0.82, 0.85],
];
const BACKGROUND: [f32; 3] = [0.0, 0.0, 0.015];

type Cell = [i32; 3];

const DIRECTIONS: [Cell; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
];

fn add(a: Cell, b: Cell) -> Cell {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Which cells are taken.
struct Grid {
    size: Cell,
    taken: Vec<bool>,
    count: usize,
}

impl Grid {
    fn index(&self, c: Cell) -> Option<usize> {
        let inside = (0..3).all(|i| (0..self.size[i]).contains(&c[i]));
        inside.then(|| ((c[2] * self.size[1] + c[1]) * self.size[0] + c[0]) as usize)
    }

    fn free(&self, c: Cell) -> bool {
        self.index(c).is_some_and(|i| !self.taken[i])
    }

    fn take(&mut self, c: Cell) {
        if let Some(i) = self.index(c)
            && !std::mem::replace(&mut self.taken[i], true)
        {
            self.count += 1;
        }
    }

    /// The middle of a cell, with the grid's middle at the origin.
    fn centre(&self, c: Cell) -> V3 {
        let at = |i: usize| c[i] as f32 - (self.size[i] - 1) as f32 / 2.0;
        V3::new(at(0), at(1), at(2))
    }
}

struct Tube {
    /// The cells it went through; the last is the one it grows into.
    cells: Vec<Cell>,
    /// The indices of the cells where it turns.
    corners: Vec<usize>,
    direction: Cell,
    /// How far it has grown into the last cell, from 0 to 1.
    progress: f32,
    growing: bool,
    colour: [f32; 3],
}

impl Tube {
    /// Grows by `distance` cells, turning where it must or where it likes, and stops where it
    /// can go nowhere.
    fn grow(&mut self, distance: f32, grid: &mut Grid, random: &mut Random) {
        self.progress += distance;
        while self.growing && self.progress >= 1.0 {
            let here = *self.cells.last().expect("a tube has two cells");
            let straight = add(here, self.direction);
            let next = if grid.free(straight) && random.next() < STRAIGHT {
                Some(self.direction)
            } else {
                let open: Vec<Cell> = DIRECTIONS
                    .into_iter()
                    .filter(|&d| grid.free(add(here, d)))
                    .collect();
                (!open.is_empty()).then(|| open[random.index(open.len())])
            };
            let Some(direction) = next else {
                self.growing = false;
                self.progress = 1.0;
                break;
            };
            if direction != self.direction {
                self.corners.push(self.cells.len() - 1);
                self.direction = direction;
            }
            let cell = add(here, direction);
            grid.take(cell);
            self.cells.push(cell);
            self.progress -= 1.0;
        }
    }
}

pub struct Tubes {
    grid: Grid,
    tubes: Vec<Tube>,
    random: Random,
    time: f32,
    since_start: f32,
    /// The seconds since the grid was full; `None` while it fills.
    full_since: Option<f32>,
}

impl Tubes {
    pub fn new(aspect: f32) -> Self {
        let across = ((CELLS as f32 * aspect).round() as i32).clamp(5, 2 * CELLS);
        let size = [across, CELLS, CELLS];
        Self {
            grid: Grid {
                size,
                taken: vec![false; (size[0] * size[1] * size[2]) as usize],
                count: 0,
            },
            tubes: Vec::new(),
            random: Random::new(),
            time: 0.0,
            since_start: STAGGER,
            full_since: None,
        }
    }

    /// A new pipe from a free cell toward a free neighbour; `false` when none was found.
    fn start(&mut self) -> bool {
        let size = self.grid.size;
        for _ in 0..40 {
            let r = &mut self.random;
            let cell = [
                r.index(size[0] as usize) as i32,
                r.index(size[1] as usize) as i32,
                r.index(size[2] as usize) as i32,
            ];
            if !self.grid.free(cell) {
                continue;
            }
            let open: Vec<Cell> = DIRECTIONS
                .into_iter()
                .filter(|&d| self.grid.free(add(cell, d)))
                .collect();
            if open.is_empty() {
                continue;
            }
            let direction = open[self.random.index(open.len())];
            let next = add(cell, direction);
            self.grid.take(cell);
            self.grid.take(next);
            let colour = COLOURS[self.random.index(COLOURS.len())];
            self.tubes.push(Tube {
                cells: vec![cell, next],
                corners: Vec::new(),
                direction,
                progress: 0.0,
                growing: true,
                colour,
            });
            return true;
        }
        false
    }

    fn clear(&mut self) {
        self.grid.taken.fill(false);
        self.grid.count = 0;
        self.tubes.clear();
        self.full_since = None;
        self.since_start = STAGGER;
    }
}

impl Scene for Tubes {
    fn background(&self) -> [f32; 3] {
        BACKGROUND
    }

    fn step(&mut self, dt: f32) {
        self.time += dt;
        if let Some(since) = &mut self.full_since {
            *since += dt;
            if *since > HOLD + FADE {
                self.clear();
            }
            return;
        }
        for tube in self.tubes.iter_mut().filter(|t| t.growing) {
            tube.grow(SPEED * dt, &mut self.grid, &mut self.random);
        }
        self.since_start += dt;
        let growing = self.tubes.iter().filter(|t| t.growing).count();
        let mut stuck = false;
        if growing < GROWING && self.tubes.len() < MOST && self.since_start >= STAGGER {
            self.since_start = 0.0;
            stuck = !self.start();
        }
        let full = self.grid.count as f32 >= FULL * self.grid.taken.len() as f32;
        let done = growing == 0 && (self.tubes.len() >= MOST || stuck);
        if full || done {
            self.full_since = Some(0.0);
        }
    }

    fn draw(&self, frame: &mut Frame) {
        let shown = match self.full_since {
            Some(since) if since > HOLD => 1.0 - (since - HOLD) / FADE,
            _ => 1.0,
        };
        // The eye swings slowly around the front of the grid, a little above it.
        let size = self.grid.size;
        let fov = frame.camera.fov;
        let aspect = size[0] as f32 / size[1] as f32;
        let half = (size[1] as f32 / 2.0).max(size[0] as f32 / 2.0 / aspect) * 1.35;
        let distance = half / (fov / 2.0).tan() + size[2] as f32 / 2.0;
        let yaw = 0.5 * (self.time * TAU / 80.0).sin();
        let pitch = 0.22 + 0.12 * (self.time * TAU / 57.0).sin();
        frame.camera.eye = V3::new(
            distance * yaw.sin() * pitch.cos(),
            distance * pitch.sin(),
            distance * yaw.cos() * pitch.cos(),
        );
        frame.camera.far = distance * 3.0;
        frame.fog = 0.3 / distance;
        for tube in &self.tubes {
            let n = tube.cells.len();
            let head = self
                .grid
                .centre(tube.cells[n - 2])
                .lerp(self.grid.centre(tube.cells[n - 1]), tube.progress);
            let mut points = vec![(self.grid.centre(tube.cells[0]), JOINT)];
            points.extend(
                tube.corners
                    .iter()
                    .map(|&i| (self.grid.centre(tube.cells[i]), JOINT)),
            );
            points.push((head, RADIUS));
            for pair in points.windows(2) {
                let (a, b) = (pair[0].0, pair[1].0);
                let along = b - a;
                if along.length() < 1e-4 {
                    continue;
                }
                let (u, v) = along.perpendiculars();
                let model = basis(a, u * RADIUS, along, v * RADIUS);
                frame.add(Mesh::Tube, model, tube.colour, shown, MATERIAL);
            }
            for (at, radius) in points {
                let model = basis(
                    at,
                    V3::new(radius, 0.0, 0.0),
                    V3::new(0.0, radius, 0.0),
                    V3::new(0.0, 0.0, radius),
                );
                frame.add(Mesh::Sphere, model, tube.colour, shown, MATERIAL);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Over several fills, every pipe moves one cell at a time along the grid, inside it, and
    /// no cell holds two pipes.
    #[test]
    fn pipes_stay_in_the_grid_and_never_cross() {
        let mut tubes = Tubes::new(16.0 / 9.0);
        let mut fills = 0;
        for _ in 0..30 * 300 {
            let was_full = tubes.full_since.is_some();
            tubes.step(1.0 / 30.0);
            if !was_full && tubes.full_since.is_some() {
                fills += 1;
                let mut seen = std::collections::HashSet::new();
                for tube in &tubes.tubes {
                    for pair in tube.cells.windows(2) {
                        let step: i32 = (0..3).map(|i| (pair[1][i] - pair[0][i]).abs()).sum();
                        assert_eq!(step, 1, "{pair:?}");
                    }
                    for &c in &tube.cells {
                        assert!(tubes.grid.index(c).is_some(), "{c:?} outside");
                        assert!(seen.insert(c), "{c:?} taken twice");
                    }
                }
                assert_eq!(seen.len(), tubes.grid.count);
            }
        }
        assert!(fills >= 3, "only {fills} fills in five minutes");
    }
}
