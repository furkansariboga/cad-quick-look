use crate::builder::MeshBuilder;
use crate::model::{Color, Result};
use crate::scan;
use crate::transform::Transform;
use crate::xml::{Node, Xml};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

const MAX_DEPTH: usize = 32;
const MAX_INSTANCES: usize = 200_000;
const TOO_COMPLEX: &str = "The AMF file is too complex to preview.";

#[derive(Default)]
struct Volume {
    material: Option<i64>,
    color: Option<Color>,
    triangles: Vec<[u32; 3]>,
}
#[derive(Default)]
struct Object {
    vertices: Vec<[f64; 3]>,
    volumes: Vec<Volume>,
    color: Option<Color>,
}
#[derive(Default)]
struct Instance {
    object: i64,
    shift: [f64; 3],
    turn: [f64; 3],
}

impl Instance {
    fn transform(&self) -> Transform {
        let mut t = Transform::IDENTITY;
        for (axis, degrees) in self.turn.iter().enumerate() {
            let (s, c) = degrees.to_radians().sin_cos();
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let mut r = Transform::IDENTITY;
            r.0[u * 3 + u] = c;
            r.0[u * 3 + v] = s;
            r.0[v * 3 + u] = -s;
            r.0[v * 3 + v] = c;
            t = t.then(&r);
        }
        t.0[9..].copy_from_slice(&self.shift);
        t
    }
}

#[derive(Default)]
struct Document {
    objects: BTreeMap<i64, Object>,
    constellations: BTreeMap<i64, Vec<Instance>>,
    materials: HashMap<i64, Color>,
    instances: usize,
}

fn parse(data: &[u8], mesh: &mut MeshBuilder) -> Result<Document> {
    let mut doc = Document::default();
    let mut xml = Xml::new(data);
    let (mut object, mut material, mut constellation) = (None, None, None);
    let mut in_volume = false;
    let mut fine_grained = false; // inside of a vertex or triangle
    let mut position = [0.0; 3];
    let mut rgba = [0.0, 0.0, 0.0, 1.0];
    let mut corners = [u32::MAX; 3];
    let mut value = 0.0;
    let mut count = 0u64;
    let mut instances = 0;
    mesh.unit = "mm";
    while let Some(node) = xml.next()? {
        count += 1;
        if count & 0xFFFF == 0 {
            mesh.check()?;
        }
        match node {
            Node::Text(t) => {
                if let Some(v) = scan::number(t.trim_ascii()) {
                    value = v;
                }
            }
            Node::Start(e) => {
                value = 0.0;
                if matches!(e.name(), b"volume" | b"instance") {
                    instances += 1;
                    if instances > MAX_INSTANCES {
                        return Err(TOO_COMPLEX.into());
                    }
                }
                let id = e.integer("id").unwrap_or(-1);
                match e.name() {
                    b"amf" => {
                        mesh.unit = match e.string("unit").as_deref() {
                            Some("inch") => "in",
                            Some("feet" | "foot") => "ft",
                            Some("meter") => "m",
                            Some("micron") => "µm",
                            _ => "mm",
                        }
                    }
                    b"object" => {
                        doc.objects.insert(id, Object::default());
                        object = Some(id);
                    }
                    b"volume" => {
                        if let Some(o) = object.and_then(|id| doc.objects.get_mut(&id)) {
                            o.volumes.push(Volume { material: e.integer("materialid"), ..Volume::default() });
                            in_volume = true;
                        }
                    }
                    b"vertex" => fine_grained = true,
                    b"triangle" => {
                        fine_grained = true;
                        corners = [u32::MAX; 3];
                    }
                    b"color" => rgba = [0.0, 0.0, 0.0, 1.0],
                    b"material" => material = Some(id),
                    b"constellation" => {
                        doc.constellations.insert(id, Vec::new());
                        constellation = Some(id);
                    }
                    b"instance" => {
                        if let Some(c) = constellation.and_then(|id| doc.constellations.get_mut(&id)) {
                            c.push(Instance { object: e.integer("objectid").unwrap_or(-1), ..Instance::default() });
                        }
                    }
                    _ => {}
                }
            }
            Node::End(name) => {
                let o = object.and_then(|id| doc.objects.get_mut(&id));
                let instance = constellation.and_then(|id| doc.constellations.get_mut(&id)).and_then(|c| c.last_mut());
                match (&name[..], o, instance) {
                    (b"object", ..) => (object, in_volume) = (None, false),
                    (b"volume", ..) => in_volume = false,
                    (b"material", ..) => material = None,
                    (b"constellation", ..) => constellation = None,
                    (b"vertex", ..) => fine_grained = false,
                    (b"coordinates", Some(o), _) => o.vertices.push(position),
                    (b"triangle", o, _) => {
                        fine_grained = false;
                        if let Some(v) = o.filter(|_| in_volume).and_then(|o| o.volumes.last_mut()) {
                            v.triangles.push(corners);
                        }
                    }
                    (b"color", o, _) if !fine_grained => {
                        let c = Color::from_unit(rgba);
                        match (o, material) {
                            (Some(o), _) if in_volume => {
                                if let Some(v) = o.volumes.last_mut() {
                                    v.color = Some(c);
                                }
                            }
                            (Some(o), _) => o.color = Some(c),
                            (None, Some(id)) => {
                                doc.materials.insert(id, c);
                            }
                            _ => {}
                        }
                    }
                    (b"x", ..) => position[0] = value,
                    (b"y", ..) => position[1] = value,
                    (b"z", ..) => position[2] = value,
                    (b"r", ..) => rgba[0] = value,
                    (b"g", ..) => rgba[1] = value,
                    (b"b", ..) => rgba[2] = value,
                    (b"a", ..) => rgba[3] = value,
                    (b"v1", ..) => corners[0] = scan::index(value),
                    (b"v2", ..) => corners[1] = scan::index(value),
                    (b"v3", ..) => corners[2] = scan::index(value),
                    (b"deltax", _, Some(i)) => i.shift[0] = value,
                    (b"deltay", _, Some(i)) => i.shift[1] = value,
                    (b"deltaz", _, Some(i)) => i.shift[2] = value,
                    (b"rx", _, Some(i)) => i.turn[0] = value,
                    (b"ry", _, Some(i)) => i.turn[1] = value,
                    (b"rz", _, Some(i)) => i.turn[2] = value,
                    _ => {}
                }
            }
        }
    }
    for o in doc.objects.values_mut() {
        let count = o.vertices.len();
        for v in &mut o.volumes {
            v.triangles.retain(|t| t.iter().all(|&i| (i as usize) < count));
        }
        o.volumes.retain(|v| !v.triangles.is_empty());
    }
    Ok(doc)
}

impl Document {
    fn place(&mut self, id: i64, t: &Transform, depth: usize, mesh: &mut MeshBuilder) -> Result<()> {
        self.instances += 1;
        if depth > MAX_DEPTH || self.instances > MAX_INSTANCES {
            return Err(TOO_COMPLEX.into());
        }
        mesh.check()?;
        let children: Vec<(i64, Transform)> =
            self.constellations.get(&id).into_iter().flatten().map(|i| (i.object, i.transform().then(t))).collect();
        for (object, t) in children {
            self.place(object, &t, depth + 1, mesh)?;
        }
        let Some(o) = self.objects.get(&id) else { return Ok(()) };
        let base = mesh.vertex_count() as u32;
        for &v in &o.vertices {
            mesh.add_vertex(t.apply(v))?;
        }
        for v in &o.volumes {
            let material = v.material.and_then(|m| self.materials.get(&m).copied());
            let color = v.color.or(material).or(o.color).map(|c| mesh.add_color(c));
            for f in &v.triangles {
                mesh.add_triangle(f.map(|i| base + i), color)?;
            }
        }
        Ok(())
    }
}

pub fn read(data: &[u8], mesh: &mut MeshBuilder) -> Result<()> {
    let mut doc = parse(data, mesh)?;
    // Whatever no constellation uses is shown where it is.
    let used: HashSet<i64> = doc.constellations.values().flatten().map(|i| i.object).collect();
    // An object and a constellation can have the same number; `place` shows both.
    let roots: BTreeSet<i64> = doc.constellations.keys().chain(doc.objects.keys()).copied().filter(|id| !used.contains(id)).collect();
    for id in roots {
        doc.place(id, &Transform::IDENTITY, 0, mesh)?;
    }
    Ok(())
}
