//! What a flat saver draws in one step: triangles in logical pixels, each vertex with its sRGB
//! colour and, on a stroke, its distance from the middle line. See "The flat savers draw on the
//! GPU" in `src/md/features/screen-savers.md`.

use super::super::Affine;
use anti_webui::prelude::*;
use std::f32::consts::{PI, TAU};

/// The floats of a vertex, as the shader reads them: where (2), the colour (4), and the distance
/// from the middle line with the half width (2).
pub const VERTEX_FLOATS: usize = 8;
/// How far a stroke reaches past its half width, in logical pixels: room for the ramp of its edge.
const RAMP: f32 = 1.0;
/// A half width that says "a fill": the shader does not smooth its edges, the multisampling does.
const FILL: f32 = -1.0;
/// The most a mitre lengthens a join: sharper corners are cut short.
const MITRE: f32 = 3.0;
/// The most the chord of a round part strays from the circle, in logical pixels.
const ROUND_ERROR: f32 = 0.25;

/// How a stroke ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ends {
    Round,
    /// Cut square at the end points.
    Butt,
}

#[derive(Default)]
pub struct Sketch {
    vertices: Vec<f32>,
    indices: Vec<u32>,
    /// How much of all of it shows, from 0 to 1: the opacity of the whole canvas.
    opacity: f32,
}

impl Sketch {
    pub fn new() -> Self {
        Self {
            opacity: 1.0,
            ..Self::default()
        }
    }

    pub fn vertices(&self) -> &[f32] {
        &self.vertices
    }

    pub fn indices(&self) -> &[u32] {
        &self.indices
    }

    pub fn opacity(&self) -> f32 {
        self.opacity
    }

    /// How much of all of it shows, from 0 to 1: the picture fades as one.
    pub fn set_opacity(&mut self, opacity: f32) {
        self.opacity = opacity.clamp(0.0, 1.0);
    }

    fn vertex(&mut self, (x, y): (f32, f32), c: Color, across: f32, half: f32) -> u32 {
        let index = (self.vertices.len() / VERTEX_FLOATS) as u32;
        self.vertices
            .extend([x, y, c.r, c.g, c.b, c.a, across, half]);
        index
    }

    fn triangle(&mut self, a: u32, b: u32, c: u32) {
        self.indices.extend([a, b, c]);
    }

    /// A straight line from `a` to `b`, `width` wide, with round ends. A line of no length is a
    /// dot.
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), width: f32, colour: Color) {
        self.stroke(&[a, b], width, colour, Ends::Round, false);
    }

    /// A disc of `radius` about `at`, its edge smoothed.
    pub fn dot(&mut self, at: (f32, f32), radius: f32, colour: Color) {
        let reach = radius + RAMP;
        let centre = self.vertex(at, colour, 0.0, radius);
        let n = round_steps(reach, TAU);
        let first = self.vertices.len() / VERTEX_FLOATS;
        for k in 0..n {
            let (s, c) = (k as f32 / n as f32 * TAU).sin_cos();
            self.vertex((at.0 + c * reach, at.1 + s * reach), colour, reach, radius);
        }
        for k in 0..n {
            let (a, b) = (first + k, first + (k + 1) % n);
            self.triangle(centre, a as u32, b as u32);
        }
    }

    /// A line through `points`, `width` wide, in one colour; `closed` joins the last point to the
    /// first.
    pub fn stroke(
        &mut self,
        points: &[(f32, f32)],
        width: f32,
        colour: Color,
        ends: Ends,
        closed: bool,
    ) {
        self.polyline(points.len(), |i| points[i], |_| colour, width, ends, closed);
    }

    /// A line through `points`, each with its colour, which goes smoothly from one to the next.
    pub fn stroke_shaded(
        &mut self,
        points: &[(f32, f32, Color)],
        width: f32,
        ends: Ends,
        closed: bool,
    ) {
        self.polyline(
            points.len(),
            |i| (points[i].0, points[i].1),
            |i| points[i].2,
            width,
            ends,
            closed,
        );
    }

    /// One strip along the points, mitred at each join so that its pieces never overlap: a
    /// translucent line would be brighter where they did.
    fn polyline(
        &mut self,
        count: usize,
        point: impl Fn(usize) -> (f32, f32),
        colour: impl Fn(usize) -> Color,
        width: f32,
        ends: Ends,
        closed: bool,
    ) {
        // The points that move on from the one before: a join needs a direction.
        let mut kept: Vec<usize> = Vec::with_capacity(count);
        for i in 0..count {
            let p = point(i);
            if kept.last().is_none_or(|&j| distance(point(j), p) > 1e-3) {
                kept.push(i);
            }
        }
        if closed && kept.len() > 1 && distance(point(kept[0]), point(kept[kept.len() - 1])) <= 1e-3
        {
            kept.pop();
        }
        let half = width / 2.0;
        if kept.len() < 2 {
            if let (Some(&i), Ends::Round) = (kept.first(), ends) {
                self.dot(point(i), half, colour(i));
            }
            return;
        }
        let closed = closed && kept.len() > 2;
        let n = kept.len();
        let reach = half + RAMP;
        let at = |k: usize| point(kept[k]);
        let way = |from: usize, to: usize| unit(sub(at(to), at(from)));
        let first = (self.vertices.len() / VERTEX_FLOATS) as u32;
        for (k, &index) in kept.iter().enumerate() {
            let into = if k > 0 {
                Some(way(k - 1, k))
            } else if closed {
                Some(way(n - 1, 0))
            } else {
                None
            };
            let out = if k + 1 < n {
                Some(way(k, k + 1))
            } else if closed {
                Some(way(n - 1, 0))
            } else {
                None
            };
            let (normal, stretch) = match (into, out) {
                (Some(a), Some(b)) => {
                    let tangent = unit((a.0 + b.0, a.1 + b.1));
                    let normal = if tangent == (0.0, 0.0) {
                        perpendicular(b)
                    } else {
                        perpendicular(tangent)
                    };
                    let cos = normal.0 * -b.1 + normal.1 * b.0;
                    (normal, 1.0 / cos.abs().max(1.0 / MITRE))
                }
                (Some(d), None) | (None, Some(d)) => (perpendicular(d), 1.0),
                (None, None) => unreachable!("two points at least"),
            };
            let p = point(index);
            let c = colour(index);
            let o = (normal.0 * reach * stretch, normal.1 * reach * stretch);
            self.vertex((p.0 + o.0, p.1 + o.1), c, reach, half);
            self.vertex((p.0 - o.0, p.1 - o.1), c, -reach, half);
        }
        let pieces = if closed { n } else { n - 1 };
        for k in 0..pieces {
            let (a, b) = (k as u32, ((k + 1) % n) as u32);
            let (l0, r0, l1, r1) = (
                first + 2 * a,
                first + 2 * a + 1,
                first + 2 * b,
                first + 2 * b + 1,
            );
            self.triangle(l0, r0, l1);
            self.triangle(r0, r1, l1);
        }
        if !closed && ends == Ends::Round {
            let start = way(0, 1);
            let end = way(n - 2, n - 1);
            self.cap(at(0), (-start.0, -start.1), half, colour(kept[0]));
            self.cap(at(n - 1), end, half, colour(kept[n - 1]));
        }
    }

    /// The half disc past the end `at` of a stroke going `out`.
    fn cap(&mut self, at: (f32, f32), out: (f32, f32), half: f32, colour: Color) {
        let reach = half + RAMP;
        let normal = perpendicular(out);
        let centre = self.vertex(at, colour, 0.0, half);
        let n = round_steps(reach, PI);
        let first = (self.vertices.len() / VERTEX_FLOATS) as u32;
        for k in 0..=n {
            let (s, c) = (k as f32 / n as f32 * PI).sin_cos();
            let d = (normal.0 * c + out.0 * s, normal.1 * c + out.1 * s);
            self.vertex(
                (at.0 + d.0 * reach, at.1 + d.1 * reach),
                colour,
                reach,
                half,
            );
        }
        for k in 0..n as u32 {
            self.triangle(centre, first + k, first + k + 1);
        }
    }

    /// A filled mesh of columns of `rows` points each, column by column, each point with its
    /// colour: a band (two rows), a curtain or a sky with a row at each stop of its gradient.
    pub fn grid(&mut self, rows: usize, points: impl IntoIterator<Item = (f32, f32, Color)>) {
        let first = (self.vertices.len() / VERTEX_FLOATS) as u32;
        let mut count = 0;
        for (x, y, c) in points {
            self.vertex((x, y), c, 0.0, FILL);
            count += 1;
        }
        if rows < 2 {
            return;
        }
        let columns = count / rows;
        let rows = rows as u32;
        for column in 1..columns as u32 {
            for row in 1..rows {
                let at = |c: u32, r: u32| first + c * rows + r;
                let (a, b) = (at(column - 1, row - 1), at(column - 1, row));
                let (c, d) = (at(column, row - 1), at(column, row));
                self.triangle(a, b, c);
                self.triangle(b, d, c);
            }
        }
    }

    /// The circle of radius 1 about the origin moved by `transform` (an ellipse), filled by a
    /// radial gradient: a ring at each stop, given as its radius (0 to 1) and its colour.
    pub fn rings(&mut self, transform: Affine, rings: &[(f32, Color)]) {
        let (x0, y0) = transform.apply(0.0, 0.0);
        let (x1, y1) = transform.apply(1.0, 0.0);
        let (x2, y2) = transform.apply(0.0, 1.0);
        let radius = ((x1 - x0).hypot(y1 - y0)).max((x2 - x0).hypot(y2 - y0)) as f32;
        let n = round_steps(radius, TAU).max(12);
        let points = (0..=n).flat_map(|k| {
            let (s, c) = (k as f32 / n as f32 * TAU).sin_cos();
            rings.iter().map(move |&(r, colour)| {
                let (x, y) = transform.apply((c * r) as f64, (s * r) as f64);
                (x as f32, y as f32, colour)
            })
        });
        self.grid(rings.len(), points);
    }
}

/// How many straight pieces make an arc of `angle` radians and `radius` close enough.
fn round_steps(radius: f32, angle: f32) -> usize {
    if radius <= ROUND_ERROR {
        return 3;
    }
    let step = 2.0 * (1.0 - ROUND_ERROR / radius).acos();
    ((angle / step.max(1e-3)).ceil() as usize).clamp(3, 64)
}

fn sub(a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    (a.0 - b.0, a.1 - b.1)
}

fn distance(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn unit(v: (f32, f32)) -> (f32, f32) {
    let l = v.0.hypot(v.1);
    if l < 1e-9 {
        (0.0, 0.0)
    } else {
        (v.0 / l, v.1 / l)
    }
}

/// A quarter turn to the left of `d`, with y down.
fn perpendicular(d: (f32, f32)) -> (f32, f32) {
    (-d.1, d.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Color = Color::WHITE;

    fn sane(s: &Sketch) {
        let count = (s.vertices().len() / VERTEX_FLOATS) as u32;
        assert!(s.vertices().iter().all(|v| v.is_finite()));
        assert!(s.indices().iter().all(|&i| i < count));
        assert_eq!(s.indices().len() % 3, 0);
    }

    #[test]
    fn a_line_is_a_strip_and_two_caps() {
        let mut s = Sketch::new();
        s.line((0.0, 0.0), (10.0, 0.0), 2.0, WHITE);
        sane(&s);
        // The strip's corners reach the half width and the ramp past the line.
        let ys: Vec<f32> = s.vertices().chunks(VERTEX_FLOATS).map(|v| v[1]).collect();
        assert!(ys.iter().all(|y| y.abs() <= 2.0 + 1e-4));
        assert!(ys.iter().any(|y| (y - 2.0).abs() < 1e-4));
        let xs: Vec<f32> = s.vertices().chunks(VERTEX_FLOATS).map(|v| v[0]).collect();
        assert!(xs.iter().any(|x| *x < -1.9) && xs.iter().any(|x| *x > 11.9));
    }

    #[test]
    fn a_line_of_no_length_is_a_dot_and_a_butt_one_is_nothing() {
        let mut s = Sketch::new();
        s.line((5.0, 5.0), (5.0, 5.0), 4.0, WHITE);
        sane(&s);
        assert!(!s.indices().is_empty());
        let mut s = Sketch::new();
        s.stroke(&[(5.0, 5.0), (5.0, 5.0)], 4.0, WHITE, Ends::Butt, false);
        assert!(s.indices().is_empty());
    }

    #[test]
    fn a_closed_square_mitres_every_corner() {
        let mut s = Sketch::new();
        let square = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
        s.stroke(&square, 2.0, WHITE, Ends::Round, true);
        sane(&s);
        // Two vertices a corner, two triangles a side, no caps.
        assert_eq!(s.vertices().len() / VERTEX_FLOATS, 8);
        assert_eq!(s.indices().len(), 4 * 6);
        // The outer corner of the mitre is on the diagonal, √2 × 2 out.
        let far = s
            .vertices()
            .chunks(VERTEX_FLOATS)
            .map(|v| v[0].hypot(v[1]))
            .fold(0.0, f32::max);
        assert!(far > 14.1 + 2.0 * 2f32.sqrt() - 0.1);
    }

    #[test]
    fn a_grid_makes_two_triangles_a_cell_and_rings_close() {
        let mut s = Sketch::new();
        s.grid(
            3,
            (0..4).flat_map(|c| (0..3).map(move |r| (c as f32, r as f32, WHITE))),
        );
        sane(&s);
        assert_eq!(s.indices().len(), 3 * 2 * 6);
        let mut s = Sketch::new();
        s.rings(
            Affine::translation(50.0, 50.0).then_apply(&Affine::scaling(30.0, 20.0)),
            &[(0.0, WHITE), (1.0, WHITE)],
        );
        sane(&s);
        let v = s.vertices();
        let last = v.len() - VERTEX_FLOATS;
        // The last column is the first again, at the rim.
        assert!((v[VERTEX_FLOATS] - v[last]).abs() < 1e-3);
    }
}
