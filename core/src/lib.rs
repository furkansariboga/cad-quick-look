//! The part of CAD Quick Look that reads untrusted files and does the math.
//! `unsafe` is allowed only in `ffi`, at the border to C.
#![deny(unsafe_code)]
#![allow(clippy::needless_range_loop)] // indices read better in math

mod amf;
mod brep;
mod builder;
pub mod camera;
#[allow(unsafe_code)]
mod ffi;
mod load;
mod model;
mod obj;
mod off;
mod ply;
pub mod raster;
mod scan;
mod stl;
mod threemf;
mod transform;
mod xml;
mod zip;

pub use load::{load, load_bytes};
pub use model::{Color, Error, Group, LoadOptions, Model, Result};
