use std::sync::Arc;

use scriptsaber_geometry::build_mesh;
use scriptsaber_lang::{GeometryChange, geometry_steps, open};
use scriptsaber_model::MeshKind;

#[test]
fn records_each_etched_operation_in_evaluation_order() {
    let source = include_str!("fixtures/etched-saber.scriptsaber");
    let steps = geometry_steps(source.as_bytes()).unwrap();
    let expected = [
        ("grain", "noise"),
        (
            "etchedSteel",
            "material color metallic roughness fresnel range texture toNormal normalMap",
        ),
        ("wrapStripes", "stripes"),
        ("wrappedGrip", "material color texture"),
        ("blade.guide", "box move"),
        ("blade.section", "path2 cubicTo lineTo close"),
        ("blade.body", "extrude material"),
        ("blade.rib", "cylinder move material color emission"),
        ("blade.guide", "delete"),
        ("grip.handle", "cylinder move material"),
        ("grip.collar", "cylinder move material color"),
        ("trail.standard", "let"),
    ]
    .into_iter()
    .flat_map(|(target, operations)| {
        operations
            .split_whitespace()
            .map(move |operation| (operation, target))
    });
    let operations = steps
        .iter()
        .map(|step| (step.operation.as_str(), step.target.as_ref()));
    assert_eq!(operations.collect::<Vec<_>>(), expected.collect::<Vec<_>>());
    let lines: Vec<_> = source.lines().collect();
    for step in &steps {
        assert_eq!(&source[step.name_span.clone()], step.operation);
        let line = lines[step.line - 1];
        let (byte, _) = line.char_indices().nth(step.column - 1).unwrap();
        assert!(line[byte..].starts_with(&step.operation));
    }
    for pair in steps.windows(2) {
        assert!(pair[0].call_span.end < pair[1].call_span.end);
    }
    assert_eq!(
        steps[17].change,
        GeometryChange::Section {
            points: 25,
            closed: false,
            bounds_m: [[-0.020, 0.0], [0.020, 0.006]],
        }
    );
    assert_eq!(
        steps[19].change,
        GeometryChange::Section {
            points: 26,
            closed: true,
            bounds_m: [[-0.020, -0.005], [0.020, 0.006]],
        }
    );
    assert_eq!(
        steps[20].change,
        GeometryChange::Mesh {
            bounds_m: [[-0.020, -0.005, 0.0], [0.020, 0.006, 0.700]],
            end_scale: Some(0.15),
        }
    );
    assert_eq!(steps[20].change, steps[21].change);
    assert_eq!(steps[23].change, steps[24].change);
    assert_eq!(steps[23].change, steps[25].change);
    assert_eq!(steps[23].change, steps[26].change);
    assert_eq!(steps[27].change, GeometryChange::Delete);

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
}
grip {}
trail {}";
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
fn operation_columns_count_scalars_and_spans_count_bytes() {
    let source = r#"meta {"名":"刀💥"} blade { let body = box(1mm, 1mm, 1mm).move(z = 2mm) } grip {} trail {}"#;
    let steps = geometry_steps(source.as_bytes()).unwrap();
    assert_eq!(steps.len(), 2);
    for step in steps {
        assert_eq!(step.line, 1);
        assert_eq!(
            step.column,
            source[..step.name_span.start].chars().count() + 1
        );
        assert_eq!(&source[step.name_span], step.operation);
    }
}

#[test]
fn locates_procedural_operations_with_a_bom_and_mixed_line_endings() {
    let source = "\u{feff}blade { let body = box(2m, 4m, 6m).move(z = 3m) }\r// 日本語\r\ngrip {\n  let body = box(4m, 6m, 8m).move(z = -4m)\r}\ntrail {}";
    let steps = geometry_steps(source.as_bytes()).unwrap();
    let summaries: Vec<_> = steps
        .iter()
        .map(|step| {
            (
                step.line,
                step.column,
                step.operation.as_str(),
                step.target.as_ref(),
            )
        })
        .collect();
    assert_eq!(
        summaries,
        [
            (1, 20, "box", "blade.body"),
            (1, 36, "move", "blade.body"),
            (4, 14, "box", "grip.body"),
            (4, 30, "move", "grip.body"),
        ]
    );
}

#[test]
fn shares_a_long_qualified_target_across_a_method_chain() {
    let name = "body".repeat(4_096);
    let moves = ".move(z = 1mm)".repeat(128);
    let source =
        format!("blade {{ let {name} = box(1mm, 2mm, 3mm){moves} }}\ngrip {{}}\ntrail {{}}");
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
        b"blade { let body = box(1mm, 2mm, 3mm).onFrame { guide.color(#FFFFFF) } }",
        b"blade { let body = box(1mm, 2mm, 3mm) }\r\n// \xff",
    ];
    for source in sources {
        assert_eq!(
            geometry_steps(source).unwrap_err(),
            open(source).unwrap_err()
        );
    }
}
