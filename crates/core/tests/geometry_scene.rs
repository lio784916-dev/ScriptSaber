use scriptsaber_core::{evaluate_geometry, geometry_scene, geometry_steps, open};
use scriptsaber_frame::FrameProgramExt;
use scriptsaber_geometry::build_mesh;
use scriptsaber_model::{FramePaint, FrameTarget, FrameUpdate, MeshKind};

const ETCHED: &str = include_str!("fixtures/etched-saber.scriptsaber");

#[test]
fn primitive_steps_do_not_produce_path_sections() {
    let source = br#"blade {
        let ring = torus(30mm, 3mm, 12mm).rotate(x = 60deg).move(z = 100mm)
        let ball = sphere(8mm)
        let pipe = tube(12mm, 8mm, 20mm)
    } grip {} trail {}"#;
    let steps = geometry_steps(source).unwrap();
    assert_eq!(
        steps
            .iter()
            .map(|step| step.operation.as_str())
            .collect::<Vec<_>>(),
        ["torus", "rotate", "move", "sphere", "tube"]
    );
    for stop in 1..=steps.len() {
        assert!(geometry_scene(source, stop).unwrap().section.is_none());
    }
}

#[test]
fn rotated_extrusion_retains_its_editable_source_outline() {
    let source = b"blade {
        let outline = path2(0mm, 0mm).lineTo(4mm, 0mm).lineTo(0mm, 6mm).close()
        let body = outline.extrude(20mm, endScale = 0.5, segments = 3)
            .move(x = 10mm).rotate(y = 90deg).scale(x = 2).rotate(z = 90deg, pivot = center)
    } grip {} trail {}";
    let closed = geometry_scene(source, 4).unwrap().section.unwrap();
    assert_eq!(closed.plane.axes(), ['X', 'Y']);
    assert_eq!(
        geometry_scene(source, 2).unwrap().section.unwrap().plane,
        closed.plane
    );
    assert_eq!(&closed.points_m, &[[0.0, 0.0], [0.004, 0.0], [0.0, 0.006]]);
    let orbited = geometry_scene(source, 7).unwrap();
    assert!(
        orbited.meshes[0]
            .positions_m
            .contains(&[0.020, 0.0, -0.012])
    );
    let final_scene = geometry_scene(source, 9).unwrap();
    let scene_mesh = &final_scene.meshes[0];
    // Before the final rotation the AABB center is (20, 3, -12) mm.
    // Its root vertex at (0, 0, -10) mm rotates about that current center.
    for (actual, expected) in scene_mesh.positions_m[0]
        .into_iter()
        .zip([0.023, -0.017, -0.010])
    {
        assert!((actual - expected).abs() < 2e-9, "{actual} != {expected}");
    }
    assert_eq!(scene_mesh.positions_m.len(), 30);
    assert_eq!(
        scene_mesh.positions_m,
        build_mesh(&open(source).unwrap().meshes()[0]).positions
    );
    let revisited = geometry_scene(source, 4).unwrap().section.unwrap();
    assert_eq!(closed, revisited);
}

#[test]
fn lathe_captures_its_source_profile_and_deformations_capture_their_mesh() {
    let source = br#"blade {
        let profile = path2(5mm, 0mm).lineTo(6mm, 20mm).lineTo(6mm, 40mm)
        let body = profile.lathe(segments = 8).bend(10deg).twist(10deg).flat()
    } grip {} trail {}"#;
    let steps = geometry_steps(source).unwrap();
    assert_eq!(
        steps
            .iter()
            .map(|step| step.operation.as_str())
            .collect::<Vec<_>>(),
        [
            "path2", "lineTo", "lineTo", "lathe", "bend", "twist", "flat"
        ]
    );
    let path = geometry_scene(source, 3).unwrap();
    let lathed = geometry_scene(source, 4).unwrap();
    assert_eq!(path.section, lathed.section);
    assert_eq!(lathed.section.as_ref().unwrap().plane.axes(), ['R', 'Z']);
    assert_eq!(lathed.meshes[0].creation_stop, 4);
    let final_scene = geometry_scene(source, 7).unwrap();
    assert!(final_scene.section.is_none());
    assert_eq!(
        final_scene.meshes[0].positions_m.len(),
        lathed.meshes[0].indices.len()
    );
    assert_ne!(
        final_scene.meshes[0].positions_m,
        lathed.meshes[0].positions_m
    );
}

#[test]
fn captures_only_the_selected_etched_scene() {
    let source = ETCHED.as_bytes();
    let empty = geometry_scene(source, 0).unwrap();
    assert!(empty.section.is_none());
    assert!(empty.meshes.is_empty());

    let cubic = geometry_scene(source, 18).unwrap();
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
            (17, "start", [-0.020, 0.0]),
            (18, "control1", [-0.015, 0.008]),
            (18, "control2", [0.015, 0.008]),
            (18, "end", [0.020, 0.0]),
        ]
    );

    let closed = geometry_scene(source, 20).unwrap().section.unwrap();
    assert!(closed.closed);
    assert_eq!(closed.points_m.len(), 26);
    assert_eq!(closed.handles.len(), 5);
    assert_eq!(closed.handles[4].role, "end");
    assert_eq!(closed.handles[4].step, 19);
    let extruded = geometry_scene(source, 21).unwrap();
    assert!(extruded.section.is_none());
    assert_eq!(extruded.meshes[1].name, "blade.body");

    let before_delete = geometry_scene(source, 27).unwrap();
    let after_delete = geometry_scene(source, 28).unwrap();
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
    let original = geometry_scene(source.as_bytes(), 18)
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
    let changed = geometry_scene(updated.as_bytes(), 18)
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
        include_bytes!("fixtures/blade-and-grip.scriptsaber"),
        b"blade { let part = box(1m, 1m, 1m).move(z = 2m).move(z = 3m) }
          grip { let part = box(1m, 1m, 1m) delete part let part = cylinder(1m, 1m) }
          trail { let ribbon = plane(bottom = 0mm, top = 1m) }",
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
            assert_eq!(captured.normals, production.normals);
            assert_eq!(captured.uvs, production.uvs);
            assert_eq!(captured.indices, production.indices);
            assert_eq!(captured.material, definition.material());
        }
    }
}

#[test]
fn frame_bindings_identify_the_surviving_mesh_lifetime_and_survive_later_parse_errors() {
    let source = b"blade {
        let rib = box(2mm, 2mm, 30mm)
        delete rib
        let rib = cylinder(2mm, 30mm).onFrame { self.color(#FF0000) }
    }
    grip { let rib = box(4mm, 4mm, 20mm) }
    trail {";
    let before_delete = evaluate_geometry(source, 1).unwrap();
    let latest = evaluate_geometry(source, usize::MAX).unwrap();
    let frame = latest.frame.as_ref().unwrap();
    let mut updates = [FrameUpdate::default()];
    assert_eq!(frame.program.evaluate(0.0, &mut updates), Ok(1));
    let FramePaint::Solid(color) = updates[0].paint else {
        panic!("expected a solid update");
    };
    assert_eq!(color, [255, 0, 0]);
    let FrameTarget::Mesh(index) = updates[0].target else {
        panic!("expected a mesh target");
    };
    assert_eq!(frame.target_creation_stops[index], 3);
    assert_eq!(before_delete.scene.meshes[0].creation_stop, 1);
    assert_eq!(latest.scene.meshes[0].creation_stop, 3);
    assert_eq!(latest.scene.meshes[1].creation_stop, 4);
    assert_eq!(latest.scene.meshes[1].name, "grip.rib");
    assert_eq!(before_delete.frame, latest.frame);
    assert!(latest.halt.is_some());
    assert!(open(source).is_err());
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

#[test]
fn floral_saber_scrubs_from_profile_through_patterns_and_merge_to_the_final_mesh() {
    let source = br#"blade {
        let profile = path2(0mm, 1mm).lineTo(3mm, 5mm).lineTo(3mm, 17mm).lineTo(0mm, 23mm)
        let petal = profile.lathe(segments = 8).bend(14deg).move(x = 8mm).radial(5)
        let collar = torus(8mm, 2mm, segments = 12, tubeSegments = 6).move(z = 8mm)
        let flower = merge(petal, collar).mirror(z).linear(2, z = 60mm).flat()
            .onFrame { self.color(#8040a0) }
    } grip {
        let body = cylinder(5mm, 100mm).move(z = -75mm)
    } trail {}"#;
    let steps = geometry_steps(source).unwrap();
    let stop = |name| {
        steps
            .iter()
            .position(|step| step.operation == name)
            .unwrap()
            + 1
    };
    let scene = |stop| geometry_scene(source, stop).unwrap();
    let lathe = scene(stop("lathe"));
    assert_eq!(lathe.section.unwrap().plane.axes(), ['R', 'Z']);
    let radial = scene(stop("radial"));
    assert_eq!(
        radial.meshes[0].positions_m.len(),
        lathe.meshes[0].positions_m.len() * 5
    );
    let merge_stop = stop("merge");
    let before = scene(merge_stop - 1);
    let merged = scene(merge_stop);
    assert_eq!(
        before
            .meshes
            .iter()
            .map(|mesh| mesh.name.as_str())
            .collect::<Vec<_>>(),
        ["blade.petal", "blade.collar"]
    );
    let vertices: usize = before
        .meshes
        .iter()
        .map(|mesh| mesh.positions_m.len())
        .sum();
    let [flower] = merged.meshes.as_slice() else {
        panic!("expected one mesh at merge");
    };
    assert_eq!(flower.name, "blade.flower");
    assert_eq!(flower.creation_stop, merge_stop);
    assert_eq!(flower.positions_m.len(), vertices);
    assert_eq!(
        scene(stop("mirror")).meshes[0].positions_m.len(),
        vertices * 2
    );
    assert_eq!(
        scene(stop("linear")).meshes[0].positions_m.len(),
        vertices * 4
    );
    let flat = scene(stop("flat"));
    assert_eq!(
        flat.meshes[0].positions_m.len(),
        flat.meshes[0].indices.len()
    );

    let final_scene = evaluate_geometry(source, usize::MAX).unwrap();
    let definition = open(source).unwrap();
    assert!(final_scene.halt.is_none());
    assert_eq!(final_scene.scene.meshes.len(), 2);
    for (actual, definition) in final_scene.scene.meshes.iter().zip(definition.meshes()) {
        let native = build_mesh(definition);
        assert_eq!(actual.positions_m, native.positions);
        assert_eq!(actual.normals, native.normals);
        assert_eq!(actual.uvs, native.uvs);
        assert_eq!(actual.indices, native.indices);
    }
    let frame = final_scene.frame.unwrap();
    let mut updates = [FrameUpdate::default()];
    assert_eq!(frame.program.evaluate(0.0, &mut updates), Ok(1));
    assert_eq!(updates[0].paint, FramePaint::Solid([0x80, 0x40, 0xa0]));
    let FrameTarget::Mesh(index) = updates[0].target else {
        panic!("expected a mesh update");
    };
    assert_eq!(frame.target_creation_stops[index], merge_stop);
}
