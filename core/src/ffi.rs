//! The border to C: the interface in `include/cad_core.h`. All `unsafe` code of the crate is here.
//!
//! Every function trusts its caller to follow the header: pointers are either
//! null or valid, and handles are not used after they were freed.

use crate::camera::{Camera, StandardView};
use crate::model::{Error, LoadOptions, Model};
use crate::{load, raster};
use std::ffi::{c_char, c_int, c_void, CStr, CString, OsStr};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

/// Runs `f`. A panic must not unwind into C.
fn guard<T>(fallback: T, f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)
}

type Cancelled = Option<extern "C" fn(*mut c_void) -> bool>;

#[repr(C)]
pub struct CGroup {
    first_index: u32,
    index_count: u32,
    has_color: bool,
    rgba: [u8; 4],
}

/// `CQLModel`
pub struct ModelHandle {
    model: Model,
    groups: Vec<CGroup>,
    unit: CString,
}

#[repr(C)]
pub struct ModelView {
    positions: *const f32,
    normals: *const f32,
    colors: *const u8,
    vertex_count: usize,
    indices: *const u32,
    index_count: usize,
    groups: *const CGroup,
    group_count: usize,
    edges: *const f32,
    edge_count: usize,
    center: [f64; 3],
    size: [f64; 3],
    unit: *const c_char,
    y_up: bool,
}

#[no_mangle]
pub unsafe extern "C" fn cql_model_load(
    path: *const c_char,
    cancelled: Cancelled,
    context: *mut c_void,
    out: *mut *mut ModelHandle,
    error: *mut c_char,
    error_size: usize,
) -> c_int {
    // SAFETY: the caller passes a C string and a place for the result.
    let path = Path::new(OsStr::from_bytes(unsafe { CStr::from_ptr(path) }.to_bytes()));
    unsafe { *out = std::ptr::null_mut() };
    let is_cancelled = || cancelled.is_some_and(|f| f(context));
    let options = LoadOptions { cancelled: &is_cancelled, ..LoadOptions::default() };
    let result = guard(Err("The file is damaged.".into()), || load(path, &options));
    match result {
        Ok(model) => {
            let groups = model
                .groups
                .iter()
                .map(|g| CGroup {
                    first_index: g.first_index,
                    index_count: g.index_count,
                    has_color: g.color.is_some(),
                    rgba: g.color.map_or([0; 4], |c| [c.r, c.g, c.b, c.a]),
                })
                .collect();
            let unit = CString::new(model.unit).unwrap_or_default();
            unsafe { *out = Box::into_raw(Box::new(ModelHandle { model, groups, unit })) };
            0
        }
        Err(e) => {
            if !error.is_null() && error_size > 0 {
                let message = e.to_string();
                let mut n = message.len().min(error_size - 1);
                while !message.is_char_boundary(n) {
                    n -= 1;
                }
                // SAFETY: n + 1 <= error_size.
                unsafe {
                    std::ptr::copy_nonoverlapping(message.as_ptr().cast(), error, n);
                    *error.add(n) = 0;
                }
            }
            if e == Error::Cancelled {
                2
            } else {
                1
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn cql_model_view(model: *const ModelHandle, view: *mut ModelView) {
    let handle = unsafe { &*model };
    let m = &handle.model;
    let result = ModelView {
        positions: m.positions.as_ptr().cast(),
        normals: m.normals.as_ptr().cast(),
        colors: if m.colors.is_empty() { std::ptr::null() } else { m.colors.as_ptr().cast() },
        vertex_count: m.positions.len(),
        indices: m.indices.as_ptr(),
        index_count: m.indices.len(),
        groups: handle.groups.as_ptr(),
        group_count: handle.groups.len(),
        edges: m.edges.as_ptr().cast(),
        edge_count: m.edges.len(),
        center: m.center,
        size: m.size,
        unit: handle.unit.as_ptr(),
        y_up: m.y_up,
    };
    unsafe { view.write(result) };
}

#[no_mangle]
pub unsafe extern "C" fn cql_model_free(model: *mut ModelHandle) {
    if !model.is_null() {
        drop(unsafe { Box::from_raw(model) });
    }
}

#[no_mangle]
pub unsafe extern "C" fn cql_model_thumbnail(model: *const ModelHandle, width: u32, height: u32, pixels: *mut u8, size: usize) -> bool {
    let model = unsafe { &(*model).model };
    let out = unsafe { std::slice::from_raw_parts_mut(pixels, size) };
    guard(false, || {
        let image = raster::render(model, width, height);
        if image.len() != out.len() {
            return false;
        }
        out.copy_from_slice(&image);
        true
    })
}

/// `CQLCamera`
pub struct CameraHandle {
    camera: Camera,
    pivot: [f64; 3],
}

#[no_mangle]
pub extern "C" fn cql_camera_new() -> *mut CameraHandle {
    Box::into_raw(Box::new(CameraHandle { camera: Camera::default(), pivot: [0.0; 3] }))
}
#[no_mangle]
pub unsafe extern "C" fn cql_camera_free(camera: *mut CameraHandle) {
    if !camera.is_null() {
        drop(unsafe { Box::from_raw(camera) });
    }
}
#[no_mangle]
pub unsafe extern "C" fn cql_camera_set_model(camera: *mut CameraHandle, model: *const ModelHandle) {
    let (c, m) = unsafe { (&mut *camera, &(*model).model) };
    c.camera.set_model(m.size, m.y_up);
    c.pivot = [0.0; 3];
}
#[no_mangle]
pub unsafe extern "C" fn cql_camera_set_viewport(camera: *mut CameraHandle, width: f64, height: f64) {
    unsafe { &mut *camera }.camera.set_viewport(width, height);
}
#[no_mangle]
pub unsafe extern "C" fn cql_camera_set_standard_view(camera: *mut CameraHandle, view: c_int) {
    let view = match view {
        1 => StandardView::Front,
        2 => StandardView::Back,
        3 => StandardView::Left,
        4 => StandardView::Right,
        5 => StandardView::Top,
        6 => StandardView::Bottom,
        _ => StandardView::Iso,
    };
    unsafe { &mut *camera }.camera.set_standard_view(view);
}
#[no_mangle]
pub unsafe extern "C" fn cql_camera_fit(camera: *mut CameraHandle) {
    unsafe { &mut *camera }.camera.fit();
}
#[no_mangle]
pub unsafe extern "C" fn cql_camera_begin_rotation(camera: *mut CameraHandle, model: *const ModelHandle, x: f64, y: f64) {
    let (c, m) = unsafe { (&mut *camera, &(*model).model) };
    c.pivot = guard([0.0; 3], || c.camera.pivot(m, x, y));
}
#[no_mangle]
pub unsafe extern "C" fn cql_camera_rotate(camera: *mut CameraHandle, dx: f64, dy: f64) {
    let c = unsafe { &mut *camera };
    c.camera.rotate(dx, dy, c.pivot);
}
#[no_mangle]
pub unsafe extern "C" fn cql_camera_roll(camera: *mut CameraHandle, radians: f64) {
    unsafe { &mut *camera }.camera.roll(radians);
}
#[no_mangle]
pub unsafe extern "C" fn cql_camera_pan(camera: *mut CameraHandle, dx: f64, dy: f64) {
    unsafe { &mut *camera }.camera.pan(dx, dy);
}
#[no_mangle]
pub unsafe extern "C" fn cql_camera_zoom(camera: *mut CameraHandle, factor: f64, x: f64, y: f64) {
    unsafe { &mut *camera }.camera.zoom(factor, x, y);
}

#[repr(C)]
pub struct CameraState {
    quaternion: [f64; 4],
    eye: [f64; 3],
    half_height: f64,
    near: f64,
    far: f64,
    radius: f64,
    magnification: f64,
}
#[no_mangle]
pub unsafe extern "C" fn cql_camera_state(camera: *const CameraHandle, state: *mut CameraState) {
    let c = &unsafe { &*camera }.camera;
    let result = CameraState {
        quaternion: c.quaternion(),
        eye: c.eye(),
        half_height: c.half_height(),
        near: c.near(),
        far: c.far(),
        radius: c.radius(),
        magnification: c.magnification(),
    };
    unsafe { state.write(result) };
}

/// Writing to a process that has ended gives an error, instead of a signal that
/// ends this one too.
pub fn ignore_closed_pipe(pipe: &impl AsRawFd) {
    const F_SETNOSIGPIPE: c_int = 73;
    extern "C" {
        fn fcntl(file: c_int, command: c_int, ...) -> c_int;
    }
    // SAFETY: the file descriptor is open, and this command takes one integer.
    unsafe { fcntl(pipe.as_raw_fd(), F_SETNOSIGPIPE, 1 as c_int) };
}

#[derive(Clone, Copy)]
struct Service {
    start: extern "C" fn(*const c_char, u64, c_int, c_int) -> *mut c_void,
    stop: extern "C" fn(*mut c_void),
    max_seconds: f64,
}
static SERVICE: OnceLock<Service> = OnceLock::new();

#[no_mangle]
pub extern "C" fn cql_use_reader(
    start: extern "C" fn(*const c_char, u64, c_int, c_int) -> *mut c_void,
    stop: extern "C" fn(*mut c_void),
    max_seconds: f64,
) {
    let _ = SERVICE.set(Service { start, stop, max_seconds });
}
pub fn has_reader_service() -> bool {
    SERVICE.get().is_some()
}
/// `None`: the core decides.
pub fn reader_time_limit() -> Option<Duration> {
    let seconds = SERVICE.get()?.max_seconds;
    Duration::try_from_secs_f64(seconds).ok().filter(|d| !d.is_zero())
}

/// Ends the reader when it is dropped.
pub struct RunningReader {
    handle: *mut c_void,
    stop: extern "C" fn(*mut c_void),
}
impl Drop for RunningReader {
    fn drop(&mut self) {
        (self.stop)(self.handle);
    }
}
pub fn start_reader(format: &CStr, max_triangles: usize, input: &impl AsRawFd, output: &impl AsRawFd) -> Option<RunningReader> {
    let service = SERVICE.get()?;
    let handle = (service.start)(format.as_ptr(), max_triangles as u64, input.as_raw_fd(), output.as_raw_fd());
    (!handle.is_null()).then_some(RunningReader { handle, stop: service.stop })
}
