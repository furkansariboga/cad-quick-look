use crate::builder::MeshBuilder;
use crate::model::{Color, Result};
use crate::scan;

const BAD_HEADER: &str = "The PLY header is damaged.";
const TRUNCATED: &str = "The PLY file is truncated.";

#[derive(Clone, Copy, PartialEq)]
enum Type {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
}
impl Type {
    fn named(word: Option<&[u8]>) -> Result<Type> {
        Ok(match word.ok_or(BAD_HEADER)? {
            b"char" | b"int8" => Type::I8,
            b"uchar" | b"uint8" => Type::U8,
            b"short" | b"int16" => Type::I16,
            b"ushort" | b"uint16" => Type::U16,
            b"int" | b"int32" => Type::I32,
            b"uint" | b"uint32" => Type::U32,
            b"float" | b"float32" => Type::F32,
            b"double" | b"float64" => Type::F64,
            _ => return Err(BAD_HEADER.into()),
        })
    }
    /// The value that means "full intensity" in a color channel.
    fn full(self) -> f64 {
        match self {
            Type::U8 => 255.0,
            Type::U16 => 65535.0,
            _ => 1.0,
        }
    }
}

struct Property {
    name: Vec<u8>,
    kind: Type,
    /// Only for lists.
    count: Option<Type>,
}
struct Element {
    name: Vec<u8>,
    count: u64,
    properties: Vec<Property>,
}

#[derive(Clone, Copy, PartialEq)]
enum Encoding {
    Ascii,
    Little,
    Big,
}

/// Reads one value after the other, whatever the encoding is.
struct Values<'a> {
    rest: &'a [u8],
    encoding: Encoding,
}
impl Values<'_> {
    fn bytes<const N: usize>(&mut self) -> Result<[u8; N]> {
        let (head, tail) = self.rest.split_first_chunk::<N>().ok_or(TRUNCATED)?;
        self.rest = tail;
        let mut b = *head;
        if self.encoding == Encoding::Big {
            b.reverse();
        }
        Ok(b)
    }
    fn next(&mut self, kind: Type) -> Result<f64> {
        if self.encoding == Encoding::Ascii {
            let start = self.rest.trim_ascii_start();
            let end = start.iter().position(u8::is_ascii_whitespace).unwrap_or(start.len());
            if end == 0 {
                return Err(TRUNCATED.into());
            }
            self.rest = &start[end..];
            return Ok(scan::number(&start[..end]).unwrap_or(f64::NAN));
        }
        Ok(match kind {
            Type::I8 => i8::from_le_bytes(self.bytes()?).into(),
            Type::U8 => u8::from_le_bytes(self.bytes()?).into(),
            Type::I16 => i16::from_le_bytes(self.bytes()?).into(),
            Type::U16 => u16::from_le_bytes(self.bytes()?).into(),
            Type::I32 => i32::from_le_bytes(self.bytes()?).into(),
            Type::U32 => u32::from_le_bytes(self.bytes()?).into(),
            Type::F32 => f32::from_le_bytes(self.bytes()?).into(),
            Type::F64 => f64::from_le_bytes(self.bytes()?),
        })
    }
}

fn header(data: &[u8]) -> Result<(Encoding, Vec<Element>, &[u8])> {
    let mut encoding = Encoding::Ascii;
    let mut elements: Vec<Element> = Vec::new();
    let mut rest = data;
    loop {
        let end = rest.iter().position(|&b| b == b'\n' || b == b'\r').ok_or(BAD_HEADER)?;
        let mut words = scan::words(&rest[..end]);
        // Exactly one line ending: binary data can start with any byte.
        rest = &rest[end + if rest[end..].starts_with(b"\r\n") { 2 } else { 1 }..];
        match words.next() {
            Some(b"format") => {
                encoding = match words.next() {
                    Some(b"ascii") => Encoding::Ascii,
                    Some(b"binary_little_endian") => Encoding::Little,
                    Some(b"binary_big_endian") => Encoding::Big,
                    _ => return Err(BAD_HEADER.into()),
                }
            }
            Some(b"element") => elements.push(Element {
                name: words.next().ok_or(BAD_HEADER)?.to_vec(),
                count: words.next().and_then(scan::integer).and_then(|n| u64::try_from(n).ok()).ok_or(BAD_HEADER)?,
                properties: Vec::new(),
            }),
            Some(b"property") => {
                let mut word = words.next();
                let mut count = None;
                if word == Some(b"list") {
                    count = Some(Type::named(words.next())?);
                    word = words.next();
                }
                let property = Property { kind: Type::named(word)?, count, name: words.next().ok_or(BAD_HEADER)?.to_vec() };
                elements.last_mut().ok_or(BAD_HEADER)?.properties.push(property);
            }
            Some(b"end_header") => return Ok((encoding, elements, rest)),
            _ => {}
        }
    }
}

fn add_strip(strip: &[u32], mesh: &mut MeshBuilder) -> Result<()> {
    // -1 starts a new strip.
    for run in strip.split(|&i| i == u32::MAX) {
        for (k, t) in run.windows(3).enumerate() {
            mesh.add_triangle(if k % 2 == 0 { [t[0], t[1], t[2]] } else { [t[0], t[2], t[1]] }, None)?;
        }
    }
    Ok(())
}

pub fn read(data: &[u8], mesh: &mut MeshBuilder) -> Result<()> {
    if !data.starts_with(b"ply") {
        return Err("This is not a valid PLY file.".into());
    }
    let (encoding, elements, rest) = header(data)?;
    let mut values = Values { rest, encoding };
    let mut has_faces = false;
    let mut polygon = Vec::new();
    for e in elements.iter().filter(|e| !e.properties.is_empty()) {
        let is_vertex = e.name == b"vertex";
        let is_strip = e.name == b"tristrips";
        let is_face = e.name == b"face" || is_strip;
        // Where each property goes: a coordinate, a channel, or the corners.
        let roles: Vec<Option<usize>> = e
            .properties
            .iter()
            .map(|p| match (p.count, &p.name[..]) {
                (None, name) if is_vertex => [&b"x"[..], b"y", b"z", b"red", b"green", b"blue"].iter().position(|n| *n == name),
                (Some(_), b"vertex_indices" | b"vertex_index") if is_face => Some(0),
                _ => None,
            })
            .collect();
        has_faces |= is_face && roles.contains(&Some(0));
        if is_vertex && !(0..3).all(|k| roles.contains(&Some(k))) {
            return Err("The PLY file has no coordinates.".into());
        }
        let has_color = (3..6).all(|k| roles.contains(&Some(k)));
        for n in 0..e.count {
            if n & 0xFFFF == 0 {
                mesh.check()?;
            }
            let mut v = [0.0; 6];
            for (p, role) in e.properties.iter().zip(&roles) {
                let Some(count) = p.count else {
                    let x = values.next(p.kind)?;
                    if let Some(k) = *role {
                        v[k] = if k < 3 { x } else { x / p.kind.full() };
                    }
                    continue;
                };
                let length = values.next(count)?;
                if !(0.0..=f64::from(u32::MAX)).contains(&length) {
                    return Err("The PLY file is damaged.".into());
                }
                polygon.clear();
                for _ in 0..length as u64 {
                    let x = values.next(p.kind)?;
                    if role.is_some() {
                        polygon.push(scan::index(x));
                    }
                }
                if role.is_some() && is_strip {
                    add_strip(&polygon, mesh)?;
                } else if role.is_some() {
                    mesh.add_polygon(&polygon, None)?;
                }
            }
            if is_vertex {
                mesh.add_vertex([v[0], v[1], v[2]])?;
                if has_color {
                    mesh.add_vertex_color(Color::from_unit([v[3], v[4], v[5], 1.0]));
                }
            }
        }
    }
    if !has_faces {
        return Err("This PLY file is a point cloud. Only surfaces can be shown.".into());
    }
    Ok(())
}
