use std::fmt::Write;

use scriptsaber_geometry::{build, build_mesh};
use scriptsaber_lang::open;

use super::support::{blade, reject};
use super::{assert_bounds, assert_closed_outward_faces, assert_vector_close, build_source, dot};

#[test]
fn cylinder_has_closed_outward_faces_and_a_wrapped_side_uv_seam() {
    let definition =
        open(b"blade { let cylinder = cylinder(10mm, 30mm) } grip {} trail {}").unwrap();
    let mesh = build(&definition);
    assert_bounds(&mesh, [[-10., -10., -15.], [10., 10., 15.]]);
    assert_eq!(mesh.positions.len(), 132);
    assert_eq!(mesh.normals.len(), 132);
    assert_eq!(mesh.uvs.len(), 132);
    assert_eq!(mesh.indices.len(), 384);
    let side = 66;
    for ring in 0..2 {
        assert_eq!(
            mesh.positions[side + ring],
            mesh.positions[mesh.positions.len() - 2 + ring]
        );
        assert_eq!(
            mesh.normals[side + ring],
            mesh.normals[mesh.normals.len() - 2 + ring]
        );
        assert_eq!(mesh.uvs[side + ring], [0.0, ring as f32]);
        assert_eq!(mesh.uvs[mesh.uvs.len() - 2 + ring], [1.0, ring as f32]);
    }
    assert_closed_outward_faces(&mesh);
}

#[test]
fn cone_has_one_cap_and_a_separate_apex_per_side_triangle() {
    let definition = open(b"blade { let part = cone(10mm, 30mm) } grip {} trail {}").unwrap();
    let mesh = build(&definition);
    assert_bounds(&mesh, [[-10., -10., -15.], [10., 10., 15.]]);
    assert_eq!(mesh.positions.len(), 98);
    assert_eq!(mesh.normals.len(), 98);
    assert_eq!(mesh.uvs.len(), 98);
    assert_eq!(mesh.indices.len(), 64 * 3);
    assert_eq!(mesh.positions[0], mesh.positions[32]);
    assert_eq!(mesh.normals[0], mesh.normals[32]);
    assert_eq!(mesh.uvs[0], [0.0, 0.0]);
    assert_eq!(mesh.uvs[32], [1.0, 0.0]);
    assert_eq!(mesh.positions[65], [0.0, 0.0, -0.015]);
    assert_eq!(mesh.uvs[65], [0.5, 0.5]);
    assert_eq!(mesh.uvs[66], [1.0, 0.5]);
    assert!(
        mesh.normals[65..]
            .iter()
            .all(|&normal| normal == [0.0, 0.0, -1.0])
    );
    let slope = 3.0f32 / 10.0f32.sqrt();
    let side_normal = mesh.normals[0];
    assert!((side_normal[0] - slope).abs() < 1e-6);
    assert_eq!(side_normal[1], 0.0);
    assert!((side_normal[2] - 1.0 / 10.0f32.sqrt()).abs() < 1e-6);
    for i in 0..32 {
        assert_eq!(mesh.positions[33 + i], [0.0, 0.0, 0.015]);
        let u = (i as f32 + 0.5) / 32.0;
        assert_eq!(mesh.uvs[33 + i], [u, 1.0]);
        let (ny, nx) = (u * std::f32::consts::TAU).sin_cos();
        let normal = mesh.normals[33 + i];
        assert!((normal[0] - slope * nx).abs() < 1e-6);
        assert!((normal[1] - slope * ny).abs() < 1e-6);
    }
    assert_closed_outward_faces(&mesh);
}

#[test]
fn round_primitives_close_their_seams_and_have_outward_unit_normals() {
    let definition = open(
        br#"
        blade {
            let ring = torus(30mm, 3mm, axialRadius = 12mm)
            let ball = sphere(10mm)
            let pipe = tube(12mm, 8mm, 30mm)
        }
        grip {} trail {}
    "#,
    )
    .unwrap();
    let meshes: Vec<_> = definition.meshes().iter().map(build_mesh).collect();
    for (mesh, (vertices, triangles, half_extent)) in meshes.iter().zip([
        (561, 1024, [33.0, 33.0, 12.0]),
        (559, 960, [10.0, 10.0, 10.0]),
        (260, 256, [12.0, 12.0, 15.0]),
    ]) {
        assert_eq!(mesh.positions.len(), vertices);
        assert_eq!(mesh.normals.len(), vertices);
        assert_eq!(mesh.uvs.len(), vertices);
        assert_eq!(mesh.indices.len(), triangles * 3);
        assert_bounds(mesh, [half_extent.map(|value| -value), half_extent]);
        assert_closed_outward_faces(mesh);
    }
    let [torus, sphere, tube] = meshes.as_slice() else {
        unreachable!()
    };
    let [nx, ny, nz] = torus.normals[2 * 33];
    assert!((nx - 4.0 / 17.0f32.sqrt()).abs() < 1e-6);
    assert_eq!(ny, 0.0);
    assert!((nz - 1.0 / 17.0f32.sqrt()).abs() < 1e-6);
    assert_eq!(torus.normals[8 * 33], [-1.0, 0.0, 0.0]);
    assert_eq!(torus.positions[0], torus.positions[16 * 33 + 32]);
    assert_eq!(torus.uvs[16 * 33 + 32], [1.0, 1.0]);
    for (&point, &normal) in sphere.positions.iter().zip(&sphere.normals) {
        assert!(dot(point, normal) > 0.00999);
    }
    assert_eq!(tube.normals[128], [1.0, 0.0, 0.0]);
    assert_eq!(tube.normals[194], [-1.0, 0.0, 0.0]);
    assert_eq!(tube.normals[0], [0.0, 0.0, -1.0]);
    assert_eq!(tube.normals[64], [0.0, 0.0, 1.0]);
    assert_eq!(tube.uvs[0], [1.0, 0.5]);
    assert!((tube.uvs[1][0] - (0.5 + 8.0 / 24.0)).abs() < 1e-6);
}

#[test]
fn primitive_arguments_support_names_and_scene_number_bindings() {
    let source = r#"
        param size = 10mm range(5mm, 15mm) step(1mm)
        blade {
            let half = size / 2
            let a = box(z = half, x = size, y = size)
            let b = cylinder(length = size, radius = half)
            let c = cone(half, length = size)
            let d = torus(tubeRadius = half, majorRadius = size)
            let e = sphere(radius = half)
            let f = tube(size, length = size, innerRadius = half)
        }
        grip {} trail {}
    "#;
    let definition = scriptsaber_lang::open_with_parameters(source.as_bytes(), &[0.012]).unwrap();
    for (mesh, extent) in definition.meshes().iter().zip([
        [6.0, 6.0, 3.0],
        [6.0; 3],
        [6.0; 3],
        [18.0, 18.0, 6.0],
        [6.0; 3],
        [12.0, 12.0, 6.0],
    ]) {
        assert_bounds(&build_mesh(mesh), [extent.map(|value| -value), extent]);
    }
}

#[test]
fn rejects_invalid_primitive_dimensions_and_argument_lists() {
    for (call, message) in [
        (
            "torus(3mm, 3mm)",
            "tubeRadius must be less than majorRadius",
        ),
        ("torus(3mm, 1mm, axialRadius = 0mm)", "positive"),
        ("sphere(-1mm)", "positive"),
        (
            "sphere(1000000000000000000000000000000000000000m)",
            "representable",
        ),
        (
            "tube(3mm, 4mm, 2mm)",
            "innerRadius must be less than outerRadius",
        ),
        ("tube(3mm, 1mm, 0mm)", "positive"),
        ("box(1mm, x = 2mm, z = 3mm)", "duplicate argument `x`"),
        (
            "cylinder(radius = 2mm, 3mm)",
            "positional arguments must precede",
        ),
        ("sphere(r = 2mm)", "unknown argument `r`"),
        (
            "tube(outerRadius = 3mm, length = 2mm)",
            "missing argument `innerRadius`",
        ),
    ] {
        let source = format!("blade {{ let part = {call} }} grip {{}} trail {{}}");
        reject(&source, message);
    }
}

#[test]
fn lathe_closes_stepped_profiles_in_either_direction_with_hard_shoulders() {
    let forward = "path2(5mm, -30mm).lineTo(5mm, -10mm).lineTo(10mm, -10mm).lineTo(10mm, 10mm)";
    let backward = "path2(10mm, 10mm).lineTo(10mm, -10mm).lineTo(5mm, -10mm).lineTo(5mm, -30mm)";
    for (profile, v) in [(forward, 20.0 / 45.0), (backward, 25.0 / 45.0)] {
        let mesh = build_source(&format!(
            "blade {{ let profile = {profile} let body = profile.lathe() }}"
        ));
        assert_closed_outward_faces(&mesh);
        assert_eq!(mesh.positions.len(), 8 * 33);
        let corners: Vec<_> = mesh
            .positions
            .iter()
            .enumerate()
            .filter_map(|(i, position)| (*position == [0.005, 0.0, -0.01]).then_some(i))
            .collect();
        assert_eq!(corners.len(), 4);
        for normal in [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0]] {
            for u in [0.0, 1.0] {
                assert!(corners.iter().any(|&i| mesh.normals[i] == normal
                    && mesh.uvs[i][0] == u
                    && (mesh.uvs[i][1] - v).abs() < 1e-6));
            }
        }
        for (r, z, sign) in [(0.005, -0.03, -1.0), (0.01, 0.01, 1.0)] {
            for (position, uv) in [([0.0, 0.0, z], [0.5, 0.5]), ([r, 0.0, z], [1.0, 0.5])] {
                assert!(mesh.positions.iter().enumerate().any(|(i, p)| {
                    *p == position && mesh.normals[i] == [0.0, 0.0, sign] && mesh.uvs[i] == uv
                }));
            }
        }
    }
}

#[test]
fn lathe_builds_pole_fans_and_shares_smoothed_cubic_rings() {
    let diamond = build_source(
        "blade {
        let profile = path2(0mm, 0mm).lineTo(10mm, 20mm).lineTo(0mm, 60mm)
        let tip = profile.lathe(segments = 2 * 2)
    }",
    );
    assert_closed_outward_faces(&diamond);
    assert_eq!(diamond.positions.len(), 18);
    assert_eq!(diamond.indices.len(), 24);
    for [x, y, z] in diamond.positions {
        assert!((x == 0.0 || y == 0.0) && (x.abs() + y.abs() == 0.01 || z != 0.02));
    }

    let source = "blade {
        let profile = path2(8mm, 0mm)
            .cubicTo(control1 = (8mm, 8mm), control2 = (14mm, 12mm), end = (14mm, 20mm), segments = 4)
        let body = profile.lathe(segments = 8)
    }";
    let mesh = build_source(source);
    assert_closed_outward_faces(&mesh);
    assert_eq!(mesh.positions.len(), 7 * 9);
    let full = format!("{source} grip {{}} trail {{}}");
    let scene = scriptsaber_lang::geometry_scene(full.as_bytes(), 3).unwrap();
    let profile = scene.section.unwrap().points_m;
    for pair in profile.windows(3) {
        let edge_normal = |a: [f32; 2], b: [f32; 2]| {
            let [dr, dz] = [b[0] - a[0], b[1] - a[1]];
            let length = dr.hypot(dz);
            [dz / length, -dr / length]
        };
        let [a, b] = [edge_normal(pair[0], pair[1]), edge_normal(pair[1], pair[2])];
        let [r, z] = [a[0] + b[0], a[1] + b[1]];
        let length = r.hypot(z);
        let matches: Vec<_> = mesh
            .positions
            .iter()
            .enumerate()
            .filter(|(i, p)| **p == [pair[1][0], 0.0, pair[1][1]] && mesh.uvs[*i][0] == 0.0)
            .collect();
        assert_eq!(matches.len(), 1);
        assert_vector_close(mesh.normals[matches[0].0], [r / length, 0.0, z / length]);
    }
}

#[test]
fn lathe_reports_profile_and_subdivision_errors_and_shares_the_vertex_budget() {
    for (profile, call, message) in [
        ("path2(1mm, 0mm)", "lathe()", "at least two"),
        (
            "path2(-1mm, 0mm).lineTo(1mm, 2mm)",
            "lathe()",
            "nonnegative",
        ),
        (
            "path2(0mm, 0mm).lineTo(0mm, 2mm)",
            "lathe()",
            "nonzero radius",
        ),
        (
            "path2(1mm, 0mm).lineTo(1mm, 0mm)",
            "lathe()",
            "identical points",
        ),
        (
            "path2(1mm, 0mm).lineTo(2mm, 0mm)",
            "lathe()",
            "nonzero area",
        ),
        (
            "path2(1mm, 0mm).lineTo(1mm, 2mm).lineTo(0mm, 2mm).close()",
            "lathe()",
            "open path2",
        ),
        (
            "path2(1mm, 0mm).lineTo(1mm, 2mm)",
            "extrude(10mm)",
            "closed path2",
        ),
        (
            "path2(1mm, 0mm).lineTo(1mm, 2mm)",
            "lathe(segments = 2)",
            "3..=64",
        ),
        (
            "path2(1mm, 0mm).lineTo(1mm, 2mm)",
            "lathe(segments = 4.5)",
            "integer",
        ),
        ("path2(1mm, 0mm).lineTo(1mm, 2mm)", "lathe(4)", "segments"),
    ] {
        let source = format!("blade {{ let profile = {profile} let body = profile.{call} }}");
        reject(&source, message);
    }
    let mut source = String::from("blade { let profile = path2(1mm, 0mm)");
    for i in 1..153 {
        write!(source, ".lineTo(1mm, {i}mm)").unwrap();
    }
    source.push_str(" let body = profile.lathe(segments = 64) }");
    assert_eq!(build_source(&source).positions.len(), 19_890);
    let over = source.replacen(" let body", ".lineTo(1mm, 153mm) let body", 1);
    let result = scriptsaber_lang::evaluate_geometry(over.as_bytes(), usize::MAX).unwrap();
    let halt = result.halt.unwrap();
    assert!(halt.diagnostic.message.contains("20000 live vertices"));
    assert_eq!(halt.operation.as_ref().unwrap().name, "lathe");
    assert!(halt.can_depend_on_path("blade.profile"));
    assert!(result.scene.meshes.is_empty());
}

#[test]
fn segmented_primitives_are_closed_and_use_the_requested_vertex_counts() {
    for (call, vertices, triangles) in [
        ("box(6mm, 8mm, 12mm, segments = 3)", 40, 28),
        ("cylinder(6mm, 8mm, segments = 3)", 16, 12),
        ("cone(6mm, 8mm, segments = 7)", 23, 14),
        ("tube(6mm, 2mm, 8mm, segments = 5)", 44, 40),
        ("sphere(6mm, rings = 3, segments = 3)", 14, 12),
        ("torus(6mm, 2mm, tubeSegments = 3, segments = 3)", 16, 18),
        (
            "torus(6mm, 2mm, axialRadius = 4mm, tubeSegments = 5, segments = 7)",
            48,
            70,
        ),
    ] {
        let source = blade(call);
        let mesh =
            build(&open(source.as_bytes()).unwrap_or_else(|error| panic!("{call}: {error}")));
        assert_eq!(mesh.positions.len(), vertices, "{call}");
        assert_eq!(mesh.indices.len(), 3 * triangles, "{call}");
        assert_closed_outward_faces(&mesh);
        if call.starts_with("box") {
            for z in [-0.006, -0.002, 0.002, 0.006] {
                assert!(mesh.positions.contains(&[-0.003, -0.004, z]));
            }
            assert_eq!(mesh.normals.iter().filter(|n| n[2] != 0.0).count(), 8);
        }
    }
}

#[test]
fn tessellation_arguments_require_named_integer_constants_in_range() {
    for (head, argument, min, max) in [
        ("box(2mm, 3mm, 4mm", "segments", 1, 64),
        ("cylinder(2mm, 3mm", "segments", 3, 64),
        ("cone(2mm, 3mm", "segments", 3, 64),
        ("tube(4mm, 2mm, 3mm", "segments", 3, 64),
        ("sphere(2mm", "segments", 3, 64),
        ("sphere(2mm", "rings", 3, 32),
        ("torus(4mm, 2mm", "segments", 3, 64),
        ("torus(4mm, 2mm", "tubeSegments", 3, 32),
    ] {
        for count in [
            (min - 1).to_string(),
            (max + 1).to_string(),
            "4.25".into(),
            "5mm".into(),
        ] {
            let source = format!(
                "blade {{ let body = {head}, {argument} = {count}) }} grip {{}} trail {{}}"
            );
            let error = open(source.as_bytes()).unwrap_err();
            assert!(
                error
                    .message
                    .contains(&format!("{argument} must be an integer in {min}..={max}")),
                "{source}: {error}"
            );
        }
        let source = format!(
            "let count = {max} / 2\nblade {{ let body = {head}, {argument} = count * 2) }} grip {{}} trail {{}}"
        );
        assert!(open(source.as_bytes()).is_ok(), "{source}");
    }
    for call in [
        "box(2mm, 3mm, 4mm, 3)",
        "sphere(2mm, segments = 4, segments = 3)",
        "torus(4mm, 2mm, tubeSegments = 4, 3)",
    ] {
        let source = blade(call);
        assert!(open(source.as_bytes()).is_err(), "{call}");
    }
}

#[test]
fn vertex_budget_counts_and_releases_segmented_meshes() {
    let mut source = String::from("blade {");
    for index in 0..9 {
        source.push_str(&format!(
            " let mesh{index} = torus(4mm, 2mm, segments = 64, tubeSegments = 32)"
        ));
    }
    let tenth = " let extra = torus(4mm, 2mm, segments = 64, tubeSegments = 32)";
    let error = open(format!("{source}{tenth} }} grip {{}} trail {{}}").as_bytes()).unwrap_err();
    assert!(error.message.contains("20000 live vertices"));
    let success = format!("{source} delete mesh0 {tenth} }} grip {{}} trail {{}}");
    assert_eq!(open(success.as_bytes()).unwrap().meshes().len(), 9);
}
