use scriptsaber_core::{MeshKind, build_mesh, geometry_scene, geometry_steps, open};

const ETCHED: &str = include_str!("../examples/design/etched-saber.scriptsaber");

#[test]
fn captures_only_the_selected_etched_scene() {
    let source = ETCHED.as_bytes();
    let empty = geometry_scene(source, 0).unwrap();
    assert!(empty.section.is_none());
    assert!(empty.meshes.is_empty());

    let cubic = geometry_scene(source, 4).unwrap();
    assert_eq!(cubic.meshes.len(), 1);
    assert_eq!(cubic.meshes[0].name, "blade.guide");
    assert_eq!(
        cubic.meshes[0]
            .positions_m
            .iter()
            .map(|point| point[2])
            .fold([f32::INFINITY, f32::NEG_INFINITY], |[min, max], z| [
                min.min(z),
                max.max(z)
            ]),
        [0.0, 0.7]
    );
    let section = cubic.section.unwrap();
    assert!(!section.closed);
    assert_eq!(section.points_m.len(), 25);
    assert_eq!(
        section
            .handles
            .iter()
            .map(|handle| (handle.step, handle.role.as_str(), handle.position_m))
            .collect::<Vec<_>>(),
        [
            (3, "start", [-0.020, 0.0]),
            (4, "control1", [-0.015, 0.008]),
            (4, "control2", [0.015, 0.008]),
            (4, "end", [0.020, 0.0]),
        ]
    );

    let closed = geometry_scene(source, 6).unwrap().section.unwrap();
    assert!(closed.closed);
    assert_eq!(closed.points_m.len(), 26);
    assert_eq!(closed.handles.len(), 5);
    assert_eq!(closed.handles[4].role, "end");
    assert_eq!(closed.handles[4].step, 5);
    let extruded = geometry_scene(source, 7).unwrap();
    assert!(extruded.section.is_none());
    assert_eq!(extruded.meshes[1].name, "blade.body");

    let before_delete = geometry_scene(source, 13).unwrap();
    let after_delete = geometry_scene(source, 14).unwrap();
    assert_eq!(before_delete.meshes[0].name, "blade.guide");
    assert_eq!(before_delete.meshes[1..], after_delete.meshes);
}

#[test]
fn sources_each_coordinate_from_the_original_signed_literal() {
    let source = format!(
        "\u{feff}{}",
        ETCHED.replace('\n', "\r\n").replacen(
            "-15mm, 8mm",
            "-1.50cm,\r\n // 制御点\r\n +0.008m",
            1
        )
    );
    let original = geometry_scene(source.as_bytes(), 4)
        .unwrap()
        .section
        .unwrap();
    let control = &original.handles[1];
    assert_eq!(control.position_m, [-0.015, 0.008]);
    let x = control.coordinates[0].clone().unwrap();
    let y = control.coordinates[1].clone().unwrap();
    assert_eq!(&source[x.clone()], "-1.50");
    assert!(source[x.end..].starts_with("cm,"));
    assert_eq!(&source[y.clone()], "+0.008");
    assert!(source[y.end..].starts_with("m)"));

    let mut updated = source.clone();
    updated.replace_range(x, "-1.20");
    let changed = geometry_scene(updated.as_bytes(), 4)
        .unwrap()
        .section
        .unwrap();
    assert_eq!(changed.handles[1].position_m, [-0.012, 0.008]);
    assert_ne!(changed.points_m, original.points_m);
}

#[test]
fn final_meshes_match_the_production_mesh_builder() {
    for source in [
        ETCHED.as_bytes(),
        b"saber 0.0 blade { box { size = (2m, 4m, 6m) } } handle { box { size = (4m, 6m, 8m) } }",
        b"blade { let part = box(1m, 1m, 1m).move(z = 2m).move(z = 3m) }
          grip { let part = box(1m, 1m, 1m) delete part let part = cylinder(1m, 1m) }",
    ] {
        let stop = geometry_steps(source).unwrap().len();
        let scene = geometry_scene(source, stop).unwrap();
        let definition = open(source).unwrap();
        assert_eq!(scene.meshes.len(), definition.meshes().len());
        for (captured, definition) in scene.meshes.iter().zip(definition.meshes()) {
            let kind = match definition.kind() {
                MeshKind::Blade => "blade",
                MeshKind::Grip => "grip",
            };
            assert_eq!(captured.name, format!("{kind}.{}", definition.name()));
            let production = build_mesh(definition);
            assert_eq!(captured.positions_m, production.positions);
            assert_eq!(captured.indices, production.indices);
        }
    }
}

#[test]
fn rejects_out_of_range_stops_and_validates_the_entire_source() {
    let stop = geometry_steps(ETCHED.as_bytes()).unwrap().len() + 1;
    let diagnostic = geometry_scene(ETCHED.as_bytes(), stop).unwrap_err();
    assert_eq!(diagnostic.byte_offset, ETCHED.len());
    assert!(diagnostic.message.contains("out of range"));

    let invalid = b"blade { let body = box(1mm, 2mm, 3mm) delete guide }";
    for stop in [0, 1, usize::MAX] {
        assert_eq!(
            geometry_scene(invalid, stop).unwrap_err(),
            open(invalid).unwrap_err()
        );
    }
}
