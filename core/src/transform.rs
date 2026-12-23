/// A 4x3 affine transform for row vectors, in the order that 3MF uses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform(pub [f64; 12]);

impl Transform {
    pub const IDENTITY: Transform = Transform([1., 0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0.]);

    pub fn apply(&self, p: [f64; 3]) -> [f64; 3] {
        let m = &self.0;
        [0, 1, 2].map(|k| p[0] * m[k] + p[1] * m[3 + k] + p[2] * m[6 + k] + m[9 + k])
    }

    /// The transform that applies this one first and then `next`.
    pub fn then(&self, next: &Transform) -> Transform {
        let (a, b) = (&self.0, &next.0);
        let mut r = [0.0; 12];
        for row in 0..4 {
            for k in 0..3 {
                let shift = if row == 3 { b[9 + k] } else { 0.0 };
                r[row * 3 + k] = shift + (0..3).map(|j| a[row * 3 + j] * b[j * 3 + k]).sum::<f64>();
            }
        }
        Transform(r)
    }

    pub fn mirrors(&self) -> bool {
        let m = &self.0;
        m[0] * (m[4] * m[8] - m[5] * m[7]) - m[1] * (m[3] * m[8] - m[5] * m[6]) + m[2] * (m[3] * m[7] - m[4] * m[6]) < 0.0
    }
}
