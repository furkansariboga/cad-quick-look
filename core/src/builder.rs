//! Collects triangles from the mesh formats and turns them into a `Model`:
//! welds vertices, computes normals that are smooth across shallow angles and
//! sharp across steep ones, and extracts the sharp edges.

use crate::model::{Color, Group, LoadOptions, Model, Result};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// Faces that meet at less than 35 degrees are shaded as one surface.
const CREASE_COSINE: f32 = 0.819;
/// Beyond these sizes the refinements cost more than they add.
const MAX_SMOOTH_TRIANGLES: usize = 4_000_000;
const MAX_EDGE_TRIANGLES: usize = 1_500_000;
const MAX_VALENCE: usize = 128;
/// Each color becomes a draw call.
const MAX_COLORS: usize = 256;

const NO_COLOR: u32 = u32::MAX;

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
/// The direction and the length. Triangles can be tiny, so this uses doubles.
fn normal_of(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> ([f32; 3], f32) {
    let (u, v) = (sub(b, a).map(f64::from), sub(c, a).map(f64::from));
    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    normalize(n)
}
fn normalize(n: [f64; 3]) -> ([f32; 3], f32) {
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if length > 0.0 {
        (n.map(|c| (c / length) as f32), length as f32)
    } else {
        ([0.0; 3], length as f32)
    }
}

/// Fast hash for vertex coordinates. The table grows by itself, so a file with
/// chosen collisions could only make itself slow to open.
#[derive(Default)]
struct PointHasher(u64);
impl Hasher for PointHasher {
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u32(u32::from(b));
        }
    }
    fn write_u32(&mut self, v: u32) {
        self.0 = (self.0 ^ u64::from(v)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 ^= self.0 >> 32;
    }
    fn finish(&self) -> u64 {
        self.0.wrapping_mul(0xBF58_476D_1CE4_E5B9)
    }
}
/// For all polygons of a file. Takes a few seconds.
const MAX_CLIPPING_WORK: u64 = 1_000_000_000;

pub struct MeshBuilder<'o> {
    options: &'o LoadOptions<'o>,
    /// Keeps the precision of floats far from zero.
    origin: Option<[f64; 3]>,
    positions: Vec<[f32; 3]>,
    vertex_colors: Vec<[u8; 3]>,
    triangles: Vec<[u32; 3]>,
    /// Empty until a triangle has a color.
    triangle_colors: Vec<u32>,
    palette: Vec<Color>,
    last_color: usize,
    /// Comparisons that cutting polygons has taken.
    clipping_work: u64,
    pub unit: &'static str,
    pub y_up: bool,
}

impl<'o> MeshBuilder<'o> {
    pub fn new(options: &'o LoadOptions<'o>) -> Self {
        MeshBuilder {
            options,
            origin: None,
            positions: Vec::new(),
            vertex_colors: Vec::new(),
            triangles: Vec::new(),
            triangle_colors: Vec::new(),
            palette: Vec::new(),
            last_color: 0,
            clipping_work: 0,
            unit: "",
            y_up: false,
        }
    }
    pub fn check(&self) -> Result<()> {
        self.options.check()
    }
    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }
    pub fn triangle_count(&self) -> usize {
        self.triangles.len()
    }
    pub fn reserve(&mut self, vertices: usize, triangles: usize) {
        let most = self.options.max_triangles;
        self.positions.reserve(vertices.min(most * 3));
        self.triangles.reserve(triangles.min(most));
    }

    pub fn add_vertex(&mut self, p: [f64; 3]) -> Result<u32> {
        if self.positions.len() >= self.options.max_triangles.saturating_mul(3).min(NO_COLOR as usize - 1) {
            return Err("The model has too many vertices to preview.".into());
        }
        let origin = match self.origin {
            Some(o) => o,
            None if p.iter().all(|c| c.is_finite()) => *self.origin.insert(p),
            None => [0.0; 3],
        };
        self.positions.push([0, 1, 2].map(|k| (p[k] - origin[k]) as f32));
        Ok(self.positions.len() as u32 - 1)
    }

    /// Call it for every vertex, or not at all.
    pub fn add_vertex_color(&mut self, c: Color) {
        self.vertex_colors.push([c.r, c.g, c.b]);
    }

    pub fn add_color(&mut self, c: Color) -> u32 {
        if self.palette.get(self.last_color) != Some(&c) {
            self.last_color = self.palette.iter().position(|p| *p == c).unwrap_or_else(|| {
                if self.palette.len() < MAX_COLORS {
                    self.palette.push(c);
                    return self.palette.len() - 1;
                }
                let square = |a: u8, b: u8| (i32::from(a) - i32::from(b)).pow(2);
                let distance = |p: &Color| square(p.r, c.r) + square(p.g, c.g) + square(p.b, c.b) + square(p.a, c.a);
                (0..self.palette.len()).min_by_key(|&i| distance(&self.palette[i])).unwrap_or(0)
            });
        }
        self.last_color as u32
    }

    /// Ignores triangles that use vertices that don't exist.
    pub fn add_triangle(&mut self, corners: [u32; 3], color: Option<u32>) -> Result<()> {
        if corners.iter().any(|&i| i as usize >= self.positions.len()) {
            return Ok(());
        }
        if self.triangles.len() >= self.options.max_triangles {
            return Err("The model has too many triangles to preview.".into());
        }
        if self.triangles.len() & 0xFFFF == 0 {
            self.check()?;
        }
        if color.is_some() && self.triangle_colors.is_empty() {
            self.triangle_colors.resize(self.triangles.len(), NO_COLOR);
        }
        if color.is_some() || !self.triangle_colors.is_empty() {
            self.triangle_colors.push(color.unwrap_or(NO_COLOR));
        }
        self.triangles.push(corners);
        Ok(())
    }

    pub fn add_polygon(&mut self, polygon: &[u32], color: Option<u32>) -> Result<()> {
        let n = polygon.len();
        if n < 3 || polygon.iter().any(|&i| i as usize >= self.positions.len()) {
            return Ok(());
        }
        if n == 3 {
            return self.add_triangle([polygon[0], polygon[1], polygon[2]], color);
        }
        // Ear clipping, in the plane that the polygon faces most.
        let at = |i: u32| self.positions[i as usize].map(f64::from);
        let mut normal = [0.0; 3];
        for i in 0..n {
            let (p, q) = (at(polygon[i]), at(polygon[(i + 1) % n]));
            for k in 0..3 {
                let (u, v) = ((k + 1) % 3, (k + 2) % 3);
                normal[k] += (p[u] - q[u]) * (p[v] + q[v]);
            }
        }
        let axis = (0..3).max_by(|&a, &b| normal[a].abs().total_cmp(&normal[b].abs())).unwrap_or(2);
        let sign = if normal[axis] < 0.0 { -1.0 } else { 1.0 };
        let points: Vec<[f64; 2]> = polygon.iter().map(|&i| [at(i)[(axis + 1) % 3], at(i)[(axis + 2) % 3]]).collect();
        let area = |a: usize, b: usize, c: usize| {
            let [a, b, c] = [points[a], points[b], points[c]];
            sign * ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]))
        };
        // The corners that are left, as a ring.
        let mut next: Vec<usize> = (0..n).map(|i| (i + 1) % n).collect();
        let mut previous: Vec<usize> = (0..n).map(|i| (i + n - 1) % n).collect();
        // Only a corner that points inward can be in the way of a cut.
        let mut inward: Vec<usize> = (0..n).filter(|&i| area(previous[i], i, next[i]) <= 0.0).collect();
        let (mut left, mut at, mut failed) = (n, 0, 0);
        while left > 3 {
            let (a, b, c) = (previous[at], at, next[at]);
            // Degenerate or self-intersecting, or far too large: carry on regardless.
            let give_up = failed >= left || self.clipping_work > MAX_CLIPPING_WORK;
            if !give_up {
                self.clipping_work += inward.len() as u64 + 1;
                let blocks = |&p: &usize| {
                    ![a, b, c].iter().any(|&q| polygon[q] == polygon[p]) && area(a, b, p) >= 0.0 && area(b, c, p) >= 0.0 && area(c, a, p) >= 0.0
                };
                if area(a, b, c) <= 0.0 || inward.iter().any(blocks) {
                    failed += 1;
                    at = c;
                    if failed & 0xFF == 0 {
                        self.check()?;
                    }
                    continue;
                }
            }
            self.add_triangle([a, b, c].map(|i| polygon[i]), color)?;
            (next[a], previous[c]) = (c, a);
            left -= 1;
            failed = 0;
            if !give_up {
                // Cutting an ear can only turn its neighbors outward.
                inward.retain(|&i| i != b && ((i != a && i != c) || area(previous[i], i, next[i]) <= 0.0));
            }
            // Not the same corner again, which would make a fan of slivers.
            at = next[c];
        }
        self.add_triangle([previous[at], at, next[at]].map(|i| polygon[i]), color)
    }

    /// Gives vertices with identical coordinates (and colors) the same number.
    fn weld(&mut self) {
        type Key = ([u32; 3], [u8; 3]);
        let mut known: HashMap<Key, u32, BuildHasherDefault<PointHasher>> = HashMap::default();
        known.reserve(self.positions.len() / 4);
        let mut points = Vec::new();
        let mut colors = Vec::new();
        let mut remap = Vec::with_capacity(self.positions.len());
        for (i, p) in self.positions.iter().enumerate() {
            let color = self.vertex_colors.get(i).copied();
            let bits = p.map(|c| (c + 0.0).to_bits()); // turns -0 into +0
            remap.push(*known.entry((bits, color.unwrap_or_default())).or_insert_with(|| {
                points.push(*p);
                colors.extend(color);
                points.len() as u32 - 1
            }));
        }
        for i in self.triangles.iter_mut().flatten() {
            *i = remap[*i as usize];
        }
        self.positions = points;
        self.vertex_colors = colors;
    }

    pub fn finish(mut self) -> Result<Model> {
        self.check()?;
        if self.vertex_colors.len() != self.positions.len() {
            self.vertex_colors.clear();
        }
        self.weld();
        let points = std::mem::take(&mut self.positions);
        let point = |i: u32| points[i as usize];

        // Drop triangles that can't be drawn.
        let mut faces = Vec::with_capacity(self.triangles.len());
        let mut normals = Vec::with_capacity(self.triangles.len()); // direction and weight
        let mut face_colors: Vec<u32> = Vec::with_capacity(self.triangle_colors.len());
        for (t, &[a, b, c]) in self.triangles.iter().enumerate() {
            let n = normal_of(point(a), point(b), point(c));
            if a == b || b == c || c == a || !n.1.is_finite() {
                continue;
            }
            faces.push([a, b, c]);
            normals.push(n);
            face_colors.extend(self.triangle_colors.get(t));
        }
        self.triangles = Vec::new();
        if faces.is_empty() {
            return Err("The file has no surfaces to show.".into());
        }
        self.check()?;

        // The corners around each vertex: corners[first[v]..first[v + 1]].
        let mut first = vec![0u32; points.len() + 1];
        for &v in faces.iter().flatten() {
            first[v as usize + 1] += 1;
        }
        for v in 0..points.len() {
            first[v + 1] += first[v];
        }
        let mut next = first.clone();
        let mut corners = vec![0u32; faces.len() * 3];
        for (c, &v) in faces.iter().flatten().enumerate() {
            corners[next[v as usize] as usize] = c as u32;
            next[v as usize] += 1;
        }
        drop(next);
        let around = |v: usize| &corners[first[v] as usize..first[v + 1] as usize];

        let mut model = Model { unit: self.unit, y_up: self.y_up, ..Model::default() };
        let smooth = faces.len() <= MAX_SMOOTH_TRIANGLES;
        let mut corner_vertex = vec![0u32; corners.len()];
        let mut emitted: Vec<u32> = Vec::new();
        for v in 0..points.len() {
            if v & 0xFFFF == 0 {
                self.check()?;
            }
            let ring = around(v);
            emitted.clear();
            for &corner in ring {
                let own = normals[corner as usize / 3].0;
                let mut n = own;
                if smooth && ring.len() <= MAX_VALENCE {
                    let mut sum = [0f64; 3];
                    for &other in ring {
                        let (o, weight) = normals[other as usize / 3];
                        if dot(own, o) >= CREASE_COSINE {
                            for k in 0..3 {
                                sum[k] += f64::from(o[k]) * f64::from(weight);
                            }
                        }
                    }
                    if sum != [0.0; 3] {
                        n = normalize(sum).0;
                    }
                }
                let same = |&&e: &&u32| {
                    let m: [f32; 3] = model.normals[e as usize];
                    (0..3).map(|k| (m[k] - n[k]).abs()).sum::<f32>() < 1e-3
                };
                corner_vertex[corner as usize] = match emitted.iter().rev().take(16).find(same) {
                    Some(&e) => e,
                    None => {
                        let e = model.positions.len() as u32;
                        emitted.push(e);
                        model.positions.push(points[v]);
                        model.normals.push(n);
                        model.colors.extend(self.vertex_colors.get(v));
                        e
                    }
                };
            }
        }

        // Draw triangles of the same color together.
        model.indices.reserve(faces.len() * 3);
        if face_colors.is_empty() {
            model.indices = corner_vertex;
            model.groups.push(Group { color: None, first_index: 0, index_count: model.indices.len() as u32 });
        } else {
            let mut order: Vec<u32> = (0..faces.len() as u32).collect();
            order.sort_by_key(|&t| face_colors[t as usize]);
            for run in order.chunk_by(|&a, &b| face_colors[a as usize] == face_colors[b as usize]) {
                let color = self.palette.get(face_colors[run[0] as usize] as usize).copied();
                model.groups.push(Group { color, first_index: model.indices.len() as u32, index_count: run.len() as u32 * 3 });
                for &t in run {
                    let c = t as usize * 3;
                    model.indices.extend_from_slice(&corner_vertex[c..c + 3]);
                }
            }
        }

        if faces.len() <= MAX_EDGE_TRIANGLES {
            // More than this is a rough scan, not a part with edges.
            let limit = faces.len() / 2 + 100;
            for v in 0..points.len() {
                if v & 0xFFF == 0 {
                    self.check()?;
                }
                let ring = around(v);
                if ring.len() > MAX_VALENCE * 8 {
                    continue;
                }
                for (i, &corner) in ring.iter().enumerate() {
                    let (face, side) = (corner as usize / 3, corner as usize % 3);
                    for w in [faces[face][(side + 1) % 3], faces[face][(side + 2) % 3]] {
                        if (w as usize) < v {
                            continue; // the other end reports this edge
                        }
                        // Report it once, from the first face around v that has it.
                        let sharing = |&(j, &c): &(usize, &u32)| j != i && faces[c as usize / 3].contains(&w);
                        let mut others = ring.iter().enumerate().filter(sharing).peekable();
                        if others.peek().is_some_and(|&(j, _)| j < i) {
                            continue;
                        }
                        let open = others.peek().is_none();
                        let own = normals[face].0;
                        let sharp = others.any(|(_, &c)| {
                            let o = normals[c as usize / 3].0;
                            // A triangle without area has no direction.
                            own != [0.0; 3] && o != [0.0; 3] && dot(own, o) < CREASE_COSINE
                        });
                        if open || sharp {
                            model.edges.push([points[v], points[w as usize]]);
                        }
                    }
                }
                if model.edges.len() > limit {
                    model.edges = Vec::new();
                    break;
                }
            }
        }
        model.recenter(self.origin.unwrap_or_default());
        Ok(model)
    }
}
