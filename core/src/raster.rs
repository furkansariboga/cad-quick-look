//! Draws a still picture without a GPU: for thumbnails, and for tests.

use crate::camera::Camera;
use crate::model::Model;

/// Pixels per output pixel, in each direction.
const SCALE: usize = 2;
const MAX_SIZE: u32 = 2048;
/// The most pixels to look at. Nobody can see the difference in a model with
/// more layers than that, and the picture must not take forever.
const MAX_WORK: usize = 400_000_000;
const DEFAULT_COLOR: [u8; 3] = [168, 178, 190];

struct Canvas {
    width: usize,
    height: usize,
    color: Vec<[u8; 4]>,
    depth: Vec<f32>,
    /// The pixels that were looked at, see `MAX_WORK`.
    work: usize,
}

/// x and y in pixels, and the depth toward the viewer.
type Point = [f64; 3];

impl Canvas {
    fn triangle(&mut self, p: [Point; 3], light: [f32; 3], base: [u8; 3]) {
        let area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
        if area == 0.0 || !area.is_finite() {
            return;
        }
        // Float to integer casts saturate, so this can't leave the canvas.
        let range = |k: usize, size: usize| {
            let lo = p.iter().map(|q| q[k]).fold(f64::INFINITY, f64::min).floor() as usize;
            let hi = p.iter().map(|q| q[k]).fold(f64::NEG_INFINITY, f64::max).ceil() as usize;
            lo..hi.min(size)
        };
        let columns = range(0, self.width);
        for y in range(1, self.height) {
            if self.work > MAX_WORK {
                return;
            }
            let py = y as f64 + 0.5;
            // The part of the row that is inside of all three sides. One pixel
            // more on both ends leaves the exact decision to the test below.
            let (mut lo, mut hi) = (columns.start as f64, columns.end as f64);
            for (a, b) in [(p[1], p[2]), (p[2], p[0]), (p[0], p[1])] {
                let slope = (a[1] - b[1]) / area;
                let start = (a[0] * (b[1] - py) - b[0] * (a[1] - py)) / area; // at x = 0
                let zero = -start / slope;
                if slope > 0.0 {
                    lo = lo.max(zero - 1.5);
                } else if slope < 0.0 {
                    hi = hi.min(zero + 1.5);
                }
            }
            let row = lo as usize..(hi.ceil() as usize).min(columns.end);
            self.work += row.len() + 1;
            for x in row {
                let px = x as f64 + 0.5;
                let w0 = ((p[1][0] - px) * (p[2][1] - py) - (p[2][0] - px) * (p[1][1] - py)) / area;
                let w1 = ((p[2][0] - px) * (p[0][1] - py) - (p[0][0] - px) * (p[2][1] - py)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let z = (w0 * p[0][2] + w1 * p[1][2] + w2 * p[2][2]) as f32;
                let i = y * self.width + x;
                if z > self.depth[i] {
                    self.depth[i] = z;
                    let l = w0 as f32 * light[0] + w1 as f32 * light[1] + w2 as f32 * light[2];
                    let [r, g, b] = base.map(|c| (f32::from(c) * l) as u8);
                    self.color[i] = [r, g, b, 255];
                }
            }
        }
    }

    fn line(&mut self, a: Point, b: Point, bias: f64) {
        let steps = (b[0] - a[0]).abs().max((b[1] - a[1]).abs()).ceil().clamp(1.0, 10_000.0);
        self.work += 4 * steps as usize;
        if self.work > MAX_WORK {
            return;
        }
        for s in 0..=steps as usize {
            let t = s as f64 / steps;
            let [x, y, z] = [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t);
            for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                let (x, y) = (x + dx, y + dy);
                if x < 0.0 || y < 0.0 || x >= self.width as f64 || y >= self.height as f64 {
                    continue;
                }
                let i = y as usize * self.width + x as usize;
                if (z + bias) as f32 >= self.depth[i] {
                    self.color[i] = [40, 40, 40, 255];
                }
            }
        }
    }
}

/// Premultiplied RGBA, top row first. The size is limited to 2048 x 2048.
pub fn render(model: &Model, width: u32, height: u32) -> Vec<u8> {
    let (out_width, out_height) = (width.clamp(1, MAX_SIZE) as usize, height.clamp(1, MAX_SIZE) as usize);
    let (w, h) = (out_width * SCALE, out_height * SCALE);
    let mut canvas = Canvas { width: w, height: h, color: vec![[0; 4]; w * h], depth: vec![f32::NEG_INFINITY; w * h], work: 0 };

    let mut camera = Camera::default();
    camera.set_model(model.size, model.y_up);
    camera.set_viewport(w as f64, h as f64);
    let axes = [camera.right(), camera.up(), camera.back()];
    let turn = |v: [f32; 3]| axes.map(|a| (0..3).map(|k| a[k] * f64::from(v[k])).sum::<f64>());
    let scale = camera.points_per_unit();
    let place = |p: [f32; 3]| {
        let [x, y, z] = turn(p);
        [w as f64 / 2.0 + x * scale, h as f64 / 2.0 - y * scale, z]
    };
    let light = |n: [f32; 3]| {
        let mut n = turn(n);
        if n[2] < 0.0 {
            n = n.map(|c| -c); // both sides are lit
        }
        (0.35 + 0.65 * (-0.35 * n[0] + 0.5 * n[1] + 0.79 * n[2]).clamp(0.0, 1.0)) as f32
    };
    for g in &model.groups {
        let first = g.first_index as usize;
        for t in model.indices[first..first + g.index_count as usize].chunks_exact(3) {
            let i = [t[0] as usize, t[1] as usize, t[2] as usize];
            let own = model.colors.get(i[0]).copied().unwrap_or(DEFAULT_COLOR);
            let base = g.color.map_or(own, |c| [c.r, c.g, c.b]);
            canvas.triangle(i.map(|i| place(model.positions[i])), i.map(|i| light(model.normals[i])), base);
        }
    }
    if out_width >= 128 || model.indices.is_empty() {
        for e in &model.edges {
            canvas.line(place(e[0]), place(e[1]), camera.radius() * 0.004);
        }
    }

    let mut pixels = Vec::with_capacity(out_width * out_height * 4);
    for y in 0..out_height {
        for x in 0..out_width {
            let mut sum = [0u32; 4];
            for j in 0..SCALE * SCALE {
                let p = canvas.color[(y * SCALE + j / SCALE) * w + x * SCALE + j % SCALE];
                for k in 0..4 {
                    sum[k] += u32::from(p[k]);
                }
            }
            pixels.extend(sum.map(|s| (s / (SCALE * SCALE) as u32) as u8));
        }
    }
    pixels
}
