#[path = "static_scene/patterns.rs"]
mod patterns;
#[path = "static_scene/primitives.rs"]
mod primitives;
mod support;
#[path = "static_scene/transforms.rs"]
mod transforms;

use support::reject_at;

use std::collections::HashMap;
use std::fmt::Write;

use scriptsaber_geometry::{build, build_handle, build_mesh};
use scriptsaber_lang::open;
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

fn assert_vector_close(actual: [f32; 3], expected: [f32; 3]) {
    for (a, b) in actual.into_iter().zip(expected) {
        assert!((a - b).abs() < 1e-6, "{actual:?} != {expected:?}");
    }
}

#[test]
fn rejects_invalid_references_axes_and_unrepresentable_geometry_at_the_source() {
    let box_prefix = "blade { let a = box(1mm, 1mm, 1mm)";
    let cone_prefix = "blade { let a = cone(1mm, 4mm)";
    for (prefix, tail, target, message) in [
        (
            box_prefix,
            ".material(later) } let later = material()",
            "later",
            "unknown material",
        ),
        (
            box_prefix,
            ".color(later) } let later = #000000",
            "later",
            "unknown color",
        ),
        (
            "",
            "blade { let a = later.extrude(2mm) let later = path2(0mm, 0mm).close() }",
            "later",
            "unknown name",
        ),
        (
            "",
            "blade { delete future let future = box(1mm, 1mm, 1mm) }",
            "future",
            "unknown mesh",
        ),
        (
            "",
            "blade { let path = path2(0mm, 0mm).lineTo(1mm, 0mm).lineTo(0mm, 1mm).close() delete path }",
            "path }",
            "unknown mesh",
        ),
        (box_prefix, ".move(w = 1mm) }", "w =", "expected move axis"),
        (
            box_prefix,
            ".move(z = 1mm, z = 2mm) }",
            "z = 2mm",
            "duplicate move axis",
        ),
        (
            box_prefix,
            ".move(z = 1000000m) }",
            "move",
            "unrepresentable",
        ),
        (
            "",
            "blade { let a = cylinder(1mm, 1mm).move(x = 1000000m) }",
            "move",
            "unrepresentable",
        ),
        (
            "",
            "blade { let a = cylinder(0mm, 1mm) }",
            "0mm",
            "positive",
        ),
        (
            "",
            "blade { let a = cone(1mm, 0.000000000000000000000000000000000000000000001m) }",
            "0.000",
            "positive",
        ),
        (
            "",
            "blade { let a = cone(0.000000000000000000000000000000000000000000001m, 1mm) }",
            "cone",
            "representable mesh",
        ),
        (
            cone_prefix,
            ".rotate(w = 1deg) }",
            "w =",
            "expected rotate axis",
        ),
        (
            cone_prefix,
            ".rotate(z = 1deg, z = 2deg) }",
            "z = 2deg",
            "duplicate rotate axis",
        ),
        (cone_prefix, ".rotate() }", ") }", "expected"),
        (cone_prefix, ".rotate(z = 2mm) }", "2mm", "finite angle"),
        (
            "",
            "blade { let a = cone(1mm, 1m).rotate(x = 90deg).move(z = 1000000m) }",
            "move",
            "unrepresentable",
        ),
        (
            "",
            "blade { let a = cone(1m, 1mm).move(x = 1000000m).rotate(y = 90deg, pivot = center) }",
            "rotate",
            "unrepresentable",
        ),
        (box_prefix, " delete a }", "let", "visible mesh"),
        (
            box_prefix,
            " } trail { color = #FFFFFF }",
            "color",
            "expected `event`, `let`",
        ),
    ] {
        reject_at(&format!("{prefix}{tail}"), target, message);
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
