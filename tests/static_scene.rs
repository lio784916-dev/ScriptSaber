use std::collections::HashMap;
use std::fmt::Write;

use scriptsaber_core::{
    BladeColor, Mesh, MeshKind, MeshMaterial, build, build_handle, build_mesh, open,
};

const ETCHED: &[u8] = include_bytes!("../examples/etched-saber.scriptsaber");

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
fn rotations_keep_the_moved_origin_and_follow_fixed_axes_and_call_order() {
    let source = br#"
        param quarter = 90deg range(0deg, 180deg) step(15deg)
        blade {
            let half = quarter / 2
            let base = cone(10mm, 30mm)
            let before = cone(10mm, 30mm).move(x = 20mm).rotate(z = 450deg)
            let after = cone(10mm, 30mm).rotate(z = half * 2).move(x = 20mm)
            let fixed = cone(10mm, 30mm).rotate(z = quarter, x = quarter, y = quarter)
            let separate = cone(10mm, 30mm).rotate(x = quarter).rotate(y = quarter).rotate(z = quarter)
            let reverse = cone(10mm, 30mm).rotate(z = quarter).rotate(y = quarter).rotate(x = quarter)
        }
        grip {}
        trail {}
    "#;
    let definition = open(source).unwrap();
    let meshes: Vec<_> = definition.meshes().iter().map(build_mesh).collect();
    let [base, before, after, fixed, separate, reverse] = meshes.as_slice() else {
        panic!("expected all six meshes");
    };
    assert_eq!(before, after);
    assert_eq!(before.positions[65], [0.020, 0.0, -0.015]);
    assert_eq!(before.positions[0], [0.020, 0.010, -0.015]);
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
            let [start, end] = [start, end].map(|point| point.map(f32::to_bits));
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
            "blade { let a = cone(1m, 1mm).move(x = 1000000m).rotate(y = 90deg) }",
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
