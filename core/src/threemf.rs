//! 3MF: the core specification, plus the materials (colors) and production
//! (objects in other parts of the package) extensions.

use crate::builder::MeshBuilder;
use crate::model::{Color, Result};
use crate::scan;
use crate::transform::Transform;
use crate::xml::{Element, Node, Xml};
use crate::zip::Archive;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

const MAX_DEPTH: usize = 32;
const MAX_INSTANCES: usize = 200_000;
/// The longest path of a part, in bytes.
const MAX_NAME: usize = 1000;
const TOO_COMPLEX: &str = "The 3MF file is too complex to preview.";

struct Component {
    /// `None`: in the same part.
    part: Option<String>,
    object: i64,
    transform: Transform,
}
struct Triangle {
    corners: [u32; 3],
    /// Group and index of the color. `None`: the color of the object.
    color: Option<(i64, i64)>,
}
#[derive(Default)]
struct Object {
    vertices: Vec<[f64; 3]>,
    triangles: Vec<Triangle>,
    components: Vec<Component>,
    color: Option<(i64, i64)>,
}
#[derive(Default)]
struct Part {
    unit: Option<String>,
    objects: BTreeMap<i64, Object>,
    colors: HashMap<i64, Vec<Color>>,
    items: Vec<Component>,
}

fn color(text: Option<String>) -> Color {
    // #RRGGBB or #RRGGBBAA
    let parse = |s: &str| {
        let hex = s.strip_prefix('#').filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))?;
        let v = u32::from_str_radix(hex, 16).ok()?;
        let [r, g, b, a] = match hex.len() {
            6 => (v << 8 | 0xFF).to_be_bytes(),
            8 => v.to_be_bytes(),
            _ => return None,
        };
        Some(Color { r, g, b, a })
    };
    text.as_deref().and_then(parse).unwrap_or(Color::new(200, 200, 200, 255))
}

fn component(e: &Element) -> Component {
    let transform = e.string("transform").and_then(|t| {
        let n: Vec<f64> = scan::words(t.as_bytes()).map_while(scan::number).collect();
        n.try_into().ok().map(Transform)
    });
    Component {
        part: e.string("path"),
        object: e.integer("objectid").unwrap_or(-1),
        transform: transform.unwrap_or(Transform::IDENTITY),
    }
}

fn parse(xml: &[u8], mesh: &MeshBuilder) -> Result<Part> {
    let mut part = Part::default();
    let mut xml = Xml::new(xml);
    let mut object: Option<(i64, Object)> = None;
    let mut colors: Option<i64> = None;
    let mut count = 0u64;
    let mut instances = 0;
    while let Some(node) = xml.next()? {
        count += 1;
        if count & 0xFFFF == 0 {
            mesh.check()?;
        }
        let e = match node {
            Node::Start(e) => e,
            Node::End(name) => {
                match &name[..] {
                    b"object" => {
                        if let Some((id, mut o)) = object.take() {
                            let count = o.vertices.len();
                            o.triangles.retain(|t| t.corners.iter().all(|&i| (i as usize) < count));
                            part.objects.insert(id, o);
                        }
                    }
                    b"basematerials" | b"colorgroup" => colors = None,
                    _ => {}
                }
                continue;
            }
            Node::Text(_) => continue,
        };
        if matches!(e.name(), b"item" | b"component") {
            instances += 1;
            if instances > MAX_INSTANCES {
                return Err(TOO_COMPLEX.into());
            }
        }
        match (e.name(), &mut object) {
            (b"vertex", Some((_, o))) => {
                let mut p = [0.0; 3];
                e.attributes(|k, v| {
                    let axis = match k {
                        b"x" => 0,
                        b"y" => 1,
                        b"z" => 2,
                        _ => return,
                    };
                    p[axis] = scan::number(v.trim_ascii()).unwrap_or(0.0);
                });
                o.vertices.push(p);
            }
            (b"triangle", Some((_, o))) => {
                let mut corners = [u32::MAX; 3];
                let (mut group, mut index) = (o.color.map(|c| c.0), None);
                e.attributes(|k, v| {
                    let n = scan::integer(v.trim_ascii());
                    match k {
                        b"v1" | b"v2" | b"v3" => corners[usize::from(k[1] - b'1')] = n.and_then(|n| n.try_into().ok()).unwrap_or(u32::MAX),
                        b"pid" => group = n,
                        b"p1" => index = n,
                        _ => {}
                    }
                });
                o.triangles.push(Triangle { corners, color: group.zip(index) });
            }
            (b"component", Some((_, o))) => o.components.push(component(&e)),
            (b"item", None) => part.items.push(component(&e)),
            (b"object", _) => {
                let color = e.integer("pid").map(|g| (g, e.integer("pindex").unwrap_or(0)));
                object = Some((e.integer("id").unwrap_or(-1), Object { color, ..Object::default() }));
            }
            (b"basematerials" | b"colorgroup", _) => colors = e.integer("id"),
            (b"base", _) => part.colors.entry(colors.unwrap_or(-1)).or_default().push(color(e.string("displaycolor"))),
            (b"color", _) => part.colors.entry(colors.unwrap_or(-1)).or_default().push(color(e.string("color"))),
            (b"model", _) => part.unit = e.string("unit"),
            _ => {}
        }
    }
    Ok(part)
}

struct Reader<'a, 'm, 'o> {
    zip: &'a Archive<'a>,
    mesh: &'m mut MeshBuilder<'o>,
    /// The parts of the package, by normalized name.
    entries: HashMap<String, usize>,
    parts: HashMap<usize, Rc<Part>>,
    instances: usize,
}

impl Reader<'_, '_, '_> {
    fn entry(&self, path: &str) -> Option<usize> {
        if path.len() > MAX_NAME {
            return None;
        }
        self.entries.get(&Archive::normalize(path)).copied()
    }

    fn root(&self) -> Result<usize> {
        if let Some(rels) = self.entry("_rels/.rels") {
            let data = self.zip.read(rels)?;
            let mut xml = Xml::new(&data);
            while let Some(node) = xml.next()? {
                let Node::Start(e) = node else { continue };
                if e.name() == b"Relationship" && e.string("Type").is_some_and(|t| t.ends_with("/3dmodel")) {
                    if let Some(entry) = e.string("Target").and_then(|t| self.entry(&t)) {
                        return Ok(entry);
                    }
                }
            }
        }
        let is_model = |name: &str| name.to_lowercase().ends_with(".model");
        Ok(self.zip.entries.iter().position(|e| is_model(&e.name)).ok_or("The 3MF file has no model.")?)
    }

    fn part(&mut self, entry: usize) -> Result<Rc<Part>> {
        if let Some(p) = self.parts.get(&entry) {
            return Ok(p.clone());
        }
        let part = Rc::new(parse(&self.zip.read(entry)?, self.mesh)?);
        self.parts.insert(entry, part.clone());
        Ok(part)
    }

    fn color(&mut self, part: &Part, color: Option<(i64, i64)>) -> Option<u32> {
        let (group, index) = color?;
        let c = *part.colors.get(&group)?.get(usize::try_from(index).ok()?)?;
        Some(self.mesh.add_color(c))
    }

    fn place(&mut self, entry: usize, object: i64, t: &Transform, depth: usize) -> Result<()> {
        self.instances += 1;
        if depth > MAX_DEPTH || self.instances > MAX_INSTANCES {
            return Err(TOO_COMPLEX.into());
        }
        self.mesh.check()?;
        let part = self.part(entry)?;
        let Some(o) = part.objects.get(&object) else { return Ok(()) };
        let base = self.mesh.vertex_count() as u32;
        for &v in &o.vertices {
            self.mesh.add_vertex(t.apply(v))?;
        }
        let own = self.color(&part, o.color);
        let mirrored = t.mirrors();
        for f in &o.triangles {
            let [a, b, c] = f.corners;
            let color = if f.color.is_some() { self.color(&part, f.color) } else { own };
            let (b, c) = if mirrored { (c, b) } else { (b, c) };
            self.mesh.add_triangle([base + a, base + b, base + c], color)?;
        }
        for c in &o.components {
            self.place_component(entry, c, t, depth + 1)?;
        }
        Ok(())
    }

    fn place_component(&mut self, entry: usize, c: &Component, parent: &Transform, depth: usize) -> Result<()> {
        let entry = match &c.part {
            Some(path) => self.entry(path).ok_or("The 3MF file is incomplete.")?,
            None => entry,
        };
        self.place(entry, c.object, &c.transform.then(parent), depth)
    }
}

pub fn read(zip: &Archive, mesh: &mut MeshBuilder) -> Result<()> {
    let mut entries = HashMap::new();
    for (i, e) in zip.entries.iter().enumerate() {
        entries.entry(Archive::normalize(&e.name)).or_insert(i);
    }
    let mut reader = Reader { zip, mesh, entries, parts: HashMap::new(), instances: 0 };
    let entry = reader.root()?;
    let part = reader.part(entry)?;
    reader.mesh.unit = match part.unit.as_deref() {
        Some("micron") => "µm",
        Some("centimeter") => "cm",
        Some("inch") => "in",
        Some("foot") => "ft",
        Some("meter") => "m",
        _ => "mm",
    };
    for item in &part.items {
        reader.place_component(entry, item, &Transform::IDENTITY, 0)?;
    }
    if reader.mesh.triangle_count() == 0 {
        // Nothing is placed on the build plate.
        for &object in part.objects.keys() {
            reader.place(entry, object, &Transform::IDENTITY, 0)?;
        }
    }
    Ok(())
}
