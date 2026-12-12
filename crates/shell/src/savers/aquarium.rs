//! An aquarium built from the solid painter's shared meshes.
use super::solid::math::{Mat4, V3, basis, mul, place};
use super::solid::{Frame, Material, Mesh, Scene};

const SKIN: Material = Material {
    shine: 32.0,
    gloss: 0.45,
    glow: 0.12,
};
const COLOURS: [[f32; 3]; 4] = [
    [1.0, 0.42, 0.04],
    [0.12, 0.69, 0.98],
    [1.0, 0.78, 0.08],
    [0.96, 0.19, 0.41],
];

pub struct Aquarium {
    time: f32,
    aspect: f32,
}

fn stretch(at: V3, x: f32, y: f32, z: f32) -> Mat4 {
    basis(at, V3::new(x, 0.0, 0.0), V3::Y * y, V3::Z * z)
}

impl Aquarium {
    pub fn new(aspect: f32) -> Self {
        Self { time: 0.0, aspect }
    }

    fn fish(&self, frame: &mut Frame, index: usize) {
        let i = index as f32;
        let t = self.time;
        let phase = i * 2.39996;
        let z = 1.6 - (i * 1.17) % 5.0;
        let range = (10.0 - z) * 0.43 * self.aspect + 1.6;
        let speed = 0.56 + 0.18 * (i % 4.0);
        let x = (i * range * 0.764 + t * speed).rem_euclid(2.0 * range) - range;
        let y = 2.65 * phase.sin() + 0.28 * (t * 0.85 + phase).cos();
        let facing = if index.is_multiple_of(2) { 1.0 } else { -1.0 };
        let beat = (t * 5.0 + phase).sin();
        let model = place(
            V3::new(x * facing, y, z),
            V3::Y,
            if facing > 0.0 {
                beat * 0.1
            } else {
                std::f32::consts::PI + beat * 0.1
            },
            0.6 + 0.12 * (i % 4.0),
        );
        let mut part = |mesh, at, w, h, d, colour| {
            frame.add(mesh, mul(&model, &stretch(at, w, h, d)), colour, 1.0, SKIN)
        };
        let colour = COLOURS[index % COLOURS.len()];
        part(Mesh::Sphere, V3::ZERO, 0.83, 0.39, 0.25, colour);
        part(
            Mesh::Octahedron,
            V3::new(-0.15, 0.33, 0.0),
            0.38,
            0.25,
            0.05,
            colour,
        );
        for side in [-1.0, 1.0] {
            part(
                Mesh::Octahedron,
                V3::new(-0.93, 0.14 * side, 0.18 * beat),
                0.32,
                0.24,
                0.07,
                colour,
            );
            part(
                Mesh::Sphere,
                V3::new(0.5, 0.09, 0.19 * side),
                0.095,
                0.095,
                0.05,
                [0.95, 0.98, 1.0],
            );
            part(
                Mesh::Sphere,
                V3::new(0.53, 0.09, 0.23 * side),
                0.054,
                0.054,
                0.025,
                [0.01, 0.03, 0.08],
            );
        }
        for band in [-0.38, 0.18] {
            let k = (1.0_f32 - (band / 0.83_f32).powi(2)).sqrt();
            part(
                Mesh::Sphere,
                V3::new(band, 0.0, 0.0),
                0.095,
                0.414 * k,
                0.27 * k,
                [0.94, 0.96, 0.99],
            );
        }
    }
}

impl Scene for Aquarium {
    fn background(&self) -> [f32; 3] {
        [0.012, 0.145, 0.24]
    }
    fn step_time(&self) -> f32 {
        1.0 / 24.0
    }
    fn step(&mut self, dt: f32) {
        self.time += dt;
    }
    fn draw(&self, frame: &mut Frame) {
        let t = self.time;
        frame.fog = 0.032;
        frame.key.toward = V3::new((t * 0.31).sin() * 0.5, 0.94, 0.45).normalized();
        frame.key.colour = [0.78, 1.0, 1.0];
        frame.fill.colour = [0.18, 0.5, 0.72];
        frame.ambient = [0.14, 0.25, 0.34];
        for i in 0..15 {
            self.fish(frame, i);
        }
        let span = 4.8 * self.aspect;
        for i in 0..40 {
            let f = i as f32;
            let x = (f / 19.5 - 1.0) * span;
            let y = -4.15 + 0.16 * (x * 1.7).sin();
            frame.add(
                Mesh::Icosahedron,
                stretch(V3::new(x, y, 0.0), span * 0.08, 0.49, 0.54),
                [0.45, 0.37, 0.25],
                1.0,
                SKIN,
            );
            if i % 7 < 3 {
                for j in -1..=1 {
                    let h = 0.52 + 0.73 * (x + j as f32).sin().abs();
                    let lean = 0.34 * j as f32 + 0.16 * (t * 1.25 + x).sin();
                    let leaf = place(V3::new(x - lean * h, y + h, -0.6), V3::Z, lean, 1.0);
                    frame.add(
                        Mesh::Sphere,
                        mul(&leaf, &stretch(V3::ZERO, 0.107, h, 0.052)),
                        [0.07, 0.55 + h * 0.17, 0.27],
                        1.0,
                        SKIN,
                    );
                }
            }
            let rise = (f * 3.93 + t * (0.5 + 0.08 * (f % 3.0))).rem_euclid(9.0) - 4.5;
            let stream = (f % 3.0 - 1.0) * span * 0.63 + 0.12 * (rise * 2.0 + f).sin();
            frame.add(
                Mesh::Sphere,
                place(
                    V3::new(stream, rise, 0.4),
                    V3::Y,
                    0.0,
                    0.025 + 0.013 * (f % 4.0),
                ),
                [0.48, 0.92, 1.0],
                0.47,
                SKIN,
            );
        }
    }
}
