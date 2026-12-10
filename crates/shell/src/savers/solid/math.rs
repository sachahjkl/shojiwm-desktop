//! The little linear algebra the solid savers need: points and directions, and 4×4 matrices by
//! columns, as WGSL has them.

use std::ops::{Add, AddAssign, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl V3 {
    pub const ZERO: V3 = V3::new(0.0, 0.0, 0.0);
    pub const Y: V3 = V3::new(0.0, 1.0, 0.0);
    pub const Z: V3 = V3::new(0.0, 0.0, 1.0);

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn dot(self, o: V3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    pub fn cross(self, o: V3) -> V3 {
        V3::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }

    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    /// The same direction, 1 long; the zero vector stays zero.
    pub fn normalized(self) -> V3 {
        let l = self.length();
        if l > 1e-12 { self * (1.0 / l) } else { self }
    }

    pub fn lerp(self, o: V3, t: f32) -> V3 {
        self + (o - self) * t
    }

    /// Two directions at right angles to this one and to each other, both 1 long.
    pub fn perpendiculars(self) -> (V3, V3) {
        let axis = self.normalized();
        // Any direction not along the axis gives the first perpendicular.
        let other = if axis.y.abs() < 0.9 {
            V3::Y
        } else {
            V3::new(1.0, 0.0, 0.0)
        };
        let a = axis.cross(other).normalized();
        (a, axis.cross(a))
    }
}

impl Add for V3 {
    type Output = V3;
    fn add(self, o: V3) -> V3 {
        V3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl AddAssign for V3 {
    fn add_assign(&mut self, o: V3) {
        *self = *self + o;
    }
}

impl Sub for V3 {
    type Output = V3;
    fn sub(self, o: V3) -> V3 {
        V3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl Mul<f32> for V3 {
    type Output = V3;
    fn mul(self, s: f32) -> V3 {
        V3::new(self.x * s, self.y * s, self.z * s)
    }
}

impl Neg for V3 {
    type Output = V3;
    fn neg(self) -> V3 {
        V3::new(-self.x, -self.y, -self.z)
    }
}

/// A 4×4 matrix by columns.
pub type Mat4 = [f32; 16];

pub fn mul(a: &Mat4, b: &Mat4) -> Mat4 {
    std::array::from_fn(|i| {
        let (c, r) = (i / 4, i % 4);
        (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum()
    })
}

/// What the eye sees, `fov_y` radians high, onto wgpu's depth from 0 (near) to 1 (far).
pub fn perspective(fov_y: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
    let f = 1.0 / (fov_y / 2.0).tan();
    let d = far / (near - far);
    [
        f / aspect.max(1e-3),
        0.0,
        0.0,
        0.0,
        0.0,
        f,
        0.0,
        0.0,
        0.0,
        0.0,
        d,
        -1.0,
        0.0,
        0.0,
        near * d,
        0.0,
    ]
}

/// The view from `eye` toward `target`, `up` above: the eye looks down its own -z.
pub fn look_at(eye: V3, target: V3, up: V3) -> Mat4 {
    let f = (target - eye).normalized();
    let s = f.cross(up).normalized();
    let u = s.cross(f);
    [
        s.x,
        u.x,
        -f.x,
        0.0,
        s.y,
        u.y,
        -f.y,
        0.0,
        s.z,
        u.z,
        -f.z,
        0.0,
        -s.dot(eye),
        -u.dot(eye),
        f.dot(eye),
        1.0,
    ]
}

/// The matrix that takes the unit axes to `x`, `y` and `z`, and the origin to `origin`.
pub fn basis(origin: V3, x: V3, y: V3, z: V3) -> Mat4 {
    [
        x.x, x.y, x.z, 0.0, y.x, y.y, y.z, 0.0, z.x, z.y, z.z, 0.0, origin.x, origin.y, origin.z,
        1.0,
    ]
}

/// A turn of `angle` radians about `axis`, then a uniform `scale`, then a move to `origin`.
pub fn place(origin: V3, axis: V3, angle: f32, scale: f32) -> Mat4 {
    let a = axis.normalized();
    let (s, c) = angle.sin_cos();
    let t = 1.0 - c;
    // The columns of the rotation (Rodrigues' formula).
    let x = V3::new(
        c + t * a.x * a.x,
        t * a.x * a.y + s * a.z,
        t * a.x * a.z - s * a.y,
    );
    let y = V3::new(
        t * a.x * a.y - s * a.z,
        c + t * a.y * a.y,
        t * a.y * a.z + s * a.x,
    );
    let z = V3::new(
        t * a.x * a.z + s * a.y,
        t * a.y * a.z - s * a.x,
        c + t * a.z * a.z,
    );
    basis(origin, x * scale, y * scale, z * scale)
}

/// Where the matrix takes the point `p`.
#[cfg(test)]
pub fn apply(m: &Mat4, p: V3) -> [f32; 4] {
    std::array::from_fn(|r| m[r] * p.x + m[4 + r] * p.y + m[8 + r] * p.z + m[12 + r])
}

/// An sRGB colour as light, for the shader to light.
pub fn linear(srgb: [f32; 3]) -> [f32; 3] {
    srgb.map(|c| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    /// The target is straight ahead of the eye, in the middle of the picture, between the depths.
    #[test]
    fn what_the_eye_looks_at_is_in_the_middle() {
        let eye = V3::new(3.0, 2.0, 9.0);
        let target = V3::new(-1.0, 0.5, -2.0);
        let m = mul(
            &perspective(0.8, 1.6, 0.1, 100.0),
            &look_at(eye, target, V3::Y),
        );
        let [x, y, z, w] = apply(&m, target);
        assert!(close(x / w, 0.0) && close(y / w, 0.0), "{x} {y} {w}");
        assert!(z / w > 0.0 && z / w < 1.0);
        // Something above the target shows higher up.
        let [_, y, _, w] = apply(&m, target + V3::Y);
        assert!(y / w > 0.0);
    }

    #[test]
    fn a_placed_turn_keeps_lengths_and_turns_the_right_way() {
        let m = place(
            V3::new(1.0, 2.0, 3.0),
            V3::Z,
            std::f32::consts::FRAC_PI_2,
            2.0,
        );
        let [x, y, z, _] = apply(&m, V3::new(1.0, 0.0, 0.0));
        assert!(
            close(x, 1.0) && close(y, 4.0) && close(z, 3.0),
            "{x} {y} {z}"
        );
        let (a, b) = V3::new(0.3, 0.9, -0.2).perpendiculars();
        assert!(close(a.length(), 1.0) && close(b.length(), 1.0) && close(a.dot(b), 0.0));
        assert!(close(a.dot(V3::new(0.3, 0.9, -0.2)), 0.0));
    }
}
