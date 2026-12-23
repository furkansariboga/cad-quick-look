mod fixtures;

use cad_core::camera::{Camera, StandardView, Vec3};
use cad_core::{load_bytes, LoadOptions};
use std::path::Path;

const VIEWS: [StandardView; 7] = [
    StandardView::Iso,
    StandardView::Front,
    StandardView::Back,
    StandardView::Left,
    StandardView::Right,
    StandardView::Top,
    StandardView::Bottom,
];

#[track_caller]
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} is not {b}");
}
#[track_caller]
fn same(a: Vec3, b: Vec3) {
    (0..3).for_each(|k| near(a[k], b[k]));
}
fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn camera(view: StandardView) -> Camera {
    let mut c = Camera::default();
    c.set_viewport(800.0, 600.0);
    c.set_model([2.0, 3.0, 4.0], false);
    c.set_standard_view(view);
    c
}
fn corners() -> impl Iterator<Item = Vec3> {
    (0..8).map(|i| [if i & 1 == 0 { 1.0 } else { -1.0 }, if i & 2 == 0 { 1.5 } else { -1.5 }, if i & 4 == 0 { 2.0 } else { -2.0 }])
}

#[test]
fn standard_views_show_everything() {
    for view in VIEWS {
        let c = camera(view);
        let fill = corners().map(|p| c.project(p)).map(|(x, y)| (x.abs() / 400.0).max(y.abs() / 300.0)).fold(0.0, f64::max);
        assert!(fill > 0.7 && fill < 1.0, "{view:?}: {fill}");
    }
}

#[test]
fn standard_views_look_the_right_way() {
    let c = camera(StandardView::Front);
    same(c.right(), [1.0, 0.0, 0.0]);
    same(c.up(), [0.0, 0.0, 1.0]);
    same(c.back(), [0.0, -1.0, 0.0]);
    same(camera(StandardView::Top).up(), [0.0, 1.0, 0.0]);
    same(camera(StandardView::Top).back(), [0.0, 0.0, 1.0]);
    same(camera(StandardView::Right).back(), [1.0, 0.0, 0.0]);
    let mut c = camera(StandardView::Front);
    c.set_model([2.0, 3.0, 4.0], true);
    c.set_standard_view(StandardView::Front);
    same(c.up(), [0.0, 1.0, 0.0]);
    same(c.back(), [0.0, 0.0, 1.0]);
}

#[test]
fn zoom_keeps_the_point_under_the_pointer() {
    let mut c = camera(StandardView::Iso);
    let p = [0.3, 0.2, 0.9];
    let (x, y) = c.project(p);
    let before = c.points_per_unit();
    c.zoom(3.0, x, y);
    near(c.project(p).0, x);
    near(c.project(p).1, y);
    near(c.points_per_unit(), before * 3.0);
    c.zoom(1e9, 0.0, 0.0);
    assert!(c.magnification() < 2001.0);
    c.zoom(1e-12, 0.0, 0.0);
    assert!(c.magnification() > 0.099);
}

#[test]
fn pan_follows_the_pointer() {
    let mut c = camera(StandardView::Iso);
    c.pan(30.0, -20.0);
    near(c.project([0.0; 3]).0, 30.0);
    near(c.project([0.0; 3]).1, -20.0);
    c.pan(1e9, 1e9);
    assert!(c.project([0.0; 3]).0 < 2000.0);
}

#[test]
fn rotation_drags_the_surface() {
    let front = [0.0, -1.5, 0.0];
    let mut c = camera(StandardView::Front);
    c.rotate(10.0, 0.0, [0.0; 3]);
    assert!(c.project(front).0 > 0.0);
    near(c.project(front).1, 0.0);
    let mut c = camera(StandardView::Front);
    c.rotate(0.0, 10.0, [0.0; 3]);
    assert!(c.project(front).1 > 0.0);
    near(c.project(front).0, 0.0);
}

#[test]
fn the_vertical_axis_stays_vertical() {
    let mut c = camera(StandardView::Front);
    c.rotate(150.0, 130.0, [0.0; 3]);
    near(c.right()[2], 0.0);
    c.rotate(0.0, 300.0, [0.0; 3]);
    assert!(c.up()[2] < 0.0); // upside down
    c.rotate(-77.0, 12.0, [0.0; 3]);
    near(c.right()[2], 0.0);
}

#[test]
fn the_pivot_does_not_move() {
    let mut c = camera(StandardView::Iso);
    let pivot = [1.0, 1.5, -2.0];
    c.zoom(4.0, 50.0, 50.0);
    let before = c.project(pivot);
    c.rotate(80.0, -35.0, pivot);
    near(c.project(pivot).0, before.0);
    near(c.project(pivot).1, before.1);
}

#[test]
fn roll_turns_counterclockwise() {
    let mut c = camera(StandardView::Front);
    c.roll(std::f64::consts::FRAC_PI_2);
    near(c.project([1.0, 0.0, 0.0]).0, 0.0);
    assert!(c.project([1.0, 0.0, 0.0]).1 > 0.0);
    // Rotation still follows the pointer.
    c.rotate(10.0, 0.0, [0.0; 3]);
    assert!(c.project([0.0, -1.5, 0.0]).0 > 0.0);
    near(c.project([0.0, -1.5, 0.0]).1, 0.0);
}

#[test]
fn a_long_session_stays_exact_and_unclipped() {
    let mut c = camera(StandardView::Iso);
    for _ in 0..20000 {
        c.rotate(3.1, -1.7, [0.1, 0.2, 0.3]);
        c.roll(0.01);
    }
    near(dot(c.right(), c.up()), 0.0);
    near(dot(c.back(), c.back()), 1.0);
    for p in corners() {
        let e = c.eye();
        let depth = dot([e[0] - p[0], e[1] - p[1], e[2] - p[2]], c.back());
        assert!(depth > c.near() && depth < c.far());
    }
}

#[test]
fn resizing() {
    let mut c = camera(StandardView::Iso);
    c.zoom(2.0, 0.0, 0.0);
    let scale = c.points_per_unit();
    c.set_viewport(500.0, 900.0);
    near(c.points_per_unit(), scale);
    c.fit();
    c.set_viewport(200.0, 900.0);
    assert!(corners().all(|p| c.project(p).0.abs() < 100.0));
}

#[test]
fn nonsense_is_ignored() {
    let mut c = camera(StandardView::Iso);
    let before = (c.quaternion(), c.eye(), c.half_height());
    c.zoom(0.0, 0.0, 0.0);
    c.zoom(-1.0, 0.0, 0.0);
    c.zoom(f64::NAN, 0.0, 0.0);
    c.zoom(2.0, f64::NAN, 0.0);
    c.pan(f64::NAN, 0.0);
    c.rotate(f64::INFINITY, 0.0, [0.0; 3]);
    c.roll(f64::NAN);
    c.set_viewport(0.0, 0.0);
    assert_eq!(before, (c.quaternion(), c.eye(), c.half_height()));
}

#[test]
fn picking() {
    let m = load_bytes(fixtures::stl(), Path::new("a.stl"), &LoadOptions::default()).unwrap();
    let mut c = camera(StandardView::Front);
    let hit = c.pick(&m, 5.0, 9.0).unwrap();
    near(hit[1], -1.5);
    near(c.project(hit).0, 5.0);
    near(c.project(hit).1, 9.0);
    assert!(c.pick(&m, 399.0, 299.0).is_none());
    assert_eq!(c.pivot(&m, 5.0, 9.0), [0.0; 3]);
    c.zoom(5.0, 0.0, 0.0);
    near(c.pivot(&m, 5.0, 9.0)[1], -1.5);
}

#[test]
fn long_part_seen_from_its_end_can_be_enlarged() {
    for width in [900.0, 300.0] {
        for size in [[3000.0, 1.0, 1.0], [1.0, 3000.0, 1.0], [1.0, 1.0, 3000.0]] {
            for view in VIEWS {
                let mut c = Camera::default();
                c.set_viewport(width, 640.0);
                c.set_model(size, false);
                c.set_standard_view(view);
                let before = c.half_height();
                (0..12).for_each(|_| c.zoom(1.4, 0.0, 0.0));
                near(before / c.half_height(), 1.4f64.powi(12));
            }
        }
    }
}
