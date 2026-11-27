use std::collections::HashMap;

use scriptsaber_core::{BladeColor, BladeMaterial, Mesh, build, build_handle, open};

const SAMPLE: &str = include_str!("../examples/etched-blade.scriptsaber");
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
        BladeMaterial {
            color: BladeColor::FixedSrgb([0xA4, 0xAD, 0xB9]),
            emission: 1.15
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
    let explicit = blade(CONCAVE, ", endScale = 1");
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
fn resolves_named_values_in_source_order_and_accepts_a_box_handle() {
    let source = SAMPLE
        .replace("let section", "let outline")
        .replace("section.extrude", "outline.extrude");
    let prefixed =
        format!("saber 0.0\n{source}\nhandle {{ box {{ size = (25mm, 20mm, 150mm) }} }}");
    let definition = open(prefixed.as_bytes()).unwrap();
    assert_eq!(build(&definition), build(&open(SAMPLE.as_bytes()).unwrap()));
    assert_eq!(definition.handle_material(), Some(BladeMaterial::default()));
    let handle = build_handle(&definition).unwrap();
    assert_eq!(
        ring_bounds(&handle, -0.15),
        [[-0.0125, -0.01], [0.0125, 0.01]]
    );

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
            "expected `.lineTo`, `.cubicTo`, or `.close`",
        ),
    ] {
        let error = open(source.as_bytes()).unwrap_err();
        assert!(error.message.contains(message), "{error}");
    }
}

fn blade(path: &str, scale_argument: &str) -> String {
    format!("blade {{ let section = {path}\nlet body = section.extrude(700mm{scale_argument}) }}")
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
