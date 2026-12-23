use crate::builder::MeshBuilder;
use crate::model::{Color, Result};
use crate::scan;

fn f32_at(b: &[u8], at: usize) -> f64 {
    f64::from(f32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]))
}

/// Two conventions store a color in the two spare bytes of each triangle.
fn color(bits: u16, red_first: bool) -> Color {
    let five = |shift: u16| ((bits >> shift & 31) * 255 / 31) as u8;
    if red_first {
        Color::new(five(0), five(5), five(10), 255)
    } else {
        Color::new(five(10), five(5), five(0), 255)
    }
}

fn read_binary(header: &[u8], body: &[u8], mesh: &mut MeshBuilder) -> Result<()> {
    // Materialise: a default color in the header; bit 15 means "use the default".
    let default = scan::find(header, b"COLOR=")
        .and_then(|i| header.get(i + 6..i + 9))
        .map(|c| Color::new(c[0], c[1], c[2], 255));
    let base = default.map(|c| mesh.add_color(c));
    mesh.reserve(body.len() / 50 * 3, body.len() / 50);
    for t in body.chunks_exact(50) {
        let mut v = [0; 3];
        for (k, v) in v.iter_mut().enumerate() {
            let at = 12 + k * 12;
            *v = mesh.add_vertex([f32_at(t, at), f32_at(t, at + 4), f32_at(t, at + 8)])?;
        }
        let bits = u16::from_le_bytes([t[48], t[49]]);
        let marked = bits & 0x8000 != 0;
        let c = if default.is_some() != marked { Some(mesh.add_color(color(bits, default.is_some()))) } else { base };
        mesh.add_triangle(v, c)?;
    }
    Ok(())
}

fn read_ascii(data: &[u8], mesh: &mut MeshBuilder) -> Result<()> {
    let mut polygon = Vec::new();
    for line in scan::lines(data) {
        let mut words = scan::words(line);
        while let Some(word) = words.next() {
            if word.eq_ignore_ascii_case(b"vertex") {
                let mut p = [0.0; 3];
                let mut ok = true;
                for c in &mut p {
                    match words.next().and_then(scan::number) {
                        Some(v) => *c = v,
                        None => ok = false,
                    }
                }
                if ok {
                    polygon.push(mesh.add_vertex(p)?);
                }
            } else if word.eq_ignore_ascii_case(b"endloop") || word.eq_ignore_ascii_case(b"endfacet") {
                mesh.add_polygon(&polygon, None)?;
                polygon.clear();
            } else if word.eq_ignore_ascii_case(b"solid") || word.eq_ignore_ascii_case(b"endsolid") {
                break; // the name can be anything
            }
        }
    }
    Ok(())
}

pub fn read(data: &[u8], mesh: &mut MeshBuilder) -> Result<()> {
    if let Some((header, body)) = data.split_at_checked(84) {
        let declared = u64::from(u32::from_le_bytes([header[80], header[81], header[82], header[83]]));
        // Many binary files start with "solid" too, so the exact size decides first.
        if declared > 0 && body.len() as u64 == declared * 50 {
            return read_binary(&header[..80], body, mesh);
        }
    }
    let head = &data[..data.len().min(4096)];
    let start = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head).trim_ascii_start();
    if start.len() >= 5 && start[..5].eq_ignore_ascii_case(b"solid") && !head.contains(&0) {
        return read_ascii(data, mesh);
    }
    let Some((header, body)) = data.split_at_checked(84).filter(|(_, b)| b.len() >= 50) else {
        return Err("This is not a valid STL file.".into());
    };
    // Truncated files, or files with extra bytes at the end: show what is there.
    let declared = u32::from_le_bytes([header[80], header[81], header[82], header[83]]) as usize;
    let present = body.len() / 50;
    let count = if declared == 0 { present } else { present.min(declared) };
    read_binary(&header[..80], &body[..count * 50], mesh)
}
