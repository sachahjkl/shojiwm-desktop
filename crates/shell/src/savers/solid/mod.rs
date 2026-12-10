//! The solid savers: 3D scenes of lit meshes that one painter draws on the GPU, in a
//! `gpu_canvas`. A scene only says where things are; the painter does the rest. See "The solid
//! savers draw on the GPU" in `src/md/features/screen-savers.md`.

pub mod math;
mod mesh;
mod painter;

use super::{Options, steps};
use anti_webui::gpu::gpu_canvas;
use anti_webui::prelude::*;
use math::{Mat4, V3};
use painter::Painter;
use std::cell::RefCell;
use std::rc::Rc;

/// A 3D screen saver: it moves on by fixed steps and says, after each, what is where.
pub trait Scene {
    /// The time between two steps, in seconds.
    fn step_time(&self) -> f32 {
        super::STEP
    }
    /// What is behind everything, in sRGB: far things sink into it.
    fn background(&self) -> [f32; 3];
    /// Moves on by `dt` seconds, always `step_time()`.
    fn step(&mut self, dt: f32);
    /// Places the eye and the solids.
    fn draw(&self, frame: &mut Frame);
}

/// Makes a scene for a box of a width over a height.
pub type Make = fn(f32, &Options) -> Box<dyn Scene>;

/// The meshes a scene can place, each around its own origin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mesh {
    /// Radius 1, smooth.
    Sphere,
    /// Radius 1, from y = 0 to y = 1, open at both ends.
    Tube,
    /// A thin hexagonal band of radius 1 around the z axis.
    Ring,
    /// The polyhedra, with flat faces, their corners 1 from the origin (the gem's top too).
    Icosahedron,
    Octahedron,
    Cube,
    Tetrahedron,
    Gem,
}

impl Mesh {
    pub const ALL: [Mesh; 8] = [
        Mesh::Sphere,
        Mesh::Tube,
        Mesh::Ring,
        Mesh::Icosahedron,
        Mesh::Octahedron,
        Mesh::Cube,
        Mesh::Tetrahedron,
        Mesh::Gem,
    ];
}

/// How a surface takes the light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    /// How tight the highlight is: 10 is satin, 100 is polished.
    pub shine: f32,
    /// How bright the highlight is.
    pub gloss: f32,
    /// How much of its colour it gives off by itself, unlit.
    pub glow: f32,
}

/// A light far away, as the direction toward it and its colour as light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub toward: V3,
    pub colour: [f32; 3],
}

/// Where the eye is and what it looks at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub eye: V3,
    pub target: V3,
    pub up: V3,
    /// How high the view is, in radians.
    pub fov: f32,
    /// The nearest and the farthest distance drawn.
    pub near: f32,
    pub far: f32,
}

/// What the painter draws with one mesh: a model matrix, the colour as light with how much of it
/// shows (1 drawn, 0 sunk into the fog), and the material. As the shader reads it.
pub const INSTANCE_FLOATS: usize = 24;

/// What a scene shows at one step.
pub struct Frame {
    pub camera: Camera,
    pub key: Light,
    pub fill: Light,
    /// The light that reaches every surface, as light.
    pub ambient: [f32; 3],
    /// How thick the fog is, per unit of distance: at `1 / fog`, a solid keeps a third of itself.
    pub fog: f32,
    /// The background, in sRGB, which is also the fog's colour.
    pub background: [f32; 3],
    /// The instances of each mesh, in the order of `Mesh::ALL`.
    instances: [Vec<f32>; Mesh::ALL.len()],
}

impl Frame {
    fn new(background: [f32; 3]) -> Self {
        Self {
            camera: Camera {
                eye: V3::new(0.0, 0.0, 10.0),
                target: V3::ZERO,
                up: V3::Y,
                fov: 0.8,
                near: 0.1,
                far: 200.0,
            },
            key: Light {
                toward: V3::new(-0.5, 0.8, 0.6).normalized(),
                colour: [1.0, 0.96, 0.9],
            },
            fill: Light {
                toward: V3::new(0.7, -0.3, 0.4).normalized(),
                colour: [0.25, 0.3, 0.45],
            },
            ambient: [0.08, 0.08, 0.1],
            fog: 0.0,
            background,
            instances: Default::default(),
        }
    }

    /// One `mesh` moved by `model`, in the sRGB colour `colour`, `shown` from 0 to 1.
    pub fn add(
        &mut self,
        mesh: Mesh,
        model: Mat4,
        colour: [f32; 3],
        shown: f32,
        material: Material,
    ) {
        let [r, g, b] = math::linear(colour);
        let out = &mut self.instances[mesh as usize];
        out.extend(model);
        out.extend([r, g, b, shown.clamp(0.0, 1.0)]);
        out.extend([material.shine, material.gloss, material.glow, 0.0]);
    }

    /// How many instances it holds.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.instances.iter().map(|v| v.len()).sum::<usize>() / INSTANCE_FLOATS
    }

    pub fn instances(&self, mesh: Mesh) -> &[f32] {
        &self.instances[mesh as usize]
    }
}

/// An sRGB colour from hue, saturation and lightness, each from 0 to 1. The hue wraps.
pub fn hue(hue: f32, saturation: f32, lightness: f32) -> [f32; 3] {
    let c = super::hsla(hue, saturation, lightness, 1.0);
    [c.r, c.g, c.b]
}

/// One step's frame, told apart from the last by its number alone: comparing frames would cost
/// as much as drawing them.
#[derive(Clone)]
pub struct Shot {
    serial: u64,
    frame: Rc<Frame>,
}

impl PartialEq for Shot {
    fn eq(&self, other: &Self) -> bool {
        self.serial == other.serial
    }
}

fn shoot(scene: &dyn Scene, serial: u64) -> Shot {
    let mut frame = Frame::new(scene.background());
    scene.draw(&mut frame);
    Shot {
        serial,
        frame: Rc::new(frame),
    }
}

/// The scene running in a box `width` by `height`, drawn on the GPU.
pub fn view(make: Make, width: f32, height: f32, options: &Options) -> Div {
    let scene = make(width / height.max(1.0), options);
    let [r, g, b] = scene.background();
    let step = scene.step_time();
    let scene = Rc::new(RefCell::new(scene));
    let shot = signal(shoot(&**scene.borrow(), 0));
    steps(step, move |serial| {
        let mut s = scene.borrow_mut();
        s.step(step);
        // Only the last of the steps run to catch up is drawn.
        if let Some(serial) = serial {
            shot.set(shoot(&**s, serial));
        }
    });
    div()
        .w(width)
        .h(height)
        .overflow_clip()
        .bg(Color::new(r, g, b, 1.0))
        .child(gpu_canvas::<Painter>(move || shot.get()).w(width).h(height))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each solid saver runs two minutes of steps on a wide and a tall box: it always shows
    /// something, places nothing at an unknown place, and keeps to a few thousand instances.
    #[test]
    fn every_scene_shows_something_and_stays_small() {
        let options = Options {
            bubbles: 12,
            star_speed: 2,
        };
        for kind in super::super::KINDS {
            let Some(super::super::Make::Solid(make)) = kind.make else {
                continue;
            };
            for aspect in [16.0 / 9.0, 0.6] {
                let mut scene = make(aspect, &options);
                let dt = scene.step_time();
                for step in 0..(120.0 / dt) as usize {
                    scene.step(dt);
                    if step % 30 != 0 {
                        continue;
                    }
                    let mut frame = Frame::new(scene.background());
                    scene.draw(&mut frame);
                    assert!(frame.len() > 0, "{} shows nothing at {step}", kind.id);
                    assert!(frame.len() < 4000, "{}: {}", kind.id, frame.len());
                    for mesh in Mesh::ALL {
                        assert!(
                            frame.instances(mesh).iter().all(|v| v.is_finite()),
                            "{}",
                            kind.id
                        );
                    }
                    let c = frame.camera;
                    assert!((c.target - c.eye).length() > 1e-3, "{}", kind.id);
                }
            }
        }
    }
}
