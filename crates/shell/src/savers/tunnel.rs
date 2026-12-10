//! Light tunnel: a flight down a winding tunnel of glowing hexagonal rings that turn, each a
//! little more than the last, with motes of light drifting between them.

use super::solid::math::{V3, basis};
use super::solid::{Frame, Material, Mesh, Scene, hue};
use std::f32::consts::TAU;

/// How fast the eye flies, in units a second.
const SPEED: f32 = 5.0;
/// The distance between two rings, and how many are drawn ahead.
const SPACING: f32 = 1.6;
const AHEAD: i64 = 34;
/// The radius of a ring.
const RADIUS: f32 = 2.2;
/// The distance between two motes along the tunnel, and their radius.
const MOTE_SPACING: f32 = 0.45;
const MOTE: f32 = 0.018;
const RING: Material = Material {
    shine: 40.0,
    gloss: 0.6,
    glow: 0.7,
};
const MOTE_LOOK: Material = Material {
    shine: 10.0,
    gloss: 0.0,
    glow: 2.5,
};
const BACKGROUND: [f32; 3] = [0.0, 0.0, 0.03];

/// The middle of the tunnel `s` units along it: it winds slowly, never twice the same way.
fn centre(s: f32) -> V3 {
    V3::new(
        1.6 * (s * 0.11).sin() + 0.7 * (s * 0.23 + 1.0).sin(),
        1.1 * (s * 0.13 + 2.0).sin() + 0.5 * (s * 0.29).sin(),
        -s,
    )
}

/// A number from 0 to 1 that only `i` gives, for things placed without being kept.
fn hash(i: i64, salt: u32) -> f32 {
    let mut x = (i as u32).wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

pub struct Tunnel {
    time: f32,
}

impl Tunnel {
    pub fn new() -> Self {
        Self { time: 0.0 }
    }
}

impl Scene for Tunnel {
    fn background(&self) -> [f32; 3] {
        BACKGROUND
    }

    fn step(&mut self, dt: f32) {
        self.time += dt;
    }

    fn draw(&self, frame: &mut Frame) {
        let t = self.time;
        let here = t * SPEED;
        let roll = 0.35 * (t * 0.17).sin();
        frame.camera.eye = centre(here);
        frame.camera.target = centre(here + 5.0);
        frame.camera.up = V3::new(roll.sin(), roll.cos(), 0.0);
        frame.camera.fov = 1.0;
        frame.camera.near = 0.05;
        frame.camera.far = AHEAD as f32 * SPACING + 5.0;
        frame.fog = 0.06;
        frame.key.toward = V3::new(0.0, 0.0, 1.0);

        let first = (here / SPACING).floor() as i64;
        for k in first..first + AHEAD {
            let s = k as f32 * SPACING;
            let along = (centre(s + 0.05) - centre(s - 0.05)).normalized();
            let a = V3::Y.cross(along).normalized();
            let b = along.cross(a);
            // Every other ring turns the other way.
            let way = if k % 2 == 0 { 1.0 } else { -1.0 };
            let turn = k as f32 * 0.21 + t * 0.5 * way;
            let (sin, cos) = turn.sin_cos();
            let x = (a * cos + b * sin) * RADIUS;
            let y = (b * cos - a * sin) * RADIUS;
            let colour = hue(k as f32 * 0.031 + t * 0.015, 0.9, 0.55);
            frame.add(
                Mesh::Ring,
                basis(centre(s), x, y, along * RADIUS),
                colour,
                1.0,
                RING,
            );
        }

        let first = (here / MOTE_SPACING).floor() as i64;
        let last = ((here + AHEAD as f32 * SPACING) / MOTE_SPACING) as i64;
        for i in first..last {
            let s = i as f32 * MOTE_SPACING + hash(i, 1) * MOTE_SPACING;
            let angle = hash(i, 2) * TAU + t * 0.2;
            let out = 0.3 + 1.5 * hash(i, 3);
            let at = centre(s) + V3::new(angle.cos() * out, angle.sin() * out, 0.0);
            let r = MOTE * (0.6 + hash(i, 4));
            frame.add(
                Mesh::Sphere,
                basis(
                    at,
                    V3::new(r, 0.0, 0.0),
                    V3::new(0.0, r, 0.0),
                    V3::new(0.0, 0.0, r),
                ),
                [0.75, 0.85, 1.0],
                1.0,
                MOTE_LOOK,
            );
        }
    }
}
