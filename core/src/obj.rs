use crate::builder::MeshBuilder;
use crate::model::{Color, Result};
use crate::scan;
use std::collections::HashMap;
use std::path::Path;

type Materials = HashMap<Vec<u8>, Color>;

fn numbers<'a>(words: impl Iterator<Item = &'a [u8]>) -> Vec<f64> {
    words.map_while(scan::number).take(7).collect()
}
fn rest<'a>(words: impl Iterator<Item = &'a [u8]>) -> Vec<u8> {
    words.collect::<Vec<_>>().join(&b' ')
}

/// Colors only. The sandbox usually hides the material file, which is fine.
fn read_materials(model: &Path, name: &str, materials: &mut Materials) {
    let name = name.trim_start_matches("./");
    // Never leave the directory of the model.
    if name.is_empty() || name == ".." || name.contains(['/', '\\']) {
        return;
    }
    let path = model.with_file_name(name);
    if !std::fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() < 20_000_000) {
        return;
    }
    let Ok(data) = std::fs::read(path) else { return };
    let mut current = Vec::new();
    for line in scan::lines(&data) {
        let mut words = scan::words(line);
        let Some(word) = words.next() else { continue };
        if word == b"newmtl" {
            current = rest(words);
            materials.insert(current.clone(), Color::new(200, 200, 200, 255));
        } else if let Some(c) = materials.get_mut(&current) {
            let n = numbers(words);
            match (word, &n[..]) {
                (b"Kd", [r, g, b, ..]) => *c = Color { a: c.a, ..Color::from_unit([*r, *g, *b, 1.0]) },
                (b"d", [d, ..]) => c.a = Color::from_unit([0., 0., 0., *d]).a,
                (b"Tr", [t, ..]) => c.a = Color::from_unit([0., 0., 0., 1.0 - t]).a,
                _ => {}
            }
        }
    }
}

pub fn read(data: &[u8], path: &Path, mesh: &mut MeshBuilder) -> Result<()> {
    mesh.y_up = true;
    let mut materials = Materials::new();
    let mut color = None;
    let mut polygon = Vec::new();
    let mut continued = false; // the last line ended with a backslash
    for (n, line) in scan::lines(data).enumerate() {
        if n & 0xFFFF == 0 {
            mesh.check()?;
        }
        let mut words = scan::words(line).peekable();
        let is_face = continued || words.peek() == Some(&&b"f"[..]);
        if is_face {
            if !continued {
                words.next();
            }
            continued = false;
            for w in words {
                // The backslash can follow the last number without a space.
                let number = w.strip_suffix(b"\\");
                continued = number.is_some();
                let w = number.unwrap_or(w);
                if w.is_empty() {
                    break;
                }
                // Texture and normal numbers follow after a slash.
                let digits = w.split(|&b| b == b'/').next().unwrap_or(w);
                let count = mesh.vertex_count() as i64;
                polygon.push(match scan::integer(digits) {
                    Some(i) if i > 0 && i <= count => (i - 1) as u32,
                    Some(i) if i < 0 && i >= -count => (count + i) as u32,
                    _ => u32::MAX,
                });
                if continued {
                    break;
                }
            }
            if !continued {
                mesh.add_polygon(&polygon, color)?;
                polygon.clear();
            }
            continue;
        }
        match words.next() {
            Some(b"v") => {
                let v = numbers(words);
                // Keep the numbering intact, even if the line is damaged.
                let at = |i: usize| v.get(i).copied().unwrap_or(0.0);
                mesh.add_vertex([at(0), at(1), at(2)])?;
                if let [.., r, g, b] = v[..] {
                    if v.len() >= 6 {
                        mesh.add_vertex_color(Color::from_unit([r, g, b, 1.0]));
                    }
                }
            }
            Some(b"mtllib") => read_materials(path, &scan::text(&rest(words)), &mut materials),
            Some(b"usemtl") => color = materials.get(&rest(words)).map(|&c| mesh.add_color(c)),
            _ => {}
        }
    }
    Ok(())
}
