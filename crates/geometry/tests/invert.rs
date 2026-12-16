use scriptsaber_geometry::{
    EvaluatedMeshGeometry, Geometry, MeshDefinitionGeometry, build_mesh, mirror_x,
};
use scriptsaber_model::{MeshDefinition, MeshKind};

fn cube() -> MeshDefinition {
    MeshDefinition::new(
        "cube",
        MeshKind::Blade,
        Geometry::Box {
            size: [2.; 3],
            segments: 1,
        }
        .evaluate(),
        [1.; 3],
    )
}

#[test]
fn all_box_faces_move_the_full_distance_even_at_split_corners() {
    let mut body = cube();
    body.flatten_normals();
    let mut shell = body.mesh.clone();
    shell.inflate(0.25);
    assert_eq!(shell.indices, body.mesh.indices);
    assert_eq!(shell.uvs, body.mesh.uvs);
    for (a, b) in body.mesh.positions.iter().zip(&shell.positions) {
        assert_eq!(a.map(|x| x * 1.25), *b);
    }
    shell.invert();
    let mut reversed = body.mesh.clone();
    reversed.invert();
    reversed.inflate(0.25);
    assert_eq!(shell, reversed);
    reversed.invert();
    reversed.invert();
    assert_eq!(shell, reversed);
    assert!(shell.valid_transform([1.; 3]));
}

#[test]
fn mixed_winding_and_touching_parts_keep_independent_seams() {
    let mut body = cube();
    let mut other = cube();
    other.mesh.translate([2., 0., 0.]);
    other.mesh.invert();
    body.append_source(other);
    body.linear(2, [0., 2., 0.]);
    body.flatten_normals();
    body.mesh.inflate(0.25);
    assert!(body.valid_adjusted_transform());
    for (i, part) in body.mesh.positions.as_chunks::<36>().0.iter().enumerate() {
        let center = [2. * (i % 2) as f64, 2. * (i / 2) as f64, 0.];
        for p in part {
            for axis in 0..3 {
                assert_eq!((p[axis] - center[axis]).abs(), 1.25);
            }
        }
    }
}

#[test]
fn sharp_cone_has_a_single_extended_tip_and_keeps_its_base_seam() {
    let mut cone = Geometry::Cone {
        radius: 0.01,
        length: 1.,
        segments: 32,
    }
    .evaluate();
    let original = cone.clone();
    cone.inflate(0.002);
    assert!(cone.valid_transform([1.; 3]));
    assert!(cone.positions[33][2] > 0.69);
    for (i, p) in original.positions.iter().enumerate() {
        for (j, q) in original.positions.iter().enumerate() {
            if p == q {
                assert_eq!(cone.positions[i], cone.positions[j]);
            }
        }
    }
}

#[test]
fn left_hand_reflection_preserves_inward_normals_and_winding() {
    let mut body = cube();
    body.mesh.invert();
    let mut m = build_mesh(&body);
    mirror_x(&mut m.positions, &mut m.normals, &mut m.indices);
    for tri in m.indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|i| m.positions[i as usize]);
        let n = m.normals[tri[0] as usize];
        let k = n.iter().position(|x| *x != 0.).unwrap();
        let (i, j) = ((k + 1) % 3, (k + 2) % 3);
        assert!(a[k] * n[k] < 0.);
        assert!(((b[i] - a[i]) * (c[j] - a[j]) - (b[j] - a[j]) * (c[i] - a[i])) * n[k] > 0.);
    }
}
