//! Crystals: faceted jewels that turn slowly as they drift toward the eye out of the dark, lit
//! by a warm light and a cool one.

use super::Random;
use super::solid::math::{V3, place};
use super::solid::{Frame, Material, Mesh, Scene, hue};

/// How many jewels there are.
const COUNT: usize = 140;
/// Where the eye is along z, and how far back a jewel starts.
const EYE: f32 = 9.0;
const FAR: f32 = -50.0;
/// How fast they drift, in units a second.
const SPEED: f32 = 2.4;
const SHAPES: [Mesh; 5] = [
    Mesh::Icosahedron,
    Mesh::Octahedron,
    Mesh::Cube,
    Mesh::Tetrahedron,
    Mesh::Gem,
];
const LOOK: Material = Material {
    shine: 90.0,
    gloss: 1.4,
    glow: 0.04,
};
const BACKGROUND: [f32; 3] = [0.01, 0.005, 0.03];
const FOV: f32 = 0.8;

struct Jewel {
    mesh: Mesh,
    at: V3,
    axis: V3,
    angle: f32,
    spin: f32,
    size: f32,
    colour: [f32; 3],
}

pub struct Crystals {
    jewels: Vec<Jewel>,
    aspect: f32,
    random: Random,
    time: f32,
}

impl Crystals {
    pub fn new(aspect: f32) -> Self {
        let mut c = Self {
            jewels: Vec::with_capacity(COUNT),
            aspect,
            random: Random::new(),
            time: 0.0,
        };
        for i in 0..COUNT {
            // Spread from far to near at first, so the field starts full.
            let z = FAR + (EYE - 2.0 - FAR) * (i as f32 + 0.5) / COUNT as f32;
            let jewel = c.jewel(z);
            c.jewels.push(jewel);
        }
        c
    }

    /// A new jewel at depth `z`, somewhere the eye sees.
    fn jewel(&mut self, z: f32) -> Jewel {
        let r = &mut self.random;
        let depth = EYE - z;
        let high = depth * (FOV / 2.0).tan();
        let wide = high * self.aspect;
        let axis = V3::new(r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0));
        Jewel {
            mesh: SHAPES[r.index(SHAPES.len())],
            at: V3::new(r.range(-wide, wide), r.range(-high, high), z),
            axis: if axis.length() < 0.1 { V3::Y } else { axis },
            angle: r.range(0.0, 6.3),
            spin: r.range(0.2, 0.7) * r.sign(),
            size: r.range(0.7, 1.5),
            colour: hue(r.next(), r.range(0.55, 0.85), r.range(0.45, 0.65)),
        }
    }
}

impl Scene for Crystals {
    fn background(&self) -> [f32; 3] {
        BACKGROUND
    }

    fn step(&mut self, dt: f32) {
        self.time += dt;
        for i in 0..self.jewels.len() {
            let j = &mut self.jewels[i];
            j.at.z += SPEED * dt;
            j.angle += j.spin * dt;
            if j.at.z > EYE - 1.5 {
                let z = FAR + self.random.range(0.0, 4.0);
                self.jewels[i] = self.jewel(z);
            }
        }
    }

    fn draw(&self, frame: &mut Frame) {
        let t = self.time;
        frame.camera.eye = V3::new(1.2 * (t * 0.09).sin(), 0.7 * (t * 0.13).sin(), EYE);
        frame.camera.target = V3::new(0.0, 0.0, FAR / 3.0);
        frame.camera.fov = FOV;
        frame.camera.far = EYE - FAR + 10.0;
        frame.fog = 0.03;
        frame.key.colour = [1.0, 0.88, 0.75];
        frame.fill.colour = [0.55, 0.4, 0.95];
        frame.fill.toward = V3::new(0.8, -0.2, 0.5);
        frame.ambient = [0.07, 0.07, 0.1];
        for j in &self.jewels {
            frame.add(
                j.mesh,
                place(j.at, j.axis, j.angle, j.size),
                j.colour,
                1.0,
                LOOK,
            );
        }
    }
}
