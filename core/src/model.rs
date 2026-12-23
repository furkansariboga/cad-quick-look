use std::borrow::Cow;
use std::fmt;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Cancelled,
    /// A sentence for the user.
    Message(Cow<'static, str>),
}
pub type Result<T> = std::result::Result<T, Error>;

impl From<&'static str> for Error {
    fn from(s: &'static str) -> Self {
        Error::Message(Cow::Borrowed(s))
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Cancelled => f.write_str("Cancelled"),
            Error::Message(m) => f.write_str(m),
        }
    }
}
impl std::error::Error for Error {}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}
impl Color {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Color { r, g, b, a }
    }
    /// From channels between 0 and 1.
    pub(crate) fn from_unit(c: [f64; 4]) -> Self {
        // The cast saturates, and turns NaN into 0.
        let [r, g, b, a] = c.map(|v| (v * 255.0 + 0.5) as u8);
        Color { r, g, b, a }
    }
}

/// A run of triangles that share one color.
#[derive(Clone, Copy, Debug)]
pub struct Group {
    /// `None`: the viewer's default material.
    pub color: Option<Color>,
    pub first_index: u32,
    pub index_count: u32,
}

/// A triangulated model that is ready to draw.
#[derive(Default, Debug)]
pub struct Model {
    /// Relative to `center`.
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// sRGB. Empty unless the file has a color per vertex.
    pub colors: Vec<[u8; 3]>,
    /// Three per triangle.
    pub indices: Vec<u32>,
    /// Together they cover `indices`.
    pub groups: Vec<Group>,
    /// Two points per line segment.
    pub edges: Vec<[[f32; 3]; 2]>,
    /// The middle of the bounding box, in the coordinates of the file.
    pub center: [f64; 3],
    pub size: [f64; 3],
    /// Empty when the format has no unit.
    pub unit: &'static str,
    /// The convention of the format: Y is up instead of Z.
    pub y_up: bool,
}

impl Model {
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Moves the bounding box to zero and fills in `center` and `size`.
    /// `origin` is where the coordinates are measured from.
    pub(crate) fn recenter(&mut self, origin: [f64; 3]) {
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        let mut include = |p: &[f32; 3]| {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        };
        if self.positions.is_empty() {
            self.edges.iter().flatten().for_each(&mut include); // a wireframe
        } else {
            self.positions.iter().for_each(&mut include);
        }
        let mut middle = [0f32; 3];
        for k in 0..3 {
            middle[k] = ((f64::from(lo[k]) + f64::from(hi[k])) / 2.0) as f32;
            self.center[k] = origin[k] + f64::from(middle[k]);
            self.size[k] = f64::from(hi[k]) - f64::from(lo[k]);
        }
        for p in self.positions.iter_mut().chain(self.edges.iter_mut().flatten()) {
            for k in 0..3 {
                p[k] -= middle[k];
            }
        }
    }
}

pub struct LoadOptions<'a> {
    pub cancelled: &'a dyn Fn() -> bool,
    pub max_triangles: usize,
}
impl Default for LoadOptions<'_> {
    fn default() -> Self {
        LoadOptions { cancelled: &|| false, max_triangles: 20_000_000 }
    }
}
impl LoadOptions<'_> {
    pub(crate) fn check(&self) -> Result<()> {
        if (self.cancelled)() {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    }
}
