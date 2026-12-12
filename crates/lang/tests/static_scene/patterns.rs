use std::fmt::Write;

use scriptsaber_geometry::{build, build_mesh};
use scriptsaber_lang::{evaluate_geometry, open};
use scriptsaber_model::{BladeColor, Mesh};

use super::support::reject;
use super::{assert_vector_close, build_source, difference, dot};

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
        reject(&source, message);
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
        reject(&input, message);
    }
}
