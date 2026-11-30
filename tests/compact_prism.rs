use scriptsaber_core::analysis::analyze;
use scriptsaber_core::{BladeColor, BladeMaterial, Mesh, MeshKind, build, build_handle, open};

const SAMPLE: &[u8] = include_bytes!("../examples/compact-prism-core.scriptsaber");
const GREEN: &[u8] = include_bytes!("../examples/green-prism.scriptsaber");
const BLADE_AND_GRIP: &[u8] = include_bytes!("../examples/blade-and-grip.scriptsaber");

#[test]
fn sample_builds_the_expected_bounds_and_owns_its_data() {
    let mesh = {
        let definition = {
            let source = SAMPLE.to_vec();
            open(&source).unwrap()
        };
        let mesh = build(&definition);
        assert_eq!(build(&definition), mesh);
        mesh
    };

    let (min, max) = bounds(&mesh);
    assert_eq!(min, [-0.026, -0.016, 0.0]);
    assert_eq!(max, [0.026, 0.016, 0.7]);
}

#[test]
fn triangles_have_outward_winding_flat_normals_and_face_uvs() {
    let mesh = build(&open(SAMPLE).unwrap());
    assert_prism_faces(&mesh, [0.0, 0.0, 0.35]);
}

fn assert_prism_faces(mesh: &Mesh, center: [f32; 3]) {
    assert_eq!(mesh.positions.len(), 24);
    assert_eq!(mesh.normals.len(), 24);
    assert_eq!(mesh.uvs.len(), 24);
    assert_eq!(mesh.indices.len(), 36);

    let (faces, remainder) = mesh.indices.as_chunks::<6>();
    assert!(remainder.is_empty());
    for (face, triangles) in faces.iter().enumerate() {
        let first = face * 4;
        let normal = mesh.normals[first];
        assert_eq!(dot(normal, normal), 1.0);
        assert_eq!(mesh.normals[first..first + 4], [normal; 4]);
        assert_eq!(
            mesh.uvs[first..first + 4],
            [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
        );
        assert!(
            triangles
                .iter()
                .all(|&i| (first..first + 4).contains(&(i as usize)))
        );

        for &[a, b, c] in triangles.as_chunks::<3>().0 {
            let a = mesh.positions[a as usize];
            let b = mesh.positions[b as usize];
            let c = mesh.positions[c as usize];
            let [ux, uy, uz] = difference(b, a);
            let [vx, vy, vz] = difference(c, a);
            let cross = [uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx];
            assert!(dot(normal, cross) > 0.0);
            assert!(dot(normal, difference(a, center)) > 0.0);
        }
    }
}

#[test]
fn units_and_text_line_endings_do_not_change_the_mesh() {
    let source = "\u{feff}// 混在する改行\r\nblade {\rlet body = box(5.2cm, 0.032m, 70cm)\n    .move(z = 35cm) }\ngrip {}\ntrail {}\non frame {}";
    assert_eq!(
        build(&open(source.as_bytes()).unwrap()),
        build(&open(SAMPLE).unwrap()),
    );
}

#[test]
fn reports_an_unknown_unit_at_its_source_location() {
    let source = "\u{feff}// 角柱\r\nblade {\r\n  let body = box(52px, 32mm, 700mm)\n}";
    let diagnostic = open(source.as_bytes()).unwrap_err();
    assert!(diagnostic.message.contains("length unit"));
    assert_eq!((diagnostic.line, diagnostic.column), (3, 20));
    assert_eq!(diagnostic.byte_offset, source.find("px").unwrap());
}

#[test]
fn rejects_nonpositive_and_unrepresentable_dimensions() {
    let prefix = "blade {\n  let body = box(";
    let overflow = format!("1{}m", "0".repeat(39));
    let underflow = format!("0.{}1m", "0".repeat(50));
    for dimension in ["0mm", "-52mm", overflow.as_str(), underflow.as_str()] {
        let source = format!("{prefix}{dimension}, 32mm, 700mm) }}");
        let diagnostic = open(source.as_bytes()).unwrap_err();
        assert!(diagnostic.message.contains("positive"));
        assert_eq!((diagnostic.line, diagnostic.column), (2, 18));
        assert_eq!(diagnostic.byte_offset, prefix.len());
    }
}

#[test]
fn centered_boxes_require_representable_half_extents_on_all_axes() {
    let tiny = format!("0.{}1m", "0".repeat(44));
    for (axis, size) in [
        ('X', format!("{tiny}, 32mm, 700mm")),
        ('Y', format!("52mm, {tiny}, 700mm")),
        ('Z', format!("52mm, 32mm, {tiny}")),
    ] {
        let source = format!("blade {{ let body = box({size}) }}");
        let diagnostic = open(source.as_bytes()).unwrap_err();
        assert!(diagnostic.message.starts_with(axis));
        assert_eq!(diagnostic.byte_offset, source.find(&tiny).unwrap());
    }
}

#[test]
fn diagnoses_missing_delimiters_and_trailing_content() {
    let missing = b"blade { let body = box(52mm, 32mm, 700mm)";
    let diagnostic = open(missing).unwrap_err();
    assert!(diagnostic.message.contains("`}`"));
    assert_eq!(diagnostic.byte_offset, missing.len());

    let mut trailing = SAMPLE.to_vec();
    trailing.extend(b"unexpected {}");
    let diagnostic = open(&trailing).unwrap_err();
    assert!(diagnostic.message.contains("expected `let`"));
    assert_eq!(diagnostic.byte_offset, SAMPLE.len());
}

#[test]
fn rejects_retired_syntax_with_source_positions_in_the_parser_and_authoring_analysis() {
    for (source, unexpected) in [
        (
            "saber 0.0\nblade { let body = box(52mm, 32mm, 700mm) }",
            "saber",
        ),
        (
            "handle {}\nblade { let body = box(52mm, 32mm, 700mm) }",
            "handle",
        ),
        (
            "blade { let body = box(52mm, 32mm, 700mm) }\nhandle {}",
            "handle",
        ),
        ("blade { box { size = (52mm, 32mm, 700mm) } }", "box"),
        ("blade { material { color = #40C080 } }", "material"),
    ] {
        let position = source.find(unexpected).unwrap();
        let diagnostic = open(source.as_bytes()).unwrap_err();
        assert!(diagnostic.message.starts_with("expected "));
        assert_eq!(diagnostic.byte_offset, position);
        assert_eq!(
            analyze(source).diagnostics()[0].range,
            position..position + unexpected.len(),
        );
    }
}

#[test]
fn reports_invalid_utf8_using_byte_and_character_positions() {
    let prefix = "\u{feff}blade {\r\n// 刃";
    let mut source = prefix.as_bytes().to_vec();
    source.push(0xff);
    let diagnostic = open(&source).unwrap_err();
    assert!(diagnostic.message.contains("UTF-8"));
    assert_eq!((diagnostic.line, diagnostic.column), (2, 5));
    assert_eq!(diagnostic.byte_offset, prefix.len());
}

#[test]
fn material_defaults_to_the_player_color_and_unit_emission() {
    let default = BladeMaterial {
        color: BladeColor::PlayerColor,
        emission: 1.0,
    };
    assert_eq!(open(SAMPLE).unwrap().material(), default);
    for methods in ["", ".color(context.playerColor)", ".emission(1)"] {
        let source = format!(
            "blade {{ let body = box(52mm, 32mm, 700mm).move(z = 350mm){methods} }}\ngrip {{}}\ntrail {{}}\non frame {{}}"
        );
        assert_eq!(open(source.as_bytes()).unwrap().material(), default);
    }
}

#[test]
fn material_accepts_srgb_channels_and_bounded_emission_without_changing_the_mesh() {
    let mesh = build(&open(SAMPLE).unwrap());
    for (text, expected) in [("0", 0.0), ("1.5", 1.5), ("8.000", 8.0)] {
        let source = format!(
            "blade {{ let body = box(52mm, 32mm, 700mm).move(z = 350mm).emission({text}// test comment\n    ).color(#00fF2A)\n}}\ngrip {{}}\ntrail {{}}\non frame {{}}"
        );
        let definition = open(source.as_bytes()).unwrap();
        assert_eq!(
            definition.material(),
            BladeMaterial {
                color: BladeColor::FixedSrgb([0, 255, 42]),
                emission: expected,
            },
        );
        assert_eq!(build(&definition), mesh);
    }
}

#[test]
fn material_rejects_invalid_color_and_emission_at_the_literal() {
    for (property, values, message) in [
        (
            "color",
            &["#F08", "#01020304", "#ABZ021", "red"][..],
            "#RRGGBB",
        ),
        (
            "emission",
            &["-1", ".5", "1.", "1e0", "1m", "NaN", "Infinity"],
            "decimal emission multiplier",
        ),
        (
            "emission",
            &["8.0000000000000000001", "9", "9999999999999999999999999"],
            "emission must be between 0 and 8",
        ),
    ] {
        let prefix =
            format!("// 刃\r\nblade {{\r\n  let body = box(52mm, 32mm, 700mm)\r\n    .{property}(");
        for value in values {
            let source = format!("{prefix}{value})\r\n}}");
            let diagnostic = open(source.as_bytes()).unwrap_err();
            assert!(
                diagnostic.message.contains(message),
                "{value}: {diagnostic}"
            );
            assert_eq!(diagnostic.byte_offset, prefix.len());
            assert_eq!(
                (diagnostic.line, diagnostic.column),
                (4, property.len() + 7)
            );
        }
    }
}

#[test]
fn prism_examples_keep_their_meshes_and_materials() {
    let compact = open(SAMPLE).unwrap();
    let green = open(GREEN).unwrap();
    let combined = open(BLADE_AND_GRIP).unwrap();
    let green_material = BladeMaterial {
        color: BladeColor::FixedSrgb([0x40, 0xC0, 0x80]),
        emission: 1.5,
    };
    let grip_material = BladeMaterial {
        color: BladeColor::FixedSrgb([0xC0, 0x60, 0x30]),
        emission: 0.5,
    };
    let blade = build(&compact);
    for (definition, material, grip) in [
        (&compact, BladeMaterial::default(), None),
        (&green, green_material, None),
        (&combined, green_material, Some(grip_material)),
    ] {
        assert_eq!(build(definition), blade);
        assert_eq!(definition.material(), material);
        assert_eq!(definition.handle_material(), grip);
        assert!(definition.frame_program().is_none());
        let expected = [(MeshKind::Blade, material)]
            .into_iter()
            .chain(grip.map(|material| (MeshKind::Grip, material)));
        assert_eq!(definition.meshes().len(), 1 + usize::from(grip.is_some()));
        for (mesh, (kind, material)) in definition.meshes().iter().zip(expected) {
            assert_eq!(
                (mesh.name(), mesh.kind(), mesh.material()),
                ("body", kind, material)
            );
            assert!(mesh.surface().is_none());
        }
    }

    assert!(build_handle(&compact).is_none());
    assert!(build_handle(&green).is_none());
    let grip = build_handle(&combined).unwrap();
    assert_eq!(
        bounds(&grip),
        ([-0.0325, -0.025, -0.15], [0.0325, 0.025, 0.0])
    );
    assert_prism_faces(&grip, [0.0, 0.0, -0.075]);
}

#[test]
fn requires_a_blade_and_rejects_duplicate_blade_and_grip_blocks() {
    let blade = "blade { let body = box(52mm, 32mm, 700mm) }";
    let grip = "grip { let body = box(28mm, 24mm, 180mm) }";
    for (prefix, invalid, message) in [
        (format!("{blade}\n"), blade, "duplicate `blade` block"),
        (format!("{blade}\n{grip}\n"), grip, "duplicate `grip` block"),
        (grip.to_string(), "", "expected `blade`"),
    ] {
        let diagnostic = open(format!("{prefix}{invalid}").as_bytes()).unwrap_err();
        assert!(diagnostic.message.contains(message), "{diagnostic}");
        assert_eq!(diagnostic.byte_offset, prefix.len());
    }
}

fn bounds(mesh: &Mesh) -> ([f32; 3], [f32; 3]) {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for position in &mesh.positions {
        for axis in 0..3 {
            min[axis] = min[axis].min(position[axis]);
            max[axis] = max[axis].max(position[axis]);
        }
    }
    (min, max)
}

fn difference(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
