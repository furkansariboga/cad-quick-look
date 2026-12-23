use crate::builder::MeshBuilder;
use crate::model::{Color, Result};
use crate::scan;

const DAMAGED: &str = "The OFF file is damaged.";

pub fn read(data: &[u8], mesh: &mut MeshBuilder) -> Result<()> {
    let mut lines = scan::lines(data)
        .map(|l| l.split(|&b| b == b'#').next().unwrap_or(l))
        .map(|l| scan::words(l).collect::<Vec<_>>())
        .filter(|l| !l.is_empty());
    let mut first = lines.next().ok_or(DAMAGED)?;
    if scan::number(first[0]).is_none() {
        // The keyword is optional. The prefixes announce colors and normals.
        let kind = first.remove(0);
        if !kind.ends_with(b"OFF") {
            return Err("This is not a valid OFF file.".into());
        }
        if kind.contains(&b'4') || kind.contains(&b'n') || first.first().is_some_and(|w| w.eq_ignore_ascii_case(b"binary")) {
            return Err("This kind of OFF file is not supported.".into());
        }
        if first.is_empty() {
            first = lines.next().ok_or(DAMAGED)?;
        }
    }
    let count = |i: usize| first.get(i).and_then(|w| scan::integer(w)).filter(|&n| n >= 0);
    let (vertices, faces) = (count(0).ok_or(DAMAGED)?, count(1).ok_or(DAMAGED)?);
    for _ in 0..vertices {
        let line = lines.next().ok_or(DAMAGED)?;
        let c = |i: usize| line.get(i).and_then(|w| scan::number(w)).ok_or(DAMAGED);
        mesh.add_vertex([c(0)?, c(1)?, c(2)?])?;
    }
    for _ in 0..faces {
        let line = lines.next().ok_or(DAMAGED)?;
        let corners = scan::integer(line[0]).and_then(|n| usize::try_from(n).ok()).ok_or(DAMAGED)?;
        let end = corners.checked_add(1).filter(|&e| e <= line.len()).ok_or(DAMAGED)?;
        let polygon: Vec<u32> = line[1..end].iter().map(|w| scan::index(scan::number(w).unwrap_or(-1.0))).collect();
        // An optional color: 3 or 4 numbers, 0-255 or 0-1.
        let c: Vec<f64> = line[end..].iter().map_while(|w| scan::number(w)).take(4).collect();
        let scale = if line[end..].iter().any(|w| w.contains(&b'.')) { 1.0 } else { 1.0 / 255.0 };
        let color = (c.len() >= 3).then(|| {
            let alpha = c.get(3).map_or(1.0, |a| a * scale);
            mesh.add_color(Color::from_unit([c[0] * scale, c[1] * scale, c[2] * scale, alpha]))
        });
        mesh.add_polygon(&polygon, color)?;
    }
    Ok(())
}
