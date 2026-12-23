//! The math behind zoom, move and rotate, without a window, so that it can be
//! tested. Screen coordinates are in points from the center of the view, with
//! y pointing up.

use crate::model::Model;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

pub type Vec3 = [f64; 3];

const RADIANS_PER_POINT: f64 = PI / 400.0;
const MAGNIFICATION: (f64, f64) = (0.1, 2000.0);
/// A long part seen from its end is already much enlarged when it fits.
const MAGNIFICATION_OF_FITTED: f64 = 200.0;
const MARGIN: f64 = 1.12;
/// Looking for the surface under the pointer takes too long in larger models.
const MAX_PICK_TRIANGLES: usize = 3_000_000;

fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
/// a + b * s
fn add(a: Vec3, b: Vec3, s: f64) -> Vec3 {
    [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s]
}

/// A rotation: x y z w.
type Quaternion = [f64; 4];
fn turn(axis: Vec3, radians: f64) -> Quaternion {
    let length = dot(axis, axis).sqrt();
    let s = if length > 0.0 { (radians / 2.0).sin() / length } else { 0.0 };
    [axis[0] * s, axis[1] * s, axis[2] * s, (radians / 2.0).cos()]
}
/// First b, then a.
fn multiply(a: Quaternion, b: Quaternion) -> Quaternion {
    let r = [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ];
    let length = r.iter().map(|c| c * c).sum::<f64>().sqrt();
    r.map(|c| c / length)
}
fn rotate(q: Quaternion, v: Vec3) -> Vec3 {
    let u = [q[0], q[1], q[2]];
    let t = cross(u, v).map(|c| 2.0 * c);
    add(add(v, t, q[3]), cross(u, t), 1.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StandardView {
    Iso,
    Front,
    Back,
    Left,
    Right,
    Top,
    Bottom,
}

/// An orthographic camera.
pub struct Camera {
    orientation: Quaternion,
    target: Vec3,
    size: Vec3,
    half_height: f64,
    radius: f64,
    width: f64,
    height: f64,
    y_up: bool,
    /// Keep fitting when the view changes its size.
    fitted: bool,
    /// The user turned the horizon, so the model's up direction doesn't matter.
    rolled: bool,
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            orientation: [0.0, 0.0, 0.0, 1.0],
            target: [0.0; 3],
            size: [1.0; 3],
            half_height: 1.0,
            radius: 1.0,
            width: 1.0,
            height: 1.0,
            y_up: false,
            fitted: true,
            rolled: false,
        }
    }
}

impl Camera {
    pub fn set_model(&mut self, size: Vec3, y_up: bool) {
        self.size = size;
        self.y_up = y_up;
        self.radius = dot(size, size).sqrt() / 2.0;
        if !(self.radius > 0.0 && self.radius.is_finite()) {
            self.radius = 1.0;
        }
        self.set_standard_view(StandardView::Iso);
    }

    pub fn set_viewport(&mut self, width: f64, height: f64) {
        if !(width > 0.0 && height > 0.0 && width.is_finite() && height.is_finite()) {
            return;
        }
        // Resizing keeps the scale, unless the whole model is meant to be visible.
        self.half_height *= height / self.height;
        self.width = width;
        self.height = height;
        if self.fitted {
            self.fit();
        }
    }

    /// Also fits.
    pub fn set_standard_view(&mut self, view: StandardView) {
        // Turns from a view along -Z with Y up.
        let (yaw, pitch) = match view {
            StandardView::Iso => (FRAC_PI_4, 0.5f64.sqrt().atan()),
            StandardView::Front => (0.0, 0.0),
            StandardView::Back => (PI, 0.0),
            StandardView::Left => (-FRAC_PI_2, 0.0),
            StandardView::Right => (FRAC_PI_2, 0.0),
            StandardView::Top => (0.0, FRAC_PI_2),
            StandardView::Bottom => (0.0, -FRAC_PI_2),
        };
        self.orientation = multiply(turn([0.0, 1.0, 0.0], yaw), turn([1.0, 0.0, 0.0], -pitch));
        if !self.y_up {
            // Stand the model up: its Z becomes Y.
            self.orientation = multiply(turn([1.0, 0.0, 0.0], FRAC_PI_2), self.orientation);
        }
        self.rolled = false;
        self.fit();
    }

    pub fn fit(&mut self) {
        self.target = [0.0; 3];
        self.half_height = self.fitted_half_height();
        self.fitted = true;
    }
    fn fitted_half_height(&self) -> f64 {
        // The bounding box as seen from the current direction.
        let extent = |axis: Vec3| (0..3).map(|k| axis[k].abs() * self.size[k]).sum::<f64>();
        let half = extent(self.up()).max(extent(self.right()) * self.height / self.width) / 2.0 * MARGIN;
        half.max(self.radius * 1e-3)
    }

    /// Drags the surface with the pointer. `pivot` stays where it is on screen.
    pub fn rotate(&mut self, dx: f64, dy: f64, pivot: Vec3) {
        if !(dx.is_finite() && dy.is_finite()) {
            return;
        }
        let before = self.project(pivot);
        let mut vertical = self.up();
        if !self.rolled {
            // Turntable: the vertical axis of the model stays vertical on screen.
            let pole = if self.y_up { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
            let sign = if dot(pole, vertical) < -1e-9 { -1.0 } else { 1.0 };
            vertical = pole.map(|c| c * sign);
        }
        self.orientation = multiply(turn(vertical, -dx * RADIANS_PER_POINT), self.orientation);
        self.orientation = multiply(turn(self.right(), dy * RADIANS_PER_POINT), self.orientation);
        let after = self.project(pivot);
        self.shift(after.0 - before.0, after.1 - before.1);
        self.fitted = false;
    }

    /// Counterclockwise on screen.
    pub fn roll(&mut self, radians: f64) {
        if radians.is_finite() && radians != 0.0 {
            self.orientation = multiply(turn(self.back(), -radians), self.orientation);
            self.rolled = true;
            self.fitted = false;
        }
    }

    pub fn pan(&mut self, dx: f64, dy: f64) {
        if dx.is_finite() && dy.is_finite() {
            self.shift(-dx, -dy);
            self.clamp();
            self.fitted = false;
        }
    }

    /// A factor above 1 enlarges. The point under (x, y) stays where it is.
    pub fn zoom(&mut self, factor: f64, x: f64, y: f64) {
        if !(factor > 0.0 && factor.is_finite() && x.is_finite() && y.is_finite()) {
            return;
        }
        let now = self.magnification();
        let fitted = now * self.half_height / self.fitted_half_height();
        // Never turns the direction around, not even from outside of the limits.
        let most = MAGNIFICATION.1.max(fitted * MAGNIFICATION_OF_FITTED).max(now);
        let factor = (now * factor).clamp(MAGNIFICATION.0.min(now), most) / now;
        let keep = 1.0 - 1.0 / factor;
        self.shift(x * keep, y * keep);
        self.half_height /= factor;
        self.clamp();
        self.fitted = false;
    }

    /// Moves the camera by a distance on screen.
    fn shift(&mut self, x: f64, y: f64) {
        let s = 1.0 / self.points_per_unit();
        self.target = add(add(self.target, self.right(), x * s), self.up(), y * s);
    }

    /// The model can't get lost: a part of its surroundings stays in view.
    fn clamp(&mut self) {
        let half_width = self.half_height * self.width / self.height;
        for (axis, half) in [(self.right(), half_width), (self.up(), self.half_height)] {
            let limit = self.radius + half * 0.8;
            let t = dot(self.target, axis);
            self.target = add(self.target, axis, t.clamp(-limit, limit) - t);
        }
    }

    /// About 1 when the model fits.
    pub fn magnification(&self) -> f64 {
        self.radius * MARGIN * (self.height / self.width).max(1.0) / self.half_height
    }
    pub fn points_per_unit(&self) -> f64 {
        self.height / 2.0 / self.half_height
    }
    pub fn half_height(&self) -> f64 {
        self.half_height
    }
    pub fn radius(&self) -> f64 {
        self.radius
    }
    pub fn quaternion(&self) -> [f64; 4] {
        self.orientation
    }
    pub fn right(&self) -> Vec3 {
        rotate(self.orientation, [1.0, 0.0, 0.0])
    }
    pub fn up(&self) -> Vec3 {
        rotate(self.orientation, [0.0, 1.0, 0.0])
    }
    /// Toward the viewer.
    pub fn back(&self) -> Vec3 {
        rotate(self.orientation, [0.0, 0.0, 1.0])
    }

    /// The distance along the view direction doesn't change the picture, so it
    /// is measured from the center of the model. That gives the best depth
    /// precision, and nothing is ever clipped.
    pub fn eye(&self) -> Vec3 {
        let b = self.back();
        add(self.target, b, self.radius * 2.0 - dot(self.target, b))
    }
    pub fn near(&self) -> f64 {
        self.radius * 0.5
    }
    pub fn far(&self) -> f64 {
        self.radius * 3.5
    }

    /// Where a point of the model appears.
    pub fn project(&self, p: Vec3) -> (f64, f64) {
        let d = add(p, self.target, -1.0);
        let s = self.points_per_unit();
        (dot(d, self.right()) * s, dot(d, self.up()) * s)
    }

    /// The nearest surface under a point on screen.
    pub fn pick(&self, model: &Model, x: f64, y: f64) -> Option<Vec3> {
        let s = 1.0 / self.points_per_unit();
        let origin = add(add(self.eye(), self.right(), x * s), self.up(), y * s);
        let direction = self.back().map(|c| -c);
        let vertex = |i: u32| model.positions.get(i as usize).map(|p| p.map(f64::from));
        let mut best = f64::INFINITY;
        for t in model.indices.chunks_exact(3) {
            let (Some(a), Some(b), Some(c)) = (vertex(t[0]), vertex(t[1]), vertex(t[2])) else { continue };
            let (ab, ac, ao) = (add(b, a, -1.0), add(c, a, -1.0), add(origin, a, -1.0));
            let p = cross(direction, ac);
            let det = dot(ab, p);
            let u = dot(ao, p) / det; // NaN or infinite when seen edge-on
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let q = cross(ao, ab);
            let v = dot(direction, q) / det;
            let distance = dot(ac, q) / det;
            if v >= 0.0 && u + v <= 1.0 && distance > 0.0 && distance < best {
                best = distance;
            }
        }
        best.is_finite().then(|| add(origin, direction, best))
    }

    /// What a rotation that starts at (x, y) should turn around.
    pub fn pivot(&self, model: &Model, x: f64, y: f64) -> Vec3 {
        if self.magnification() < 1.5 || model.triangle_count() > MAX_PICK_TRIANGLES {
            return [0.0; 3];
        }
        self.pick(model, x, y).or_else(|| self.pick(model, 0.0, 0.0)).unwrap_or(self.target)
    }
}
