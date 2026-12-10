//! The meshes every solid saver draws from, made once when the painter starts: a position and a
//! normal per corner, in triangles.

use super::Mesh;
use super::math::V3;
use std::f32::consts::TAU;
use std::ops::Range;

/// The corners of all meshes one after the other, and the range of each, in the order of `Mesh`.
pub struct Meshes {
    /// Position then normal, six floats a corner.
    pub vertices: Vec<f32>,
    pub ranges: Vec<Range<u32>>,
}

/// The floats of one corner.
pub const FLOATS: usize = 6;

pub fn build() -> Meshes {
    let mut vertices = Vec::new();
    let mut ranges = Vec::new();
    for mesh in Mesh::ALL {
        let start = (vertices.len() / FLOATS) as u32;
        match mesh {
            Mesh::Sphere => sphere(&mut vertices, 20, 12),
            Mesh::Tube => tube(&mut vertices, 20),
            Mesh::Ring => ring(&mut vertices, 6, 10, RING_THICKNESS),
            Mesh::Icosahedron => flat(&mut vertices, &icosahedron()),
            Mesh::Octahedron => flat(&mut vertices, &by_edges(&OCTAHEDRON, 2f32.sqrt())),
            Mesh::Cube => flat(&mut vertices, &cube()),
            Mesh::Tetrahedron => flat(&mut vertices, &by_edges(&TETRAHEDRON, 8f32.sqrt())),
            Mesh::Gem => flat(&mut vertices, &gem()),
        }
        ranges.push(start..(vertices.len() / FLOATS) as u32);
    }
    Meshes { vertices, ranges }
}

/// How thick the ring's band is, against its radius of 1.
pub const RING_THICKNESS: f32 = 0.08;

fn corner(out: &mut Vec<f32>, p: V3, n: V3) {
    out.extend([p.x, p.y, p.z, n.x, n.y, n.z]);
}

/// A sphere of radius 1, smooth.
fn sphere(out: &mut Vec<f32>, around: u32, down: u32) {
    let at = |i: u32, j: u32| {
        let (theta, phi) = (
            i as f32 / down as f32 * std::f32::consts::PI,
            j as f32 / around as f32 * TAU,
        );
        V3::new(
            theta.sin() * phi.cos(),
            theta.cos(),
            theta.sin() * phi.sin(),
        )
    };
    for i in 0..down {
        for j in 0..around {
            let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
            for p in [a, b, c, a, c, d] {
                corner(out, p, p);
            }
        }
    }
}

/// An open cylinder of radius 1 from y = 0 to y = 1, smooth: the ends are left to what joins it.
fn tube(out: &mut Vec<f32>, around: u32) {
    let at = |j: u32| {
        let phi = j as f32 / around as f32 * TAU;
        V3::new(phi.cos(), 0.0, phi.sin())
    };
    for j in 0..around {
        let (a, b) = (at(j), at(j + 1));
        let up = |p: V3| p + V3::Y;
        for (p, n) in [(a, a), (up(a), a), (up(b), b), (a, a), (up(b), b), (b, b)] {
            corner(out, p, n);
        }
    }
}

/// A band of `thickness` bent into a polygon of `sides` around the z axis, radius 1.
fn ring(out: &mut Vec<f32>, sides: u32, around: u32, thickness: f32) {
    let at = |i: u32, j: u32| {
        let (theta, phi) = (
            i as f32 / sides as f32 * TAU,
            j as f32 / around as f32 * TAU,
        );
        let out_of = V3::new(theta.cos(), theta.sin(), 0.0);
        let normal = out_of * phi.cos() + V3::Z * phi.sin();
        (out_of + normal * thickness, normal)
    };
    for i in 0..sides {
        for j in 0..around {
            let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
            for (p, n) in [a, b, c, a, c, d] {
                corner(out, p, n);
            }
        }
    }
}

/// The faces of a convex solid around the origin, each with its own normal: facets, not curves.
fn flat(out: &mut Vec<f32>, faces: &[Vec<V3>]) {
    for face in faces {
        let centre = face.iter().fold(V3::ZERO, |s, &p| s + p) * (1.0 / face.len() as f32);
        let mut n = (face[1] - face[0]).cross(face[2] - face[0]).normalized();
        if n.dot(centre) < 0.0 {
            n = -n;
        }
        for k in 1..face.len() - 1 {
            for p in [face[0], face[k], face[k + 1]] {
                corner(out, p, n);
            }
        }
    }
}

const OCTAHEDRON: [V3; 6] = [
    V3::new(1.0, 0.0, 0.0),
    V3::new(-1.0, 0.0, 0.0),
    V3::new(0.0, 1.0, 0.0),
    V3::new(0.0, -1.0, 0.0),
    V3::new(0.0, 0.0, 1.0),
    V3::new(0.0, 0.0, -1.0),
];

const TETRAHEDRON: [V3; 4] = [
    V3::new(1.0, 1.0, 1.0),
    V3::new(1.0, -1.0, -1.0),
    V3::new(-1.0, 1.0, -1.0),
    V3::new(-1.0, -1.0, 1.0),
];

/// The triangles of a solid whose faces are all triangles with sides `edge` long.
fn by_edges(points: &[V3], edge: f32) -> Vec<Vec<V3>> {
    let near = |a: V3, b: V3| ((a - b).length() - edge).abs() < 1e-3;
    let scale = 1.0 / points[0].length();
    let mut faces = Vec::new();
    for i in 0..points.len() {
        for j in i + 1..points.len() {
            for k in j + 1..points.len() {
                let (a, b, c) = (points[i], points[j], points[k]);
                if near(a, b) && near(b, c) && near(a, c) {
                    faces.push(vec![a * scale, b * scale, c * scale]);
                }
            }
        }
    }
    faces
}

fn icosahedron() -> Vec<Vec<V3>> {
    let g = (1.0 + 5f32.sqrt()) / 2.0;
    let mut points = Vec::new();
    for a in [-1.0, 1.0] {
        for b in [-g, g] {
            points.extend([V3::new(0.0, a, b), V3::new(a, b, 0.0), V3::new(b, 0.0, a)]);
        }
    }
    by_edges(&points, 2.0)
}

/// A cube whose corners are 1 from its middle.
fn cube() -> Vec<Vec<V3>> {
    let h = 1.0 / 3f32.sqrt();
    let mut faces = Vec::new();
    for axis in 0..3 {
        for sign in [-h, h] {
            let at = |u: f32, v: f32| {
                let mut p = [0.0; 3];
                p[axis] = sign;
                p[(axis + 1) % 3] = u;
                p[(axis + 2) % 3] = v;
                V3::new(p[0], p[1], p[2])
            };
            faces.push(vec![at(-h, -h), at(h, -h), at(h, h), at(-h, h)]);
        }
    }
    faces
}

/// Two six-sided pyramids base to base, longer than wide: a cut stone.
fn gem() -> Vec<Vec<V3>> {
    let (top, bottom) = (V3::new(0.0, 1.0, 0.0), V3::new(0.0, -0.75, 0.0));
    let rim = |i: u32| {
        let a = i as f32 / 6.0 * TAU;
        V3::new(a.cos() * 0.6, 0.15, a.sin() * 0.6)
    };
    (0..6)
        .flat_map(|i| {
            [
                vec![top, rim(i), rim(i + 1)],
                vec![bottom, rim(i + 1), rim(i)],
            ]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each solid has the faces it should, every mesh has whole triangles, and no normal is zero.
    #[test]
    fn the_meshes_are_whole() {
        assert_eq!(icosahedron().len(), 20);
        assert_eq!(by_edges(&OCTAHEDRON, 2f32.sqrt()).len(), 8);
        assert_eq!(by_edges(&TETRAHEDRON, 8f32.sqrt()).len(), 4);
        let m = build();
        assert_eq!(m.ranges.len(), Mesh::ALL.len());
        for r in &m.ranges {
            assert!(!r.is_empty() && r.len() % 3 == 0, "{r:?}");
        }
        for c in m.vertices.chunks(FLOATS) {
            let n = V3::new(c[3], c[4], c[5]);
            assert!((n.length() - 1.0).abs() < 1e-3, "{c:?}");
        }
    }
}
