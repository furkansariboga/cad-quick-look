mod fixtures;

use cad_core::{load, load_bytes, raster, Color, LoadOptions, Model};
use std::path::Path;

fn read(name: &str, data: impl AsRef<[u8]>) -> Model {
    load_bytes(data.as_ref().to_vec(), Path::new(name), &LoadOptions::default()).unwrap_or_else(|e| panic!("{name}: {e}"))
}
#[track_caller]
fn near(a: f64, b: f64, tolerance: f64) {
    assert!((a - b).abs() <= tolerance, "{a} is not {b}");
}
/// Positive when the triangles face outward.
fn volume(m: &Model) -> f64 {
    m.indices
        .chunks(3)
        .map(|t| {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.positions[i as usize].map(f64::from));
            a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])
        })
        .sum::<f64>()
        / 6.0
}
#[track_caller]
fn check_box(m: &Model) {
    assert_eq!(m.triangle_count(), 12);
    assert_eq!(m.positions.len(), 24); // flat faces: four corners each
    assert_eq!(m.normals.len(), 24);
    assert_eq!(m.edges.len(), 12); // and no diagonals
    for (k, size) in [2.0, 3.0, 4.0].into_iter().enumerate() {
        near(m.size[k], size, 1e-5);
        near(m.center[k], size / 2.0, 1e-5);
    }
    near(volume(m), 24.0, 1e-3);
    let mut covered = 0;
    for g in &m.groups {
        assert_eq!(g.first_index, covered);
        covered += g.index_count;
    }
    assert_eq!(covered as usize, m.indices.len());
}
fn colors(m: &Model) -> Vec<Option<[u8; 4]>> {
    m.groups.iter().map(|g| g.color.map(|Color { r, g, b, a }| [r, g, b, a])).collect()
}

#[test]
fn stl() {
    check_box(&read("a.stl", fixtures::stl()));
    check_box(&read("a.stl", fixtures::binary_stl(b"solid but binary", 0, 0.0)));
    check_box(&read("a.STL", fixtures::ascii_stl()));
    check_box(&read("a.stl", fixtures::ascii_stl().replace('\n', "\r\n")));
    check_box(&read("a.stl", fixtures::ascii_stl().to_uppercase()));
    check_box(&read("a.stl", fixtures::gzip(&fixtures::stl())));
    let mut trailing = fixtures::stl();
    trailing.extend(b"extra");
    check_box(&read("a.stl", trailing));
}

#[test]
fn stl_colors() {
    assert_eq!(colors(&read("a.stl", fixtures::binary_stl(b"x", 0x8000 | 31 << 10, 0.0))), [Some([255, 0, 0, 255])]);
    assert_eq!(colors(&read("a.stl", fixtures::binary_stl(b"COLOR=\x01\x02\x03\xff", 31, 0.0))), [Some([255, 0, 0, 255])]);
    assert_eq!(colors(&read("a.stl", fixtures::binary_stl(b"COLOR=\x01\x02\x03\xff", 0x8000, 0.0))), [Some([1, 2, 3, 255])]);
    assert_eq!(colors(&read("a.stl", fixtures::stl())), [None]);
}

#[test]
fn far_from_zero() {
    let m = read("a.stl", fixtures::binary_stl(b"", 0, 1048576.0));
    near(m.center[0], 1048577.0, 1e-3);
    near(volume(&m), 24.0, 1e-3);
}

#[test]
fn obj() {
    check_box(&read("a.obj", fixtures::obj(true)));
    let dir = std::env::temp_dir().join(format!("cad-core-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("box.mtl"), "newmtl red paint\nKd 1 0 0\nd 0.5\n").unwrap();
    std::fs::write(dir.join("dot.obj"), fixtures::obj(false).replace("mtllib box", "mtllib ./box")).unwrap();
    let dot = load(&dir.join("dot.obj"), &LoadOptions::default()).unwrap();
    assert_eq!(colors(&dot), [Some([255, 0, 0, 128])]);
    std::fs::write(dir.join("a.obj"), fixtures::obj(false)).unwrap();
    let m = load(&dir.join("a.obj"), &LoadOptions::default());
    std::fs::remove_dir_all(&dir).unwrap();
    let m = m.unwrap();
    check_box(&m);
    assert!(m.y_up);
    assert_eq!(colors(&m), [Some([255, 0, 0, 128])]);
}

#[test]
fn concave_polygon() {
    let m = read("a.obj", "v 0 0 0\nv 4 0 0\nv 4 4 0\nv 2 1 0\nv 0 4 0\nf 1 2 \\\n 3 4 5\n");
    let areas: Vec<f64> = m
        .indices
        .chunks(3)
        .map(|t| {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.positions[i as usize].map(f64::from));
            ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])) / 2.0
        })
        .collect();
    assert!(areas.len() == 3 && areas.iter().all(|&a| a > 0.0));
    near(areas.iter().sum(), 10.0, 1e-5);
}

#[test]
fn ply() {
    for format in ["ascii", "binary_little_endian", "binary_big_endian"] {
        let m = read("a.ply", fixtures::ply(format));
        check_box(&m);
        assert_eq!(m.colors.len(), 24);
        assert_eq!(m.colors[0], [255, 128, 0]);
    }
    let m = read(
        "strip.ply",
        "ply\nformat ascii 1.0\nelement vertex 4\nproperty float x\nproperty float y\nproperty float z\n\
         element tristrips 1\nproperty list int int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n4 0 1 2 3\n",
    );
    assert_eq!((m.triangle_count(), m.edges.len(), m.positions.len()), (2, 4, 4));
    assert!(m.normals.iter().all(|n| n[2] > 0.99));
}

#[test]
fn off() {
    let m = read("a.off", fixtures::off());
    check_box(&m);
    assert_eq!(colors(&m), [Some([255, 0, 0, 255]), Some([0, 255, 0, 128]), None]);
}

#[test]
fn threemf() {
    for compress in [false, true] {
        let m = read("a.3mf", fixtures::threemf(compress));
        assert_eq!((m.triangle_count(), m.unit, m.groups.len()), (24, "in", 3));
        near(m.size[0], 10.0, 1e-5); // 0..2 and 8..10
        near(volume(&m), 48.0, 1e-3); // the mirrored copy faces outward too
    }
}

#[test]
fn amf() {
    let zipped = fixtures::zip(&[("x.amf", fixtures::amf().as_bytes())], true);
    for data in [fixtures::amf().into_bytes(), zipped] {
        let m = read("a.amf", data);
        assert_eq!((m.triangle_count(), m.unit), (24, "in"));
        near(volume(&m), 48.0, 1e-3);
        near(m.size[0], 15.0, 1e-5); // turned: -3..0, moved: 10..12
        near(m.size[1], 3.0, 1e-5);
        assert_eq!(colors(&m), [Some([0, 0, 255, 255])]);
    }
}

#[test]
fn a_tube_is_smooth_around_and_sharp_at_the_rims() {
    const N: usize = 48;
    let mut s = String::new();
    for i in 0..N {
        let a = i as f64 * std::f64::consts::TAU / N as f64;
        s += &format!("v {0} {1} 0\nv {0} {1} 1\n", a.cos(), a.sin());
    }
    for i in 0..N {
        let j = (i + 1) % N;
        s += &format!("f {} {} {} {}\n", i * 2 + 1, j * 2 + 1, j * 2 + 2, i * 2 + 2);
    }
    let m = read("tube.obj", s);
    assert_eq!((m.positions.len(), m.edges.len()), (N * 2, N * 2));
    for (p, n) in m.positions.iter().zip(&m.normals) {
        assert!(p[0] * n[0] + p[1] * n[1] > 0.99);
    }
}

#[test]
fn thumbnail() {
    let image = raster::render(&read("a.stl", fixtures::stl()), 160, 120);
    assert_eq!(image.len(), 160 * 120 * 4);
    assert_eq!(image[(60 * 160 + 80) * 4 + 3], 255);
    assert_eq!(image[3], 0);
    let solid = image.iter().skip(3).step_by(4).filter(|&&a| a == 255).count();
    assert!((160 * 120 / 6..160 * 120 * 3 / 4).contains(&solid));
}

#[test]
fn large_concave_polygon() {
    // A comb: 1300 teeth, one unit wide and ten high, on a base that is one high.
    let teeth = 1300;
    let mut corners = vec![(0, -1), (2 * teeth, -1)];
    for i in (0..teeth).rev() {
        corners.extend([(2 * i + 2, 0), (2 * i + 1, 0), (2 * i + 1, 10), (2 * i, 10), (2 * i, 0)]);
    }
    corners.dedup();
    let mut obj: String = corners.iter().map(|(x, y)| format!("v {x} {y} 0\n")).collect();
    obj += "f";
    (1..=corners.len()).for_each(|i| obj += &format!(" {i}"));
    let m = read("a.obj", obj);
    let area: f64 = m
        .indices
        .chunks(3)
        .map(|t| {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.positions[i as usize].map(f64::from));
            ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / 2.0
        })
        .sum();
    near(area, f64::from(teeth) * 12.0, 1.0);
}

#[test]
fn amf_objects_and_constellations_with_the_same_number() {
    let mesh = "<mesh><vertices><vertex><coordinates><x>0</x><y>0</y><z>0</z></coordinates></vertex>\
                <vertex><coordinates><x>1</x><y>0</y><z>0</z></coordinates></vertex>\
                <vertex><coordinates><x>0</x><y>1</y><z>0</z></coordinates></vertex></vertices>\
                <volume><triangle><v1>0</v1><v2>1</v2><v3>2</v3></triangle></volume></mesh>";
    let instance = |x: i32| format!("<instance objectid=\"3\"><deltax>{x}</deltax></instance>");
    let amf = format!(
        "<amf><object id=\"1\">{mesh}</object><object id=\"2\">{mesh}</object><object id=\"3\">{mesh}</object>\
         <constellation id=\"1\">{}</constellation><constellation id=\"2\">{}</constellation></amf>",
        instance(5),
        instance(9)
    );
    assert_eq!(read("a.amf", amf).triangle_count(), 4); // 1, 2, and 3 in two places
}

#[test]
fn obj_lines_that_continue() {
    for end in [" \\\n", "\\\n", "\\\r\n"] {
        let m = read("a.obj", format!("v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1 2 3{end}4\n"));
        assert_eq!(m.triangle_count(), 2, "{end:?}");
    }
}
