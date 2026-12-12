use std::collections::HashMap;

use scriptsaber_core::{GeometryChange, geometry_steps, open};
use scriptsaber_geometry::{build, build_handle};
use scriptsaber_model::{BladeColor, Mesh, MeshMaterial};

const SAMPLE: &str = include_str!("fixtures/etched-blade.scriptsaber");
const CONCAVE: &str = "path2(1mm, 1mm).lineTo(4mm, 1mm).lineTo(4mm, 2mm)\
    .lineTo(2mm, 2mm).lineTo(2mm, 4mm).lineTo(1mm, 4mm).close()";

#[test]
fn etched_sample_builds_the_cubic_section_with_a_smaller_tip() {
    let definition = open(SAMPLE.as_bytes()).unwrap();
    let mesh = build(&definition);
    assert_eq!(mesh, build(&open(SAMPLE.as_bytes()).unwrap()));
    assert_eq!(mesh.positions.len(), 156);
    assert_eq!(mesh.indices.len(), 300);
    assert_eq!(
        definition.material(),
        MeshMaterial {
            color: BladeColor::FixedSrgb([0xA4, 0xAD, 0xB9]),
            emission: 1.15,
            ..MeshMaterial::default()
        }
    );
    assert!(build_handle(&definition).is_none());
    let root = ring_bounds(&mesh, 0.0);
    let tip = ring_bounds(&mesh, 0.7);
    assert_eq!(root, [[-0.02, -0.005], [0.02, 0.006]]);
    assert_eq!(tip, root.map(|point| point.map(|value| value * 0.15)));

    // The peak is on the cubic, between the endpoints and control points.
    assert!(mesh.positions.contains(&[0.0, 0.006, 0.0]));
    let side_normals = |position| {
        mesh.positions
            .iter()
            .zip(&mesh.normals)
            .filter_map(|(point, normal)| {
                (*point == position && normal[2].abs() != 1.0).then_some(*normal)
            })
            .collect::<Vec<_>>()
    };
    let smooth = side_normals([0.0, 0.006, 0.0]);
    let hard = side_normals([0.0, -0.005, 0.0]);
    assert_eq!(smooth.len(), 2);
    assert_eq!(smooth[0], smooth[1]);
    assert_eq!(hard.len(), 2);
    assert_ne!(hard[0], hard[1]);
    assert_closed_and_outward(&mesh);
}

#[test]
fn omitted_scale_is_straight_and_an_offset_concave_section_keeps_its_area() {
    let straight = blade(CONCAVE, "");
    let explicit = blade(CONCAVE, ", endScale = 1, segments = 1");
    let mesh = build(&open(straight.as_bytes()).unwrap());
    assert_eq!(mesh, build(&open(explicit.as_bytes()).unwrap()));
    assert_eq!(mesh.positions.len(), 36);
    assert_eq!(mesh.indices.len(), 60);
    assert_eq!(ring_bounds(&mesh, 0.0), [[0.001, 0.001], [0.004, 0.004]]);
    assert_eq!(ring_bounds(&mesh, 0.7), ring_bounds(&mesh, 0.0));
    assert_closed_and_outward(&mesh);

    let tapered = blade(CONCAVE, ", endScale = 0.25");
    let mesh = build(&open(tapered.as_bytes()).unwrap());
    assert_eq!(
        ring_bounds(&mesh, 0.7),
        [[0.00025, 0.00025], [0.001, 0.001]]
    );
    for (z, expected_area) in [(0.0, 5e-6), (0.7, 5e-6 / 16.0)] {
        let area: f64 = triangles(&mesh)
            .filter(|&(_, [a, b, c])| a[2] == z && b[2] == z && c[2] == z)
            .map(|(_, [a, b, c])| cross(difference(b, a), difference(c, a))[2].abs() / 2.0)
            .sum();
        assert!((area - expected_area).abs() < 1e-12, "{area}");
    }
    assert_closed_and_outward(&mesh);
}

#[test]
fn rejects_sections_and_scales_that_cannot_produce_the_requested_solid() {
    for profile in [
        "path2(0mm, 0mm).lineTo(1mm, 1mm).close()",
        "path2(0mm, 0mm).lineTo(1mm, 1mm).lineTo(2mm, 2mm).close()",
        "path2(0mm, 0mm).lineTo(1mm, 1mm).lineTo(0mm, 1mm).lineTo(1mm, 0mm).close()",
        "path2(0mm, 0mm).lineTo(1mm, 0mm).lineTo(0mm, 1mm).lineTo(0mm, 0mm).lineTo(0mm, 0mm).close()",
    ] {
        let source = blade(profile, "");
        let error = open(source.as_bytes()).unwrap_err();
        assert!(error.message.contains("simple section"), "{error}");
        assert_eq!(error.byte_offset, source.find("path2").unwrap());
    }

    for (scale, message) in [
        ("0", "greater than 0 and at most 1"),
        ("-0.5", "unitless decimal"),
        ("1.00000000000000001", "greater than 0 and at most 1"),
        ("0.15mm", "unitless decimal"),
        (
            "0.00000000000000000000000000000000000000000001",
            "tip section unrepresentable",
        ),
    ] {
        let source = blade(CONCAVE, &format!(", endScale = {scale}"));
        let error = open(source.as_bytes()).unwrap_err();
        assert!(error.message.contains(message), "{scale}: {error}");
        assert_eq!(
            error.byte_offset,
            source.find("endScale = ").unwrap() + "endScale = ".len()
        );
    }
}

#[test]
fn resolves_named_values_in_source_order() {
    let source = SAMPLE
        .replace("let section", "let outline")
        .replace("section.extrude", "outline.extrude");
    let definition = open(source.as_bytes()).unwrap();
    assert_eq!(build(&definition), build(&open(SAMPLE.as_bytes()).unwrap()));

    let (material, blade) = SAMPLE.split_once("blade {").unwrap();
    for (source, message) in [
        (
            format!("blade {{{blade}\n{material}"),
            "unknown material `etchedSteel`",
        ),
        (
            SAMPLE.replace("section.extrude", "future.extrude"),
            "expected section `section`",
        ),
        (
            SAMPLE.replace("let body", "let section"),
            "duplicate name `section`",
        ),
        (
            SAMPLE.replace(".close()", ""),
            "extrude requires a closed path2",
        ),
    ] {
        let error = open(source.as_bytes()).unwrap_err();
        assert!(error.message.contains(message), "{error}");
    }
}

fn blade(path: &str, scale_argument: &str) -> String {
    format!(
        "blade {{ let section = {path}\nlet body = section.extrude(700mm{scale_argument}) }}\ngrip {{}}\ntrail {{}}"
    )
}

fn ring_bounds(mesh: &Mesh, depth: f32) -> [[f32; 2]; 2] {
    let mut min = [f32::INFINITY; 2];
    let mut max = [f32::NEG_INFINITY; 2];
    for &[x, y, z] in &mesh.positions {
        if z == depth {
            min = [min[0].min(x), min[1].min(y)];
            max = [max[0].max(x), max[1].max(y)];
        }
    }
    [min, max]
}

fn triangles(mesh: &Mesh) -> impl Iterator<Item = ([usize; 3], [[f32; 3]; 3])> {
    let (triangles, remainder) = mesh.indices.as_chunks::<3>();
    assert!(remainder.is_empty());
    triangles.iter().map(|triangle| {
        let indices = triangle.map(|index| index as usize);
        (indices, indices.map(|index| mesh.positions[index]))
    })
}

fn assert_closed_and_outward(mesh: &Mesh) {
    assert_eq!(mesh.positions.len(), mesh.normals.len());
    assert_eq!(mesh.positions.len(), mesh.uvs.len());
    for uv in &mesh.uvs {
        assert!(uv.iter().all(|value| (0.0..=1.0).contains(value)));
    }

    let mut edges = HashMap::new();
    for (indices, [a, b, c]) in triangles(mesh) {
        let face_normal = cross(difference(b, a), difference(c, a));
        for index in indices {
            let normal = mesh.normals[index].map(f64::from);
            assert!((dot(normal, normal) - 1.0).abs() < 1e-6);
            assert!(dot(face_normal, normal) > 0.0);
        }
        for (start, end) in [(a, b), (b, c), (c, a)] {
            let [start, end] = [start, end].map(|point| point.map(f32::to_bits));
            let (edge, direction) = if start < end {
                ((start, end), 0)
            } else {
                ((end, start), 1)
            };
            edges.entry(edge).or_insert([0, 0])[direction] += 1;
        }
    }
    // Cap/side normals require separate vertices. Weld by position to check closure.
    assert!(edges.values().all(|counts| *counts == [1, 1]));
}

fn difference(a: [f32; 3], b: [f32; 3]) -> [f64; 3] {
    std::array::from_fn(|axis| f64::from(a[axis]) - f64::from(b[axis]))
}

fn cross([ax, ay, az]: [f64; 3], [bx, by, bz]: [f64; 3]) -> [f64; 3] {
    [ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|axis| a[axis] * b[axis]).sum()
}

#[test]
fn extrude_segments_subdivide_only_the_sides_and_interpolate_taper_and_uvs() {
    let source = blade(CONCAVE, ", segments = 1 + 3, endScale = 0.25");
    let mesh = build(&open(source.as_bytes()).unwrap());
    let n = 6;
    assert_eq!(mesh.positions.len(), n * (2 + 2 * 5));
    assert_eq!(mesh.indices.len(), 3 * (2 * (n - 2) + 2 * 4 * n));
    assert_eq!(
        mesh.normals.iter().filter(|n| n[2].abs() == 1.0).count(),
        2 * n
    );
    for (i, z) in [0.0, 0.175, 0.35, 0.525, 0.7].into_iter().enumerate() {
        let factor = 1.0 - i as f32 * 0.1875;
        let expected = [[0.001, 0.001], [0.004, 0.004]].map(|p| p.map(|v| v * factor));
        assert_eq!(ring_bounds(&mesh, z), expected);
        for (index, position) in mesh.positions.iter().enumerate().skip(2 * n) {
            if position[2] == z {
                assert_eq!(mesh.uvs[index][1], i as f32 / 4.0);
            }
        }
    }
    assert_closed_and_outward(&mesh);
}

#[test]
fn cubic_segments_control_sampling_and_enforce_the_section_point_limit() {
    let profile = "path2(0mm, 0mm)
        .cubicTo(control1 = (0mm, -4mm), control2 = (8mm, -4mm), end = (8mm, 0mm), segments = 3 * 2)
        .lineTo(8mm, 4mm).lineTo(0mm, 4mm).close()";
    let source = blade(profile, "");
    let steps = geometry_steps(source.as_bytes()).unwrap();
    assert!(matches!(
        steps[1].change,
        GeometryChange::Section { points: 7, .. }
    ));
    let mesh = build(&open(source.as_bytes()).unwrap());
    assert_eq!(mesh.positions.len(), 9 * 6);
    assert!(mesh.positions.contains(&[0.004, -0.003, 0.0]));
    assert_closed_and_outward(&mesh);

    let mut near_limit = String::from("path2(0mm, 0mm)");
    for i in 1..=501 {
        near_limit.push_str(&format!(".lineTo({i}mm, {}mm)", i * i));
    }
    let curve = ".cubicTo(control1 = (500mm, 251001mm), control2 = (490mm, 251001mm), end = (480mm, 251001mm), segments = ";
    let at_limit = blade(&format!("{near_limit}{curve}10).close()"), "");
    assert!(open(at_limit.as_bytes()).is_ok());
    let over_limit = blade(&format!("{near_limit}{curve}11).close()"), "");
    let error = open(over_limit.as_bytes()).unwrap_err();
    assert!(error.message.contains("at most 512 sampled points"));
}

#[test]
fn path_and_extrude_only_accept_in_range_integer_subdivisions() {
    let curve =
        "path2(0mm, 0mm).cubicTo(control1 = (0mm, -2mm), control2 = (8mm, -2mm), end = (8mm, 0mm)";
    for count in ["1", "65", "2.5", "2mm"] {
        let source = blade(&format!("{curve}, segments = {count}).close()"), "");
        assert!(
            open(source.as_bytes())
                .unwrap_err()
                .message
                .contains("integer in 2..=64")
        );
    }
    for count in ["0", "65", "1.5", "2mm"] {
        let source = blade(CONCAVE, &format!(", segments = {count}"));
        assert!(
            open(source.as_bytes())
                .unwrap_err()
                .message
                .contains("integer in 1..=64")
        );
    }
    let source = blade(CONCAVE, ", segments = 1, segments = 3");
    assert!(
        open(source.as_bytes())
            .unwrap_err()
            .message
            .contains("duplicate")
    );
}
