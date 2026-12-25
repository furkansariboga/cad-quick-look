//! Damaged and malicious files must give an error or a partial model. They must
//! never panic, hang, or use memory that the file size doesn't justify.
mod fixtures;

use cad_core::{load, load_bytes, raster, Error, LoadOptions, Model, Result};
use std::path::Path;

fn read(name: &str, data: impl AsRef<[u8]>) -> Result<Model> {
    let m = load_bytes(data.as_ref().to_vec(), Path::new(name), &LoadOptions::default())?;
    assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()));
    assert_eq!(m.normals.len(), m.positions.len());
    assert!(m.positions.iter().flatten().all(|c| c.is_finite()));
    Ok(m)
}

/// xorshift: the same damage in every run.
struct Random(u64);
impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % n.max(1)
    }
}

fn damage(name: &str, good: impl AsRef<[u8]>) {
    let good = good.as_ref();
    let mut random = Random(0x1234_5678_9ABC_DEF1);
    for _ in 0..3000 {
        let mut s = good.to_vec();
        match random.below(4) {
            0 => s.truncate(random.below(good.len())),
            1 => {
                let start = random.below(s.len());
                let end = (start + 1 + random.below(40)).min(s.len());
                s.drain(start..end);
            }
            kind => {
                for _ in 0..=random.below(8) {
                    let i = random.below(s.len());
                    let likely = b"0-9.<>/\"\n e";
                    s[i] = if kind == 2 { random.below(256) as u8 } else { likely[random.below(likely.len())] };
                }
            }
        }
        let _ = read(name, s);
    }
}

#[test]
fn damaged_stl() {
    damage("a.stl", fixtures::stl());
    damage("a.stl", fixtures::ascii_stl());
}
#[test]
fn damaged_obj() {
    damage("a.obj", fixtures::obj(false));
}
#[test]
fn damaged_ply() {
    for format in ["ascii", "binary_little_endian", "binary_big_endian"] {
        damage("a.ply", fixtures::ply(format));
    }
}
#[test]
fn damaged_off() {
    damage("a.off", fixtures::off());
}
#[test]
fn damaged_3mf() {
    damage("a.3mf", fixtures::threemf(true));
    damage("a.3mf", fixtures::threemf(false));
}
#[test]
fn damaged_amf() {
    damage("a.amf", fixtures::amf());
    damage("a.amf", fixtures::gzip(fixtures::amf().as_bytes()));
}

#[test]
fn nonsense() {
    assert!(load(Path::new("/nonexistent/a.stl"), &LoadOptions::default()).is_err());
    assert!(load(Path::new("/"), &LoadOptions::default()).is_err());
    for extension in ["stl", "obj", "ply", "off", "3mf", "amf", "txt", ""] {
        let name = format!("a.{extension}");
        for data in [&b""[..], b"\n", b"solid nothing\nendsolid\n", &[0; 1000], &[255; 1000], b"PK\x03\x04", b"\x1f\x8b\x08\x1c"] {
            assert!(read(&name, data).is_err());
        }
    }
}

#[test]
fn numbers_that_promise_more_than_the_file_holds() {
    assert_eq!(read("a.stl", &fixtures::stl()[..84 + 50 * 6 + 20]).unwrap().triangle_count(), 6);
    let mut huge = fixtures::stl();
    huge[80..84].fill(255);
    assert_eq!(read("a.stl", huge).unwrap().triangle_count(), 12);
    assert!(read("a.off", "OFF\n4000000000 4000000000 0\n0 0 0\n").is_err());
    assert!(read("a.off", "OFF\n3 1 0\n0 0 0\n1 0 0\n0 1 0\n18446744073709551615 0 1 2\n").is_err());
    assert!(read(
        "a.ply",
        "ply\nformat binary_little_endian 1.0\nelement vertex 999999999999\nproperty float x\nproperty float y\n\
         property float z\nelement face 1\nproperty list uint int vertex_indices\nend_header\n1234"
    )
    .is_err());
}

#[test]
fn vertices_that_do_not_exist() {
    assert!(read("a.obj", "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 4\nf 0 1 2\nf -9 1 2\nf 99999999999999999999 1 2\n").is_err());
    let cloud = "ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nend_header\n0 0 0\n";
    assert!(read("a.ply", cloud).unwrap_err().to_string().contains("point cloud"));
}

#[test]
fn one_bad_triangle_does_not_spoil_the_rest() {
    let bad = "facet\nouter loop\nvertex 1e39 0 0\nvertex nan 1 0\nvertex 0 0 inf\nendloop\nendfacet\nendsolid";
    let m = read("a.stl", fixtures::ascii_stl().replace("endsolid", bad)).unwrap();
    assert_eq!((m.triangle_count(), m.size), (12, [2.0, 3.0, 4.0]));
}

#[test]
fn zip_bombs() {
    // 1 GB of zeros in a megabyte is fine for the limit, but isn't a model.
    let zeros = vec![0u8; 100_000_000];
    assert!(read("a.3mf", fixtures::zip(&[("3D/a.model", &zeros)], true)).is_err());
}

#[test]
fn recursion_and_exponential_growth() {
    let twice = "<component objectid=\"1\"/><component objectid=\"1\"/>";
    let endless = format!("<model><resources><object id=\"1\"><components>{twice}</components></object></resources><build><item objectid=\"1\"/></build></model>");
    assert!(read("a.3mf", fixtures::package(&endless)).is_err());

    let mut bomb = format!("<model><resources><object id=\"0\">{}</object>", fixtures::mesh_3mf(""));
    for i in 1..30 {
        let c = format!("<component objectid=\"{}\"/>", i - 1);
        bomb += &format!("<object id=\"{i}\"><components>{c}{c}{c}{c}</components></object>");
    }
    bomb += "</resources><build><item objectid=\"29\"/></build></model>";
    assert!(read("a.3mf", fixtures::package(&bomb)).is_err());

    let loops = "<amf><constellation id=\"1\"><instance objectid=\"2\"/></constellation>\
                 <constellation id=\"2\"><instance objectid=\"1\"/><instance objectid=\"2\"/></constellation>\
                 <constellation id=\"3\"><instance objectid=\"1\"/></constellation></amf>";
    assert!(read("a.amf", loops).is_err());
    assert!(read("a.3mf", fixtures::zip(&[("_rels/.rels", fixtures::RELATIONSHIPS)], true)).is_err());
}

#[test]
fn external_entities_are_not_read() {
    let xml = fixtures::amf().replace("<amf ", "<!DOCTYPE amf [<!ENTITY x SYSTEM \"file:///etc/passwd\">]><amf ");
    // The coordinate counts as zero: the turned box is 3 wide and the other one, at 10, is flat.
    assert_eq!(read("a.amf", xml.replace("<x>2</x>", "<x>&x;</x>")).unwrap().size[0], 13.0);
    assert_eq!(read("a.amf", xml).unwrap().triangle_count(), 24);
}

#[test]
fn degenerate_shapes() {
    assert!(read("a.obj", "v 1 1 1\nv 1 1 1\nv 1 1 1\nf 1 2 3\n").is_err());
    let line = read("a.obj", "v 0 0 0\nv 1 0 0\nv 2 0 0\nf 1 2 3\n").unwrap();
    assert_eq!(raster::render(&line, 32, 32).len(), 32 * 32 * 4);
    let huge = read("a.obj", "v 1e18 0 0\nv 0 1e18 0\nv 0 0 1e18\nf 1 2 3\n").unwrap();
    assert_eq!(raster::render(&huge, 9999, 1).len(), 2048 * 4);
}

#[test]
fn limits() {
    let few = LoadOptions { max_triangles: 5, ..LoadOptions::default() };
    assert!(load_bytes(fixtures::stl(), Path::new("a.stl"), &few).is_err());
    let stop = LoadOptions { cancelled: &|| true, ..LoadOptions::default() };
    assert_eq!(load_bytes(fixtures::stl(), Path::new("a.stl"), &stop).unwrap_err(), Error::Cancelled);
}

#[test]
fn parts_of_an_archive_share_one_limit() {
    // Each part is fine alone, but together they need far more than the file size justifies.
    let filler = " ".repeat(30_000_000);
    let part = format!("<model><resources><object id=\"5\">{}</object></resources>{filler}</model>", fixtures::mesh_3mf(""));
    let package = |count: usize| {
        let components: String = (0..count).map(|i| format!("<component objectid=\"5\" path=\"/3D/{i}.model\"/>")).collect();
        let root = format!("<model><resources><object id=\"1\"><components>{components}</components></object></resources><build><item objectid=\"1\"/></build></model>");
        let names: Vec<String> = (0..count).map(|i| format!("3D/{i}.model")).collect();
        let mut members = vec![("_rels/.rels", fixtures::RELATIONSHIPS), ("3D/root.model", root.as_bytes())];
        members.extend(names.iter().map(|n| (&n[..], part.as_bytes())));
        fixtures::zip(&members, true)
    };
    assert_eq!(read("a.3mf", package(1)).unwrap().triangle_count(), 12);
    assert!(read("a.3mf", package(4)).unwrap_err().to_string().contains("too large"));
}

#[test]
fn long_thin_triangles_are_drawn_quickly() {
    // The bounding box of each one covers most of the picture.
    let mut obj = String::new();
    for i in 0..1500 {
        let a = f64::from(i) * 0.0042;
        let (x, y) = (a.cos(), a.sin());
        obj += &format!("v {x} {y} 0\nv {} {} 2\nv {} {} 2\nf -3 -2 -1\n", x + 0.002, y, x, y + 0.002);
    }
    let m = read("a.obj", obj).unwrap();
    let start = std::time::Instant::now();
    let picture = raster::render(&m, 1024, 1024);
    assert!(start.elapsed().as_secs_f64() < 3.0, "{:?}", start.elapsed());
    assert!(picture.chunks(4).filter(|p| p[3] > 0).count() > 10_000);
}

#[test]
fn polygon_that_is_too_tangled_to_cut() {
    // Crosses itself everywhere. Only the time matters.
    let n = 60_000u32;
    let mut obj = String::new();
    for i in 0..n {
        let a = f64::from(i.wrapping_mul(7919) % n) * 1e-3;
        obj += &format!("v {} {} 0\n", a.sin() * a, a.cos() * a);
    }
    obj += "f";
    (1..=n).for_each(|i| obj += &format!(" {i}"));
    let start = std::time::Instant::now();
    let _ = read("a.obj", obj);
    assert!(start.elapsed().as_secs() < 30);
}

/// The error, or an empty text, and the time that it took.
fn outcome(name: &str, data: impl AsRef<[u8]>) -> (String, f64) {
    let start = std::time::Instant::now();
    let error = read(name, data).err().map(|e| e.to_string()).unwrap_or_default();
    (error, start.elapsed().as_secs_f64())
}
fn model_3mf(objects: &str, items: &str) -> String {
    format!("<model><resources>{objects}</resources><build>{items}</build></model>")
}

#[test]
fn too_many_instances_are_refused_while_reading() {
    const N: usize = 300_000;
    let component = model_3mf(&format!("<object id=\"1\"><components>{}</components></object>", "<component/>".repeat(N)), "");
    for (name, data) in [
        ("a.3mf", fixtures::package(&model_3mf("", &"<item/>".repeat(N)))),
        ("a.3mf", fixtures::package(&component)),
        ("a.amf", format!("<amf><constellation id=\"1\">{}</constellation></amf>", "<instance/>".repeat(N)).into_bytes()),
        ("a.amf", format!("<amf><object id=\"1\"><mesh>{}</mesh></object></amf>", "<volume/>".repeat(N)).into_bytes()),
    ] {
        let (error, seconds) = outcome(name, data);
        assert!(error.ends_with("is too complex to preview."), "{name}: {error}");
        assert!(seconds < 15.0, "{name}: {seconds}");
    }
}

#[test]
fn invalid_triangles_are_not_skipped_again_for_each_place() {
    const TRIANGLES: usize = 500_000;
    const PLACES: usize = 100_000;
    let mesh = format!("<object id=\"1\"><mesh><triangles>{}</triangles></mesh></object>", "<triangle v1=\"7\" v2=\"8\" v3=\"9\"/>".repeat(TRIANGLES));
    let (_, seconds) = outcome("a.3mf", fixtures::package(&model_3mf(&mesh, &"<item objectid=\"1\"/>".repeat(PLACES))));
    assert!(seconds < 15.0, "3MF: {seconds}");
    let amf = format!(
        "<amf><object id=\"1\"><mesh><volume>{}</volume></mesh></object><constellation id=\"2\">{}</constellation></amf>",
        "<triangle/>".repeat(TRIANGLES),
        "<instance objectid=\"1\"/>".repeat(PLACES)
    );
    let (_, seconds) = outcome("a.amf", amf);
    assert!(seconds < 15.0, "AMF: {seconds}");
}

#[test]
fn names_in_a_large_archive_are_found_quickly() {
    let names: Vec<String> = (0..20_000).map(|i| format!("{i}")).collect();
    let part = model_3mf(&format!("<object id=\"5\">{}</object>", fixtures::mesh_3mf("")), "");
    let package = |relationships: &str, root: &str| {
        let mut members: Vec<(&str, &[u8])> = names.iter().map(|n| (&n[..], &b""[..])).collect();
        members.extend([("_rels/.rels", relationships.as_bytes()), ("3D/root.model", root.as_bytes()), ("z.model", part.as_bytes())]);
        fixtures::zip(&members, true)
    };
    let good = std::str::from_utf8(fixtures::RELATIONSHIPS).unwrap();
    // The object doesn't exist, so only the names cost time.
    let (_, seconds) = outcome("a.3mf", package(good, &model_3mf("", &"<item path=\"/z.model\" objectid=\"1\"/>".repeat(190_000))));
    assert!(seconds < 15.0, "items: {seconds}");
    let missing = "<Relationship Type=\"x/3dmodel\" Target=\"/missing\"/>".repeat(200_000);
    let (_, seconds) = outcome("a.3mf", package(&missing, &part));
    assert!(seconds < 15.0, "relationships: {seconds}");
    let long = format!("<component path=\"/{}\" objectid=\"1\"/>", "n".repeat(60_000));
    let object = format!("<object id=\"1\"><components>{long}</components></object>");
    assert_eq!(outcome("a.3mf", package(good, &model_3mf(&object, "<item objectid=\"1\"/>"))).0, "The 3MF file is incomplete.");
}

#[test]
fn many_layers_are_drawn_quickly() {
    // Each one hides all of those before it.
    let count = 20_000u32;
    let mut stl = vec![0u8; 80];
    stl.extend(count.to_le_bytes());
    for i in 0..count {
        let z = i as f32 * 0.0001;
        for c in [0.0, 0.0, 1.0, 0.0, 0.0, z, 100.0, 0.0, z, 50.0, 100.0, z] {
            stl.extend(c.to_le_bytes());
        }
        stl.extend([0, 0]);
    }
    let m = read("a.stl", stl).unwrap();
    let start = std::time::Instant::now();
    let picture = raster::render(&m, 1024, 1024);
    assert!(start.elapsed().as_secs_f64() < 15.0, "{:?}", start.elapsed());
    assert!(picture.chunks(4).filter(|p| p[3] > 0).count() > 100_000);
}
