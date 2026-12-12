use std::collections::HashMap;
use std::fmt::Write;

use scriptsaber_core::{evaluate_geometry, open};
use scriptsaber_geometry::{build, build_handle, build_mesh};
use scriptsaber_model::{BladeColor, Mesh, MeshKind, MeshMaterial};

const ETCHED: &[u8] = include_bytes!("fixtures/etched-saber.scriptsaber");

#[test]
fn blade_and_grip_share_the_live_vertex_budget() {
    let mut source = String::from("blade {");
    for (name, points) in [("large", 500), ("small", 317)] {
        write!(source, " let {name} = path2(0mm, 0mm)").unwrap();
        for i in 1..points {
            write!(source, ".lineTo({i}mm, {}mm)", i * i).unwrap();
        }
        source.push_str(".close()");
    }
    for i in 0..6 {
        write!(source, " let mesh{i} = large.extrude(1mm)").unwrap();
    }
    source.push_str(" let smallMesh = small.extrude(1mm) } grip { let tip = cone(1mm, 1mm)");

    let complete = format!("{source} }} trail {{}}");
    let definition = open(complete.as_bytes()).unwrap();
    let counts: Vec<_> = definition
        .meshes()
        .iter()
        .map(|mesh| build_mesh(mesh).positions.len())
        .collect();
    assert_eq!(counts, [3000, 3000, 3000, 3000, 3000, 3000, 1902, 98]);
    assert_eq!(counts.iter().sum::<usize>(), 20_000);

    for spare in [
        "cone(1mm, 1mm)",
        "torus(3mm, 1mm)",
        "sphere(1mm)",
        "tube(3mm, 2mm, 1mm)",
    ] {
        let overflow = format!("{source} let spare = {spare} }} trail {{}}");
        let error = open(overflow.as_bytes()).unwrap_err();
        assert!(error.message.contains("20000 live vertices"), "{error}");
        assert_eq!(error.byte_offset, overflow.rfind(spare).unwrap());
    }

    let replaced = format!("{source} delete tip let spare = cone(1mm, 1mm) }} trail {{}}");
    let definition = open(replaced.as_bytes()).unwrap();
    assert_eq!(definition.meshes().len(), 8);
    assert_eq!(definition.meshes().last().unwrap().name(), "spare");
}

#[test]
fn etched_saber_has_ordered_named_meshes_with_individual_materials_and_bounds() {
    let definition = open(ETCHED).unwrap();
    let expected = [
        (
            "body",
            MeshKind::Blade,
            [0x28, 0x63, 0xAD],
            1.0,
            [[-20., -5., 0.], [20., 6., 700.]],
        ),
        (
            "rib",
            MeshKind::Blade,
            [0x27, 0x5D, 0x88],
            1.5,
            [[-1.5, 5.5, 10.], [1.5, 8.5, 690.]],
        ),
        (
            "handle",
            MeshKind::Grip,
            [0x46, 0x53, 0x69],
            1.0,
            [[-20., -20., -150.], [20., 20., 0.]],
        ),
        (
            "collar",
            MeshKind::Grip,
            [0xC7, 0xA6, 0x7A],
            1.0,
            [[-22., -22., -10.], [22., 22., -2.]],
        ),
    ];
    assert_eq!(definition.meshes().len(), expected.len());
    for (mesh, (name, kind, rgb, emission, bounds)) in definition.meshes().iter().zip(expected) {
        assert_eq!((mesh.name(), mesh.kind()), (name, kind));
        assert_eq!(mesh.material().color, BladeColor::FixedSrgb(rgb));
        assert_eq!(mesh.material().emission, emission);
        assert_bounds(&build_mesh(mesh), bounds);
    }
    let [body, _, handle, _] = definition.meshes() else {
        unreachable!();
    };
    assert_eq!(build(&definition), build_mesh(body));
    assert_eq!(build_handle(&definition), Some(build_mesh(handle)));
    assert_eq!(definition.material(), body.material());
    assert_eq!(definition.handle_material(), Some(handle.material()));
}

#[test]
fn evaluates_meshes_and_operations_in_source_order() {
    let source = br#"
        let context = #FF0000
        let paint = material().color(context).emission(2)
        grip { let main = box(2mm, 4mm, 6mm) }
        blade {
            let guide = box(1mm, 1mm, 1mm)
            let first = box(2mm, 4mm, 6mm).move(z = -3mm, x = +10mm).move(y = 3mm, x = -2mm)
                .color(context.playerColor).emission(0).material(paint)
            let second = box(2mm, 4mm, 6mm).material(paint).color(context . playerColor).emission(0)
            delete guide
            let guide = box(1mm, 1mm, 1mm).material(paint)
        }
        trail {}
    "#;
    let definition = open(source).unwrap();
    let [grip, first, second, guide] = definition.meshes() else {
        panic!("expected four surviving meshes");
    };
    assert_eq!(
        [grip.name(), first.name(), second.name(), guide.name()],
        ["main", "first", "second", "guide"]
    );
    assert_bounds(&build_mesh(grip), [[-1., -2., -3.], [1., 2., 3.]]);
    assert_bounds(&build_mesh(first), [[7., 1., -6.], [9., 5., 0.]]);
    assert_eq!(first.material(), fixed([255, 0, 0], 2.0));
    assert_eq!(
        second.material(),
        MeshMaterial {
            color: BladeColor::PlayerColor,
            emission: 0.0,
            ..MeshMaterial::default()
        }
    );
    assert_eq!(guide.material(), first.material());
    assert_eq!(build(&definition), build_mesh(first));
    assert_eq!(build_handle(&definition), Some(build_mesh(grip)));
}

#[test]
fn a_closed_path_can_be_extruded_again_and_moved_independently() {
    let source = br#"
        blade {
            let p = path2(0mm, 0mm).lineTo(3mm, 0mm).lineTo(0mm, 4mm).close()
            let first = p.extrude(10mm).move(x = -5mm, z = 1cm)
            let second = p.extrude(20mm, endScale = 0.5)
        }
        grip {}
        trail {}
    "#;
    let definition = open(source).unwrap();
    let [first, second] = definition.meshes() else {
        panic!("expected both extrusions");
    };
    assert_bounds(&build_mesh(first), [[-5., 0., 10.], [-2., 4., 20.]]);
    assert_bounds(&build_mesh(second), [[0., 0., 0.], [3., 4., 20.]]);
}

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
    let analysis = scriptsaber_core::analysis::analyze(source);
    assert!(
        analysis.diagnostics().is_empty(),
        "{:?}",
        analysis.diagnostics()
    );
    let definition = scriptsaber_core::open_with_parameters(source.as_bytes(), &[0.012]).unwrap();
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
        let error = open(source.as_bytes()).unwrap_err();
        assert!(error.message.contains(message), "{call}: {error}");
    }
}

#[test]
fn rotations_follow_fixed_axes_and_use_the_saber_origin_or_current_center() {
    let source = br#"
        param quarter = 90deg range(0deg, 180deg) step(15deg)
        blade {
            let half = quarter / 2
            let base = cone(10mm, 30mm)
            let before = cone(10mm, 30mm).move(x = 20mm).rotate(z = 450deg)
            let after = cone(10mm, 30mm).rotate(z = half * 2).move(x = 20mm)
            let centered = cone(10mm, 30mm).move(x = 20mm).rotate(pivot = center, z = 90deg)
            let fixed = cone(10mm, 30mm).rotate(z = quarter, x = quarter, y = quarter)
            let separate = cone(10mm, 30mm).rotate(x = quarter).rotate(y = quarter).rotate(z = quarter)
            let reverse = cone(10mm, 30mm).rotate(z = quarter).rotate(y = quarter).rotate(x = quarter)
        }
        grip {}
        trail {}
    "#;
    let definition = open(source).unwrap();
    let meshes: Vec<_> = definition.meshes().iter().map(build_mesh).collect();
    let [base, before, after, centered, fixed, separate, reverse] = meshes.as_slice() else {
        panic!("expected all seven meshes");
    };
    assert_eq!(before.positions[65], [0.0, 0.020, -0.015]);
    assert_eq!(before.positions[0], [0.0, 0.030, -0.015]);
    assert_eq!(after.positions[65], [0.020, 0.0, -0.015]);
    assert_eq!(after.positions[0], [0.020, 0.010, -0.015]);
    assert_eq!(centered, after);
    assert_eq!(
        before.normals[0],
        [0.0, base.normals[0][0], base.normals[0][2]]
    );
    assert_eq!(fixed, separate);
    assert_eq!(fixed.positions[33], [0.015, 0.0, 0.0]);
    assert_eq!(fixed.positions[0], [-0.015, 0.0, -0.010]);
    assert_eq!(reverse.positions[0], [-0.015, 0.0, 0.010]);
    assert_eq!(fixed.normals[65], [-1.0, 0.0, 0.0]);
    for rotated in [before, fixed, reverse] {
        assert_eq!(rotated.uvs, base.uvs);
        assert_eq!(rotated.indices, base.indices);
        assert_closed_outward_faces(rotated);
    }
}

fn assert_closed_outward_faces(mesh: &Mesh) {
    let mut edges = HashMap::new();
    for &triangle in mesh.indices.as_chunks::<3>().0 {
        let triangle = triangle.map(|index| index as usize);
        let [a, b, c] = triangle.map(|index| mesh.positions[index]);
        let [ux, uy, uz] = difference(b, a);
        let [vx, vy, vz] = difference(c, a);
        let cross = [uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx];
        for index in triangle {
            let normal = mesh.normals[index];
            assert!((dot(normal, normal) - 1.0).abs() < 1e-6);
            assert!(dot(cross, normal) > 0.0);
            assert!(
                mesh.uvs[index]
                    .iter()
                    .all(|value| (0.0..=1.0).contains(value))
            );
        }
        for (start, end) in [(a, b), (b, c), (c, a)] {
            let [start, end] =
                [start, end].map(|point| point.map(|coordinate| (coordinate + 0.0).to_bits()));
            let (edge, direction) = if start < end {
                ((start, end), 0)
            } else {
                ((end, start), 1)
            };
            edges.entry(edge).or_insert([0, 0])[direction] += 1;
        }
    }
    assert!(edges.values().all(|counts| *counts == [1, 1]));
}

fn build_source(source: &str) -> Mesh {
    let full = format!("{source} grip {{}} trail {{}}");
    build(&open(full.as_bytes()).unwrap_or_else(|error| panic!("{source}: {error}")))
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
    let scene = scriptsaber_core::geometry_scene(full.as_bytes(), 3).unwrap();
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
        let error = open(source.as_bytes()).unwrap_err();
        assert!(error.message.contains(message), "{source}: {error}");
    }
    let mut source = String::from("blade { let profile = path2(1mm, 0mm)");
    for i in 1..153 {
        write!(source, ".lineTo(1mm, {i}mm)").unwrap();
    }
    source.push_str(" let body = profile.lathe(segments = 64) }");
    assert_eq!(build_source(&source).positions.len(), 19_890);
    let over = source.replacen(" let body", ".lineTo(1mm, 153mm) let body", 1);
    let result = scriptsaber_core::evaluate_geometry(over.as_bytes(), usize::MAX).unwrap();
    let halt = result.halt.unwrap();
    assert!(halt.diagnostic.message.contains("20000 live vertices"));
    assert_eq!(halt.operation.as_ref().unwrap().name, "lathe");
    assert!(halt.can_depend_on_path("blade.profile"));
    assert!(result.scene.meshes.is_empty());
}

fn assert_vector_close(actual: [f32; 3], expected: [f32; 3]) {
    for (a, b) in actual.into_iter().zip(expected) {
        assert!((a - b).abs() < 1e-6, "{actual:?} != {expected:?}");
    }
}

fn unit(normal: [f32; 3]) -> [f32; 3] {
    let length = dot(normal, normal).sqrt();
    normal.map(|value| value / length)
}

#[test]
fn bend_uses_the_current_z_span_and_inverse_transpose_for_both_axes() {
    let blade = "blade {
        let profile = path2(-10mm, -5mm).lineTo(11mm, -4mm).lineTo(2mm, 5mm).close()
        let body = profile.extrude(600mm, endScale = 0.6, segments = 16).move(z = 30mm)";
    let original = build_source(&format!("{blade} }}"));
    let default = build_source(&format!("{blade}.bend(18deg) }}"));
    assert_eq!(
        default,
        build_source(&format!("{blade}.bend(18deg, axis = x) }}"))
    );
    for (axis, angle, mesh) in [
        (0, 18.0_f32, default),
        (
            1,
            -18.0_f32,
            build_source(&format!("{blade}.bend(-18deg, axis = y) }}")),
        ),
    ] {
        assert_closed_outward_faces(&mesh);
        assert_eq!(mesh.uvs, original.uvs);
        assert_eq!(mesh.indices, original.indices);
        let k = angle.to_radians() / 0.6;
        let radius = 1.0 / k;
        for i in 0..mesh.positions.len() {
            let mut p = original.positions[i];
            let mut n = original.normals[i];
            let (sin, cos) = (k * (p[2] - 0.03)).sin_cos();
            let d = 1.0 - k * p[axis];
            p[2] = 0.03 + (radius - p[axis]) * sin;
            p[axis] = radius - (radius - p[axis]) * cos;
            (n[axis], n[2]) = (
                n[axis] * cos + n[2] / d * sin,
                -n[axis] * sin + n[2] / d * cos,
            );
            assert_vector_close(mesh.positions[i], p);
            assert_vector_close(mesh.normals[i], unit(n));
        }
    }
}

#[test]
fn twist_rotates_a_subdivided_prism_and_adjusts_the_axial_normal_component() {
    let prism = "blade { let body = box(10mm, 20mm, 200mm, segments = 16).move(x = 2mm, z = 50mm)";
    let original = build_source(&format!("{prism} }}"));
    let mesh = build_source(&format!("{prism}.twist(180deg) }}"));
    assert_closed_outward_faces(&mesh);
    assert_eq!(mesh.uvs, original.uvs);
    assert_eq!(mesh.indices, original.indices);
    let w = std::f32::consts::PI / 0.2;
    for i in 0..mesh.positions.len() {
        let [x, y, z] = original.positions[i];
        let [nx, ny, nz] = original.normals[i];
        let (sin, cos) = (w * (z + 0.05)).sin_cos();
        assert_vector_close(mesh.positions[i], [x * cos - y * sin, x * sin + y * cos, z]);
        assert_vector_close(
            mesh.normals[i],
            unit([
                nx * cos - ny * sin,
                nx * sin + ny * cos,
                nz - w * (x * ny - y * nx),
            ]),
        );
    }
    assert_eq!(
        original,
        build_source(&format!("{prism}.bend(0deg).twist(0deg) }}"))
    );
}

#[test]
fn deformations_reject_tight_bends_invalid_arguments_and_collapsed_faces() {
    for (operation, message) in [
        (
            "bend(90deg)",
            "bend angle is too tight for the mesh thickness",
        ),
        (
            "bend(-90deg, axis = y)",
            "bend angle is too tight for the mesh thickness",
        ),
        ("bend(181deg)", "between -180deg and 180deg"),
        ("bend(1mm)", "finite angle"),
        ("bend(10deg, axis = z)", "bend axis x or y"),
        ("twist(-3601deg)", "between -3600deg and 3600deg"),
        ("twist(1)", "finite angle"),
        ("flat(1)", "takes no arguments"),
    ] {
        let source = format!("blade {{ let part = box(20mm, 20mm, 10mm).{operation} }}");
        let error = open(source.as_bytes()).unwrap_err();
        assert!(error.message.contains(message), "{source}: {error}");
    }
    let collapsed = "blade { let part = box(20mm, 20mm, 200mm).twist(180deg) } grip {} trail {}";
    assert!(
        open(collapsed.as_bytes())
            .unwrap_err()
            .message
            .contains("unrepresentable")
    );
}

#[test]
fn flat_duplicates_each_triangle_with_its_outward_normal_and_original_uvs() {
    let body = "blade { let gem = sphere(20mm, segments = 6, rings = 4)";
    let smooth = build_source(&format!("{body} }}"));
    let flat = build_source(&format!("{body}.flat() }}"));
    assert_closed_outward_faces(&flat);
    assert_eq!(flat.positions.len(), smooth.indices.len());
    for (i, &source) in smooth.indices.iter().enumerate() {
        assert_eq!(flat.indices[i], i as u32);
        assert_eq!(flat.positions[i], smooth.positions[source as usize]);
        assert_eq!(flat.uvs[i], smooth.uvs[source as usize]);
    }
    for (i, triangle) in flat.positions.as_chunks::<3>().0.iter().enumerate() {
        let [a, b, c] = *triangle;
        let [ux, uy, uz] = difference(b, a);
        let [vx, vy, vz] = difference(c, a);
        let expected = unit([uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx]);
        for &normal in &flat.normals[3 * i..3 * i + 3] {
            assert_vector_close(normal, expected);
        }
    }
}

#[test]
fn flat_accounts_for_live_vertices_before_expanding_and_releases_them_on_delete() {
    let source = "blade { let gem = sphere(20mm, segments = 64, rings = 32).flat().flat()";
    let second = "let other = sphere(10mm, segments = 64, rings = 32).flat()";
    let over = format!("{source} {second} }}");
    let result = scriptsaber_core::evaluate_geometry(over.as_bytes(), usize::MAX).unwrap();
    let halt = result.halt.unwrap();
    assert_eq!(halt.operation.unwrap().name, "flat");
    assert_eq!(
        halt.diagnostic.message,
        "vertex limit exceeded (20000): .flat() needs 3968 triangles * 3 = 11904 vertices (used 11904)"
    );
    assert_eq!(result.scene.meshes[0].positions_m.len(), 11904);
    assert_eq!(result.scene.meshes[1].positions_m.len(), 2143);
    assert_eq!(
        build_source(&format!("{source} delete gem {second} }}"))
            .positions
            .len(),
        11904
    );
}

#[test]
fn rejects_invalid_references_axes_and_unrepresentable_geometry_at_the_source() {
    for (source, target, message) in [
        (
            "blade { let a = box(1mm, 1mm, 1mm).material(later) } let later = material()",
            "later",
            "unknown material",
        ),
        (
            "blade { let a = box(1mm, 1mm, 1mm).color(later) } let later = #000000",
            "later",
            "unknown color",
        ),
        (
            "blade { let a = later.extrude(2mm) let later = path2(0mm, 0mm).close() }",
            "later",
            "unknown name",
        ),
        (
            "blade { delete future let future = box(1mm, 1mm, 1mm) }",
            "future",
            "unknown mesh",
        ),
        (
            "blade { let path = path2(0mm, 0mm).lineTo(1mm, 0mm).lineTo(0mm, 1mm).close() delete path }",
            "path }",
            "unknown mesh",
        ),
        (
            "blade { let a = box(1mm, 1mm, 1mm).move(w = 1mm) }",
            "w =",
            "expected move axis",
        ),
        (
            "blade { let a = box(1mm, 1mm, 1mm).move(z = 1mm, z = 2mm) }",
            "z = 2mm",
            "duplicate move axis",
        ),
        (
            "blade { let a = box(1mm, 1mm, 1mm).move(z = 1000000m) }",
            "move",
            "unrepresentable",
        ),
        (
            "blade { let a = cylinder(1mm, 1mm).move(x = 1000000m) }",
            "move",
            "unrepresentable",
        ),
        ("blade { let a = cylinder(0mm, 1mm) }", "0mm", "positive"),
        (
            "blade { let a = cone(1mm, 0.000000000000000000000000000000000000000000001m) }",
            "0.000",
            "positive",
        ),
        (
            "blade { let a = cone(0.000000000000000000000000000000000000000000001m, 1mm) }",
            "cone",
            "representable mesh",
        ),
        (
            "blade { let a = cone(1mm, 4mm).rotate(w = 1deg) }",
            "w =",
            "expected rotate axis",
        ),
        (
            "blade { let a = cone(1mm, 4mm).rotate(z = 1deg, z = 2deg) }",
            "z = 2deg",
            "duplicate rotate axis",
        ),
        (
            "blade { let a = cone(1mm, 4mm).rotate() }",
            ") }",
            "expected",
        ),
        (
            "blade { let a = cone(1mm, 4mm).rotate(z = 2mm) }",
            "2mm",
            "finite angle",
        ),
        (
            "blade { let a = cone(1mm, 1m).rotate(x = 90deg).move(z = 1000000m) }",
            "move",
            "unrepresentable",
        ),
        (
            "blade { let a = cone(1m, 1mm).move(x = 1000000m).rotate(y = 90deg, pivot = center) }",
            "rotate",
            "unrepresentable",
        ),
        (
            "blade { let a = box(1mm, 1mm, 1mm) delete a }",
            "let",
            "visible mesh",
        ),
        (
            "blade { let a = box(1mm, 1mm, 1mm) } trail { color = #FFFFFF }",
            "color",
            "expected `event`, `let`",
        ),
    ] {
        let error = open(source.as_bytes()).unwrap_err();
        assert!(error.message.contains(message), "{source}: {error}");
        assert_eq!(error.byte_offset, source.find(target).unwrap(), "{error}");
    }
}

#[test]
fn mesh_limit_is_shared_across_blocks_and_deletion_releases_capacity() {
    let mut blade = String::from("blade { ");
    for mesh in 0..31 {
        write!(blade, "let m{mesh} = box(1mm, 1mm, 1mm) ").unwrap();
    }
    blade.push_str("let guide = box(1mm, 1mm, 1mm) delete guide } ");
    let complete = format!("{blade}grip {{ let handle = cylinder(1mm, 1mm) }} trail {{}}");
    assert_eq!(open(complete.as_bytes()).unwrap().meshes().len(), 32);

    let overflow = format!(
        "{blade}grip {{ let handle = cylinder(1mm, 1mm) let collar = box(1mm, 1mm, 1mm) }} trail {{}}"
    );
    let error = open(overflow.as_bytes()).unwrap_err();
    assert!(error.message.contains("32 live meshes"), "{error}");
    assert_eq!(
        error.byte_offset,
        overflow.find("box(1mm, 1mm, 1mm) }").unwrap()
    );
}

fn fixed(color: [u8; 3], emission: f32) -> MeshMaterial {
    MeshMaterial {
        color: BladeColor::FixedSrgb(color),
        emission,
        ..MeshMaterial::default()
    }
}

fn assert_bounds(mesh: &Mesh, expected_mm: [[f32; 3]; 2]) {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for position in &mesh.positions {
        for axis in 0..3 {
            min[axis] = min[axis].min(position[axis]);
            max[axis] = max[axis].max(position[axis]);
        }
    }
    for (actual, expected) in [min, max]
        .into_iter()
        .flatten()
        .zip(expected_mm.into_iter().flatten())
    {
        assert!(
            (actual * 1000.0 - expected).abs() < 0.0001,
            "{actual}m vs {expected}mm"
        );
    }
}

fn difference(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|axis| a[axis] - b[axis])
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.into_iter().zip(b).map(|(a, b)| a * b).sum()
}

#[test]
fn scaling_composes_about_the_origin_and_uses_inverse_transpose_normals() {
    let definition = open(
        br#"
        param width = 2 range(1, 4) step(1)
        blade {
            let base = cone(4mm, 10mm, segments = 8)
            let uniform = cone(4mm, 10mm, segments = 8).scale(width)
            let scaled = cone(4mm, 10mm, segments = 8).scale(z = 0.5, x = width)
            let moved_first = box(2mm, 4mm, 6mm).move(x = 8mm).scale(x = 2).rotate(z = 90deg)
            let scaled_first = box(2mm, 4mm, 6mm).scale(x = 2).move(x = 8mm).rotate(z = 90deg)
        } grip {} trail {}
    "#,
    )
    .unwrap();
    let meshes: Vec<_> = definition.meshes().iter().map(build_mesh).collect();
    let [base, uniform, scaled, moved_first, scaled_first] = meshes.as_slice() else {
        panic!("expected all five meshes");
    };
    for (mesh, factors) in [(uniform, [2.0; 3]), (scaled, [2.0, 1.0, 0.5])] {
        for (actual, position) in mesh.positions.iter().zip(&base.positions) {
            assert_eq!(
                *actual,
                std::array::from_fn(|axis| position[axis] * factors[axis])
            );
        }
        for (actual, n) in mesh.normals.iter().zip(&base.normals) {
            let expected = std::array::from_fn(|axis| n[axis] / factors[axis]);
            let magnitude = dot(expected, expected).sqrt();
            assert!(dot(*actual, expected.map(|component| component / magnitude)) > 0.999999);
        }
        assert_eq!(mesh.uvs, base.uvs);
        assert_eq!(mesh.indices, base.indices);
        assert_closed_outward_faces(mesh);
    }
    assert_bounds(moved_first, [[-2.0, 14.0, -3.0], [2.0, 18.0, 3.0]]);
    assert_bounds(scaled_first, [[-2.0, 6.0, -3.0], [2.0, 10.0, 3.0]]);
}

#[test]
fn polar_move_uses_saber_xy_axes_and_preserves_orientation() {
    let prefix = "let distance = 8mm\nblade { let tip = cone(4mm, 6mm).rotate(x = 90deg)";
    let base = build(&open(format!("{prefix} }} grip {{}} trail {{}}").as_bytes()).unwrap());
    let diagonal = 0.008 * std::f64::consts::FRAC_1_SQRT_2;
    for (angle, radius, xy) in [
        (0, "distance", [0.008, 0.0]),
        (90, "distance", [0.0, 0.008]),
        (180, "distance", [-0.008, 0.0]),
        (45, "distance", [diagonal, diagonal]),
        (90, "-8mm", [0.0, -0.008]),
    ] {
        let source = format!(
            "{prefix}.move(z = 2mm, angle = {angle}deg, radius = {radius}) }} grip {{}} trail {{}}"
        );
        let mesh = build(&open(source.as_bytes()).unwrap());
        for (actual, original) in mesh.positions.iter().zip(&base.positions) {
            let offset = [xy[0], xy[1], f64::from(0.002_f32)];
            assert_eq!(
                *actual,
                std::array::from_fn(|axis| { (f64::from(original[axis]) + offset[axis]) as f32 })
            );
        }
        assert_eq!(mesh.normals, base.normals);
        assert_eq!(mesh.uvs, base.uvs);
        assert_eq!(mesh.indices, base.indices);
    }
}

#[test]
fn rejects_invalid_transform_arguments_and_intermediate_geometry() {
    for (chain, message) in [
        (".scale(0)", "positive"),
        (".scale(-1)", "positive"),
        (".scale(1mm)", "scalar"),
        (".scale(1 / 0)", "division by zero"),
        (".scale()", "expected"),
        (".scale(2, x = 1)", "expected"),
        (".scale(x = 1, 2)", "expected"),
        (".scale(x = 1, x = 2)", "duplicate"),
        (".move(radius = 10mm)", "together"),
        (".move(angle = 90deg)", "together"),
        (".move(radius = 10mm, angle = 90deg, x = 0mm)", "mix"),
        (".move(y = 0mm, angle = 90deg)", "mix"),
        (".move(radius = 1, angle = 90deg)", "finite length"),
        (".move(radius = 1mm, angle = 90)", "finite angle"),
        (".rotate(pivot = center)", "at least one rotation axis"),
        (".rotate(x = 1deg, pivot = origin)", "pivot center"),
        (
            ".rotate(x = 1deg, pivot = center, pivot = center)",
            "duplicate",
        ),
        (".move(z = 1000000m).move(z = -1000000m)", "move makes"),
        (
            ".scale(x = 0.0000000000000000000000000000000000000000001)",
            "scale makes",
        ),
    ] {
        let source =
            format!("blade {{ let body = box(1mm, 2mm, 3mm){chain} }} grip {{}} trail {{}}");
        let error = open(source.as_bytes()).unwrap_err();
        assert!(error.message.contains(message), "{chain}: {error}");
    }
    let source =
        "blade { let body = box(1m, 1m, 1m).scale(z = 200000000000000000000000000000000000000) }
                  grip {} trail {} adjust { length = 2 }";
    assert!(
        open(source.as_bytes())
            .unwrap_err()
            .message
            .contains("adjust makes")
    );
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
        let source = format!("blade {{ let body = {call} }} grip {{}} trail {{}}");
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
        let source = format!("blade {{ let body = {call} }} grip {{}} trail {{}}");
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

#[test]
fn transform_chains_keep_precision_beyond_each_steps_f32_validation() {
    let source = br#"blade {
        let body = box(125mm, 4mm, 6mm)
            .move(x = 1000000m).move(x = 1mm).move(x = -1000000m)
    } grip {} trail {}"#;
    let mesh = build(&open(source).unwrap());
    assert_bounds(&mesh, [[-61.5, -2.0, -3.0], [63.5, 2.0, 3.0]]);
}

#[test]
fn merge_keeps_argument_order_attributes_and_first_material() {
    let source = r#"let gold = material().color(#d7a334).emission(2)
        blade {
            let a = box(2mm, 3mm, 4mm).color(#112233)
            let b = cone(2mm, 3mm).move(z = 10mm).material(gold)
            let c = box(2mm, 2mm, 2mm).move(z = 20mm)
            let body = merge(b, c, a)
        } grip {} trail {}"#;
    let originals = source.replace("let body = merge(b, c, a)", "");
    let inputs = open(originals.as_bytes()).unwrap();
    let merged = open(source.as_bytes()).unwrap();
    assert_eq!(merged.meshes().len(), 1);
    assert_eq!(merged.meshes()[0].material(), inputs.meshes()[1].material());
    let mut expected = Mesh {
        positions: Vec::new(),
        normals: Vec::new(),
        uvs: Vec::new(),
        indices: Vec::new(),
    };
    for index in [1, 2, 0] {
        let input = build_mesh(&inputs.meshes()[index]);
        let offset = expected.positions.len() as u32;
        expected.positions.extend(input.positions);
        expected.normals.extend(input.normals);
        expected.uvs.extend(input.uvs);
        expected
            .indices
            .extend(input.indices.into_iter().map(|i| i + offset));
    }
    assert_eq!(build(&merged), expected);
    let overridden = source.replace(
        "merge(b, c, a)",
        "merge(a, b, c).material(gold).color(#abcdef).emission(3)",
    );
    let overridden = open(overridden.as_bytes()).unwrap();
    assert_eq!(
        overridden.meshes()[0].material().color,
        BladeColor::FixedSrgb([0xab, 0xcd, 0xef])
    );
    assert_eq!(overridden.meshes()[0].material().emission, 3.0);
}

#[test]
fn merge_reports_exact_leaf_vertex_counts_through_patterns_and_flattening() {
    let inputs = "let a = box(2mm, 3mm, 4mm)
        let b = box(3mm, 4mm, 5mm, segments = 3)
        let c = cone(2mm, 3mm)";
    let original = format!("blade {{ {inputs} }} grip {{}} trail {{}}");
    let definition = open(original.as_bytes()).unwrap();
    let counts: Vec<_> = definition
        .meshes()
        .iter()
        .map(|mesh| {
            assert!(mesh.sources.is_empty());
            let mesh = build_mesh(mesh);
            (mesh.positions.len(), mesh.indices.len())
        })
        .collect();
    let [(a, flat_a), (b, flat_b), (c, flat_c)] = counts.try_into().unwrap();

    for (operations, expected) in [
        ("merge(b, c, a)", [b, c, a]),
        ("merge(b, c, a).radial(3)", [b * 3, c * 3, a * 3]),
        ("merge(b, c, a).linear(4, z = 2mm)", [b * 4, c * 4, a * 4]),
        ("merge(b, c, a).mirror(x)", [b * 2, c * 2, a * 2]),
        (
            "merge(b, c, a).radial(2).flat()",
            [flat_b * 2, flat_c * 2, flat_a * 2],
        ),
    ] {
        let source = format!("blade {{ {inputs} let result = {operations} }} grip {{}} trail {{}}");
        let geometry = evaluate_geometry(source.as_bytes(), usize::MAX).unwrap();
        assert!(geometry.halt.is_none(), "{:?}", geometry.halt);
        let mesh = &geometry.scene.meshes[0];
        let expected = ["blade.b", "blade.c", "blade.a"]
            .into_iter()
            .zip(expected)
            .collect::<Vec<_>>();
        assert_eq!(
            mesh.sources
                .iter()
                .map(|s| (s.name.as_str(), s.vertices))
                .collect::<Vec<_>>(),
            expected
        );
        assert_eq!(
            mesh.sources.iter().map(|s| s.vertices).sum::<usize>(),
            mesh.positions_m.len()
        );
    }

    let nested = format!(
        "blade {{ {inputs}
        let pair = merge(a, b).linear(2, x = 3mm).flat()
        let result = merge(c, pair).mirror(z).flat()
        }} grip {{}} trail {{}}"
    );
    let definition = open(nested.as_bytes()).unwrap();
    let merged = &definition.meshes()[0];
    assert_eq!(
        merged
            .sources
            .iter()
            .map(|s| (s.name.as_str(), s.vertices))
            .collect::<Vec<_>>(),
        [
            ("blade.c", flat_c * 2),
            ("blade.a", flat_a * 4),
            ("blade.b", flat_b * 4)
        ]
    );
    assert_eq!(
        merged.sources.iter().map(|s| s.vertices).sum::<usize>(),
        build_mesh(merged).positions.len()
    );
}

#[test]
fn merge_reclaims_live_slots_and_names() {
    let mut source = String::from("blade { let body = box(2mm, 2mm, 2mm)");
    for i in 0..31 {
        write!(source, " let part{i} = box(2mm, 2mm, 2mm)").unwrap();
    }
    source.push_str(
        " let combined = merge(body, part0, part1) let body = box(2mm, 2mm, 2mm)
        let part0 = box(2mm, 2mm, 2mm) } grip {} trail {}",
    );
    let definition = open(source.as_bytes()).unwrap();
    assert_eq!(definition.meshes().len(), 32);
    let combined = definition
        .meshes()
        .iter()
        .find(|mesh| mesh.name() == "combined")
        .unwrap();
    assert_eq!(build_mesh(combined).positions.len(), 72);
}

#[test]
fn merge_rejects_invalid_sources_including_empty_frame_handlers() {
    let prefix = "blade { let a = box(1mm, 2mm, 3mm) let b = box(1mm, 2mm, 3mm)
        let animated = box(1mm, 2mm, 3mm).onFrame {} let number = 2";
    for (tail, message) in [
        ("let c = merge() }", "at least two"),
        ("let c = merge(a) }", "at least two"),
        ("let c = merge(a, a) }", "duplicate merge source `a`"),
        ("let c = merge(a, number) }", "unknown live mesh `number`"),
        ("let c = merge(a, missing) }", "unknown live mesh `missing`"),
        ("delete b let c = merge(a, b) }", "unknown live mesh `b`"),
        (
            "let c = merge(a, b) let d = merge(c, a) }",
            "unknown live mesh `a`",
        ),
        ("let c = merge(a, b) delete a }", "unknown mesh `a`"),
        ("let c = merge(a, animated) }", "with .onFrame"),
        (
            "} grip { let d = box(1mm, 2mm, 3mm) let c = merge(d, a) }",
            "unknown live mesh `a`",
        ),
    ] {
        let source = format!("{prefix} {tail}");
        let error = open(source.as_bytes()).unwrap_err();
        assert!(error.message.contains(message), "{error}");
    }
}

#[test]
fn radial_copies_rotate_positions_and_normals_while_preserving_uvs_and_winding() {
    let source = "blade { let body = box(2mm, 4mm, 8mm).move(x = 10mm) ";
    let base = build_source(&format!("{source}}}"));
    for (call, angles) in [
        (".radial(4)", &[0.0_f64, 90.0, 180.0, 270.0][..]),
        (
            ".radial(3, start = 45deg, step = -90deg)",
            &[45.0, -45.0, -135.0][..],
        ),
    ] {
        let patterned = build_source(&format!("{source}{call} }}"));
        assert_eq!(
            patterned.positions.len(),
            base.positions.len() * angles.len()
        );
        for (i, &angle) in angles.iter().enumerate() {
            let (sin, cos) = angle.to_radians().sin_cos();
            let rotate = |[x, y, z]: [f32; 3]| {
                [
                    x * cos as f32 - y * sin as f32,
                    x * sin as f32 + y * cos as f32,
                    z,
                ]
            };
            let count = base.positions.len();
            let start = i * count;
            for v in 0..count {
                assert_vector_close(patterned.positions[start + v], rotate(base.positions[v]));
                assert_vector_close(patterned.normals[start + v], rotate(base.normals[v]));
            }
            assert_eq!(patterned.uvs[start..start + count], base.uvs);
            assert!(
                patterned
                    .indices
                    .chunks_exact(base.indices.len())
                    .nth(i)
                    .unwrap()
                    .iter()
                    .zip(&base.indices)
                    .all(|(&actual, &index)| actual == index + start as u32)
            );
        }
    }
}

#[test]
fn linear_offsets_each_copy_in_the_specified_axes() {
    let source = "let pitch = 2mm blade { let body = box(2mm, 4mm, 8mm)";
    let base = build_source(&format!("{source} }}"));
    for (call, offset) in [
        (".linear(1 + 2, y = pitch)", [0.0, 0.002, 0.0]),
        (
            ".linear(3, z = 6mm, x = 0mm - pitch, y = 3mm)",
            [-0.002, 0.003, 0.006],
        ),
    ] {
        let result = build_source(&format!("{source}{call} }}"));
        let count = base.positions.len();
        assert_eq!(result.positions.len(), count * 3);
        for (i, positions) in result.positions.chunks_exact(count).enumerate() {
            for (&position, &original) in positions.iter().zip(&base.positions) {
                assert_vector_close(
                    position,
                    std::array::from_fn(|axis| original[axis] + i as f32 * offset[axis]),
                );
            }
            assert_eq!(result.normals[i * count..(i + 1) * count], base.normals);
            assert_eq!(result.uvs[i * count..(i + 1) * count], base.uvs);
        }
    }
}

#[test]
fn mirror_preserves_outward_winding_and_chains_in_source_order() {
    let source = "blade { let body = box(2mm, 4mm, 8mm).move(x = 5mm, y = 8mm, z = 12mm)";
    let base = build_source(&format!("{source} }}"));
    let count = base.positions.len();
    for (axis, name) in ["x", "y", "z"].into_iter().enumerate() {
        let mesh = build_source(&format!("{source}.mirror({name}) }}"));
        assert_eq!(mesh.positions.len(), count * 2);
        assert_eq!(mesh.positions[..count], base.positions);
        assert_eq!(mesh.normals[..count], base.normals);
        assert_eq!(mesh.uvs[count..], base.uvs);
        assert_eq!(mesh.indices[..base.indices.len()], base.indices);
        for v in 0..count {
            let reflect = |mut v: [f32; 3]| {
                v[axis] = -v[axis];
                v
            };
            assert_eq!(mesh.positions[count + v], reflect(base.positions[v]));
            assert_eq!(mesh.normals[count + v], reflect(base.normals[v]));
        }
        for (actual, original) in mesh.indices[base.indices.len()..]
            .as_chunks::<3>()
            .0
            .iter()
            .zip(base.indices.as_chunks::<3>().0)
        {
            let [a, b, c] = original.map(|v| v + count as u32);
            assert_eq!(*actual, [a, c, b]);
            let [a, b, c] = actual.map(|v| mesh.positions[v as usize]);
            let [ux, uy, uz] = difference(b, a);
            let [vx, vy, vz] = difference(c, a);
            let outward = [uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx];
            assert!(
                actual
                    .iter()
                    .all(|&v| dot(outward, mesh.normals[v as usize]) > 0.0)
            );
        }
    }
    let chained = build_source(&format!(
        "{source}.mirror(x).rotate(z = 90deg).move(y = 10mm) }}"
    ));
    let [x, y, z] = base.positions[0];
    assert_vector_close(chained.positions[0], [-y, 0.010 + x, z]);
    assert_vector_close(chained.positions[count], [-y, 0.010 - x, z]);
}

#[test]
fn pattern_arguments_reject_invalid_counts_and_missing_axes() {
    let source = "blade { let body = box(2mm, 4mm, 8mm)";
    for (call, message) in [
        (".radial(1)", "integer in 2..=64"),
        (".radial(2.5)", "integer in 2..=64"),
        (".radial(3, step = 1mm)", "finite angle"),
        (".linear(65, y = 2mm)", "integer in 2..=64"),
        (".linear(2mm, y = 2mm)", "integer in 2..=64"),
        (".linear(2)", "at least one axis"),
        (".linear(2, y = 20deg)", "finite length"),
        (".mirror(w)", "expected mirror axis"),
        (".mirror(x, y)", "expected `)`"),
    ] {
        let input = format!("{source}{call} }}");
        let error = open(input.as_bytes()).unwrap_err();
        assert!(error.message.contains(message), "{call}: {error}");
    }
}
