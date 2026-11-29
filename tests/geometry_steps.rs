use std::sync::Arc;

use scriptsaber_core::{GeometryChange, MeshKind, build_mesh, geometry_steps, open};

#[test]
fn records_each_etched_geometry_call_in_source_order() {
    let source = include_str!("../examples/design/etched-saber.scriptsaber");
    let steps = geometry_steps(source.as_bytes()).unwrap();
    let operations: Vec<_> = steps
        .iter()
        .map(|step| (step.operation.as_str(), step.target.as_ref()))
        .collect();
    assert_eq!(
        operations,
        [
            ("box", "blade.guide"),
            ("move", "blade.guide"),
            ("path2", "blade.section"),
            ("cubicTo", "blade.section"),
            ("lineTo", "blade.section"),
            ("close", "blade.section"),
            ("extrude", "blade.body"),
            ("material", "blade.body"),
            ("cylinder", "blade.rib"),
            ("move", "blade.rib"),
            ("material", "blade.rib"),
            ("color", "blade.rib"),
            ("emission", "blade.rib"),
            ("delete", "blade.guide"),
            ("cylinder", "grip.handle"),
            ("move", "grip.handle"),
            ("material", "grip.handle"),
            ("cylinder", "grip.collar"),
            ("move", "grip.collar"),
            ("material", "grip.collar"),
            ("color", "grip.collar"),
        ]
    );
    let lines: Vec<_> = source.lines().collect();
    for step in &steps {
        assert!(lines[step.line - 1][step.column - 1..].starts_with(&step.operation));
    }
    for pair in steps.windows(2) {
        assert!((pair[0].line, pair[0].column) < (pair[1].line, pair[1].column));
    }
    assert_eq!(
        steps[3].change,
        GeometryChange::Section {
            points: 25,
            closed: false,
            bounds_m: [[-0.020, 0.0], [0.020, 0.006]],
        }
    );
    assert_eq!(
        steps[5].change,
        GeometryChange::Section {
            points: 26,
            closed: true,
            bounds_m: [[-0.020, -0.005], [0.020, 0.006]],
        }
    );
    assert_eq!(
        steps[6].change,
        GeometryChange::Mesh {
            bounds_m: [[-0.020, -0.005, 0.0], [0.020, 0.006, 0.700]],
            end_scale: Some(0.15),
        }
    );
    assert_eq!(steps[6].change, steps[7].change);
    assert_eq!(steps[9].change, steps[10].change);
    assert_eq!(steps[9].change, steps[11].change);
    assert_eq!(steps[9].change, steps[12].change);
    assert_eq!(steps[13].change, GeometryChange::Delete);

    for mesh in open(source.as_bytes()).unwrap().meshes() {
        let block = match mesh.kind() {
            MeshKind::Blade => "blade",
            MeshKind::Grip => "grip",
        };
        let target = format!("{block}.{}", mesh.name());
        let last = steps
            .iter()
            .rfind(|step| step.target.as_ref() == target)
            .unwrap();
        let GeometryChange::Mesh { bounds_m, .. } = last.change else {
            panic!("expected mesh state for {target}");
        };
        let mesh = build_mesh(mesh);
        let mut actual_bounds = [mesh.positions[0]; 2];
        for position in mesh.positions {
            for (axis, value) in position.into_iter().enumerate() {
                actual_bounds[0][axis] = actual_bounds[0][axis].min(value);
                actual_bounds[1][axis] = actual_bounds[1][axis].max(value);
            }
        }
        assert_eq!(bounds_m, actual_bounds);
    }
}

#[test]
fn closes_the_evaluated_perimeter_and_tracks_movement_and_tip_scale() {
    let source = b"blade {
    let outline = path2(1m, 1m).lineTo(2m, 1m).lineTo(3m, 1m).lineTo(3m, 5m).lineTo(1m, 1m).close()
    let body = outline.extrude(6m, endScale = 0.5).move(z = 2m).move(x = -4m)
    let other = outline.extrude(4m)
}";
    let steps = geometry_steps(source).unwrap();
    let bounds_m = [[1.0, 1.0], [3.0, 5.0]];
    assert_eq!(
        steps[4].change,
        GeometryChange::Section {
            points: 5,
            closed: false,
            bounds_m,
        }
    );
    assert_eq!(
        steps[5].change,
        GeometryChange::Section {
            points: 3,
            closed: true,
            bounds_m,
        }
    );
    assert_eq!(
        steps[6].change,
        GeometryChange::Mesh {
            bounds_m: [[0.5, 0.5, 0.0], [3.0, 5.0, 6.0]],
            end_scale: Some(0.5),
        }
    );
    assert_eq!(
        steps[8].change,
        GeometryChange::Mesh {
            bounds_m: [[-3.5, 0.5, 2.0], [-1.0, 5.0, 8.0]],
            end_scale: Some(0.5),
        }
    );
    assert_eq!(
        steps[9].change,
        GeometryChange::Mesh {
            bounds_m: [[1.0, 1.0, 0.0], [3.0, 5.0, 4.0]],
            end_scale: Some(1.0),
        }
    );
}

#[test]
fn locates_legacy_boxes_with_a_bom_and_mixed_line_endings() {
    let source = "\u{feff}saber 0.0 blade { box { size = (2m, 4m, 6m) } material { color = #ABCCBA } }\r// 日本語\r\nhandle {\n  box { size = (4m, 6m, 8m) }\r}";
    let steps = geometry_steps(source.as_bytes()).unwrap();
    assert_eq!(steps.len(), 2);
    let summaries: Vec<_> = steps
        .iter()
        .map(|step| (step.line, step.column, step.target.as_ref(), &step.change))
        .collect();
    assert_eq!(
        summaries,
        [
            (
                1,
                19,
                "blade.blade",
                &GeometryChange::Mesh {
                    bounds_m: [[-1.0, -2.0, 0.0], [1.0, 2.0, 6.0]],
                    end_scale: None,
                },
            ),
            (
                4,
                3,
                "grip.handle",
                &GeometryChange::Mesh {
                    bounds_m: [[-2.0, -3.0, -8.0], [2.0, 3.0, 0.0]],
                    end_scale: None,
                },
            ),
        ]
    );
}

#[test]
fn shares_a_long_qualified_target_across_a_method_chain() {
    let name = "body".repeat(4_096);
    let moves = ".move(z = 1mm)".repeat(128);
    let source = format!("blade {{ let {name} = box(1mm, 2mm, 3mm){moves} }}");
    let steps = geometry_steps(source.as_bytes()).unwrap();
    assert_eq!(steps.len(), 129);
    assert_eq!(steps[0].target.as_ref(), format!("blade.{name}"));
    assert!(
        steps[1..]
            .iter()
            .all(|step| Arc::ptr_eq(&step.target, &steps[0].target))
    );
}

#[test]
fn rejects_the_same_invalid_input_as_open_even_after_an_earlier_step() {
    let sources: &[&[u8]] = &[
        b"blade { let body = box(1mm, 2mm, 3mm) delete guide }",
        b"blade { let body = box(1mm, 2mm, 3mm) let path = path2(0mm, 0mm).close() }",
        b"blade { let body = box(1mm, 2mm, 3mm) } on frame { blade.guide.color(#FFFFFF) }",
        b"blade { let body = box(1mm, 2mm, 3mm) }\r\n// \xff",
    ];
    for source in sources {
        assert_eq!(
            geometry_steps(source).unwrap_err(),
            open(source).unwrap_err()
        );
    }
}
