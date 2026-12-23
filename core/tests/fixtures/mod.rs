//! Test models, written by the tests themselves so that no third-party files
//! are needed.
#![allow(dead_code)]

use miniz_oxide::deflate::compress_to_vec;

/// A box from the origin to (2, 3, 4): 8 vertices, 12 triangles, 12 edges.
pub const VERTICES: [[f64; 3]; 8] =
    [[0., 0., 0.], [2., 0., 0.], [2., 3., 0.], [0., 3., 0.], [0., 0., 4.], [2., 0., 4.], [2., 3., 4.], [0., 3., 4.]];
pub const QUADS: [[usize; 4]; 6] = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]];

pub fn triangles() -> Vec<[usize; 3]> {
    QUADS.iter().flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]]).collect()
}
fn xyz(v: [f64; 3]) -> String {
    format!("{:.6} {:.6} {:.6}", v[0], v[1], v[2])
}

pub fn binary_stl(header: &[u8], attribute: u16, offset: f64) -> Vec<u8> {
    let mut s = header.to_vec();
    s.resize(80, 0);
    s.extend(12u32.to_le_bytes());
    for t in triangles() {
        s.extend([0; 12]);
        for c in t.iter().flat_map(|&v| VERTICES[v]) {
            s.extend(((c + offset) as f32).to_le_bytes());
        }
        s.extend(attribute.to_le_bytes());
    }
    s
}
pub fn stl() -> Vec<u8> {
    binary_stl(b"made by a test", 0, 0.0)
}
pub fn ascii_stl() -> String {
    let mut s = String::from("solid vertex facet name\n");
    for t in triangles() {
        s += "  facet normal 0 0 0\n    outer loop\n";
        for v in t {
            s += &format!("      vertex {}\n", xyz(VERTICES[v]));
        }
        s += "    endloop\n  endfacet\n";
    }
    s + "endsolid\n"
}
pub fn obj(negative: bool) -> String {
    let mut s = String::from("# box\nmtllib box.mtl\n");
    for v in VERTICES {
        s += &format!("v {}\n", xyz(v));
    }
    s += "usemtl red paint\n";
    for q in QUADS {
        s += "f";
        for v in q {
            s += &format!(" {}/1/1", if negative { v as i32 - 8 } else { v as i32 + 1 });
        }
        s += "\n";
    }
    s
}
pub fn ply(format: &str) -> Vec<u8> {
    let mut s = format!(
        "ply\nformat {format} 1.0\ncomment test\nelement vertex 8\nproperty float x\nproperty float y\nproperty float z\n\
         property uchar red\nproperty uchar green\nproperty uchar blue\n\
         element face 6\nproperty list uchar int vertex_indices\nend_header\n"
    )
    .into_bytes();
    let big = format.contains("big");
    for v in VERTICES {
        if format == "ascii" {
            s.extend(format!("{} 255 128 0\n", xyz(v)).bytes());
        } else {
            for c in v {
                s.extend(if big { (c as f32).to_be_bytes() } else { (c as f32).to_le_bytes() });
            }
            s.extend([255, 128, 0]);
        }
    }
    for q in QUADS {
        if format == "ascii" {
            s.extend(format!("4 {} {} {} {}\n", q[0], q[1], q[2], q[3]).bytes());
        } else {
            s.push(4);
            for v in q {
                s.extend(if big { (v as i32).to_be_bytes() } else { (v as i32).to_le_bytes() });
            }
        }
    }
    s
}
pub fn off() -> String {
    let mut s = String::from("OFF # box\n8 6 12\n");
    for v in VERTICES {
        s += &format!("{}\n", xyz(v));
    }
    for (i, q) in QUADS.iter().enumerate() {
        let color = [" 255 0 0", " 0.0 1.0 0.0 0.5"].get(i).unwrap_or(&"");
        s += &format!("4 {} {} {} {}{color}\n", q[0], q[1], q[2], q[3]);
    }
    s
}

pub fn zip(members: &[(&str, &[u8])], compress: bool) -> Vec<u8> {
    let (mut out, mut directory) = (Vec::new(), Vec::new());
    for (name, data) in members {
        let packed = if compress { compress_to_vec(data, 6) } else { data.to_vec() };
        let mut common = Vec::new();
        for v in [20u16, 0, if compress { 8 } else { 0 }, 0, 0] {
            common.extend(v.to_le_bytes());
        }
        for v in [0, packed.len() as u32, data.len() as u32] {
            common.extend(v.to_le_bytes()); // the checksum isn't checked
        }
        common.extend((name.len() as u16).to_le_bytes());
        common.extend([0, 0]);
        directory.extend(b"PK\x01\x02\x14\x00");
        directory.extend(&common);
        directory.extend([0; 10]);
        directory.extend((out.len() as u32).to_le_bytes());
        directory.extend(name.bytes());
        out.extend(b"PK\x03\x04");
        out.extend(&common);
        out.extend(name.bytes());
        out.extend(packed);
    }
    let start = out.len() as u32;
    out.extend(&directory);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend((members.len() as u16).to_le_bytes());
    out.extend((members.len() as u16).to_le_bytes());
    out.extend((directory.len() as u32).to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0, 0]);
    out
}
pub fn gzip(data: &[u8]) -> Vec<u8> {
    let mut s = b"\x1f\x8b\x08\x08\0\0\0\0\0\x03name\0".to_vec();
    s.extend(compress_to_vec(data, 6));
    s.extend([0; 8]);
    s
}

pub fn mesh_3mf(first_triangle: &str) -> String {
    let mut s = String::from("<mesh><vertices>");
    for v in VERTICES {
        s += &format!("<vertex x=\"{}\" y='{}' z=\"{}\"/>", v[0], v[1], v[2]);
    }
    s += "</vertices><triangles>";
    for (i, t) in triangles().iter().enumerate() {
        let extra = if i == 0 { first_triangle } else { "" };
        s += &format!("<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"{extra}/>", t[0], t[1], t[2]);
    }
    s + "</triangles></mesh>"
}
pub const RELATIONSHIPS: &[u8] = b"<?xml version=\"1.0\"?><Relationships><Relationship Target=\"/3D/root.model\" Id=\"r\" \
    Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/></Relationships>";
pub fn package(model: &str) -> Vec<u8> {
    zip(&[("_rels/.rels", RELATIONSHIPS), ("3D/root.model", model.as_bytes())], true)
}
/// Two boxes: one in another part of the package, mirrored and moved by 10.
pub fn threemf(compress: bool) -> Vec<u8> {
    let part = format!("<model><resources><object id=\"5\" type=\"model\">{}</object></resources><build/></model>", mesh_3mf(""));
    let root = format!(
        "<?xml version=\"1.0\"?><!-- c --><model unit=\"inch\" xmlns:p=\"x\" xmlns:m=\"y\"><resources>\
         <basematerials id=\"1\"><base name=\"a\" displaycolor=\"#FF0000\"/></basematerials>\
         <m:colorgroup id=\"2\"><m:color color=\"#00FF0080\"/></m:colorgroup>\
         <object id=\"3\" pid=\"1\" pindex=\"0\">{}</object>\
         <object id=\"4\"><components><component objectid=\"5\" p:path=\"/3D/other.model\" transform=\"-1 0 0 0 1 0 0 0 1 10 0 0\"/>\
         <component objectid=\"3\"/></components></object></resources><build><item objectid=\"4\"/></build></model>",
        mesh_3mf(" pid=\"2\" p1=\"0\"")
    );
    zip(&[("_rels/.rels", RELATIONSHIPS), ("3D/other.model", part.as_bytes()), ("3D/root.model", root.as_bytes())], compress)
}
pub fn amf() -> String {
    let mut s = String::from("<?xml version=\"1.0\"?><amf unit=\"inch\"><object id=\"1\"><mesh><vertices>");
    for v in VERTICES {
        s += &format!("<vertex><coordinates><x>{}</x><y>{}</y><z>{}</z></coordinates></vertex>", v[0], v[1], v[2]);
    }
    s += "</vertices><volume materialid=\"2\">";
    for t in triangles() {
        s += &format!("<triangle><v1>{}</v1><v2>{}</v2><v3>{}</v3></triangle>", t[0], t[1], t[2]);
    }
    s + "</volume></mesh></object><material id=\"2\"><color><r>0</r><g>0</g><b>1</b></color></material>\
         <constellation id=\"9\"><instance objectid=\"1\"><deltax>0</deltax><rz>90</rz></instance>\
         <instance objectid=\"1\"><deltax>10</deltax></instance></constellation></amf>"
}
