use crate::builder::MeshBuilder;
use crate::model::{Error, LoadOptions, Model, Result};
use crate::zip::Archive;
use crate::{amf, ffi, obj, off, ply, scan, stl, threemf, zip};
use std::path::Path;

const MAX_FILE_SIZE: u64 = 2_000_000_000;

fn extension(name: &Path) -> String {
    name.extension().unwrap_or_default().to_string_lossy().to_lowercase()
}

/// Loads any supported file.
pub fn load(path: &Path, options: &LoadOptions) -> Result<Model> {
    let failed = |e: std::io::Error| Error::Message(format!("The file can't be opened: {e}").into());
    let info = std::fs::metadata(path).map_err(failed)?;
    if !info.is_file() {
        return Err("This is not a file.".into());
    }
    if info.len() > MAX_FILE_SIZE {
        return Err("The file is too large to preview.".into());
    }
    load_bytes(std::fs::read(path).map_err(failed)?, path, options)
}

/// `path` tells the format, and where to look for an OBJ file's materials.
pub fn load_bytes(mut data: Vec<u8>, path: &Path, options: &LoadOptions) -> Result<Model> {
    options.check()?;
    let mut kind = extension(path);
    if zip::is_gzip(&data) {
        data = zip::gunzip(&data)?;
    }
    if zip::is_zip(&data) {
        let archive = Archive::open(&data)?;
        let kind_of = |name: &str| extension(Path::new(name));
        if archive.entries.iter().any(|e| kind_of(&e.name) == "model") {
            let mut mesh = MeshBuilder::new(options);
            threemf::read(&archive, &mut mesh)?;
            return mesh.finish();
        }
        let inner = archive
            .entries
            .iter()
            .position(|e| !e.name.starts_with("__MACOSX/") && matches!(&kind_of(&e.name)[..], "stp" | "step" | "amf"))
            .ok_or("The archive contains no model.")?;
        kind = kind_of(&archive.entries[inner].name);
        data = archive.read(inner)?;
    }
    if data.is_empty() {
        return Err("The file is empty.".into());
    }

    // Wrong extensions are common enough to look at the content first.
    let starts = |within: usize, text: &[u8]| scan::find(&data[..data.len().min(within)], text).is_some();
    let brep = match &kind[..] {
        _ if starts(1024, b"ISO-10303-21") => Some(ffi::BrepFormat::Step),
        "step" | "stp" | "stpz" | "p21" => Some(ffi::BrepFormat::Step),
        "iges" | "igs" => Some(ffi::BrepFormat::Iges),
        "brep" | "brp" => Some(ffi::BrepFormat::Brep),
        _ => None,
    };
    if let Some(format) = brep {
        return ffi::load_brep(&data, path, format, options);
    }
    let mut mesh = MeshBuilder::new(options);
    match &kind[..] {
        "stl" => stl::read(&data, &mut mesh)?,
        "obj" => obj::read(&data, path, &mut mesh)?,
        "ply" => ply::read(&data, &mut mesh)?,
        "off" => off::read(&data, &mut mesh)?,
        "amf" => amf::read(&data, &mut mesh)?,
        "3mf" => return Err("The 3MF file is damaged.".into()),
        _ => return Err("This file format is not supported.".into()),
    }
    drop(data);
    mesh.finish()
}
