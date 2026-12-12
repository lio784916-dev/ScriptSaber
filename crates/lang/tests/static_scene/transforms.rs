use scriptsaber_geometry::{build, build_mesh};
use scriptsaber_lang::open;

use super::support::reject;
use super::{
    assert_bounds, assert_closed_outward_faces, assert_vector_close, build_source, difference, dot,
};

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
        reject(&source, message);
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
    let result = scriptsaber_lang::evaluate_geometry(over.as_bytes(), usize::MAX).unwrap();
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
        reject(&source, message);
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
fn transform_chains_keep_precision_beyond_each_steps_f32_validation() {
    let source = br#"blade {
        let body = box(125mm, 4mm, 6mm)
            .move(x = 1000000m).move(x = 1mm).move(x = -1000000m)
    } grip {} trail {}"#;
    let mesh = build(&open(source).unwrap());
    assert_bounds(&mesh, [[-61.5, -2.0, -3.0], [63.5, 2.0, 3.0]]);
}
