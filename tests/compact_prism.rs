use scriptsaber_core::{BladeColor, BladeMaterial, Mesh, build, build_handle, open};

const SAMPLE: &[u8] = include_bytes!("../examples/compact-prism-core.scriptsaber");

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
    let source =
        "\u{feff}saber 0.0\r\n// 混在する改行\rblade {\nbox { size = (5.2cm, 0.032m, 70cm) } }";
    assert_eq!(
        build(&open(source.as_bytes()).unwrap()),
        build(&open(SAMPLE).unwrap()),
    );
}

#[test]
fn reports_an_unknown_unit_at_its_source_location() {
    let source = "\u{feff}saber 0.0\r\n// 角柱\rblade {\n  box { size = (52px, 32mm, 700mm) }\n}";
    let diagnostic = open(source.as_bytes()).unwrap_err();
    assert!(diagnostic.message.contains("length unit"));
    assert_eq!((diagnostic.line, diagnostic.column), (4, 19));
    assert_eq!(diagnostic.byte_offset, source.find("px").unwrap());
}

#[test]
fn rejects_nonpositive_and_unrepresentable_dimensions() {
    let prefix = "saber 0.0\nblade { box { size = (";
    let overflow = format!("1{}m", "0".repeat(39));
    let underflow = format!("0.{}1m", "0".repeat(50));
    for dimension in ["0mm", "-52mm", overflow.as_str(), underflow.as_str()] {
        let source = format!("{prefix}{dimension}, 32mm, 700mm) }} }}");
        let diagnostic = open(source.as_bytes()).unwrap_err();
        assert!(diagnostic.message.contains("positive"));
        assert_eq!((diagnostic.line, diagnostic.column), (2, 23));
        assert_eq!(diagnostic.byte_offset, prefix.len());
    }
}

#[test]
fn validates_half_extents_only_for_the_centered_axes() {
    let tiny = format!("0.{}1m", "0".repeat(44));
    for (axis, size) in [
        ('X', format!("{tiny}, 32mm, 700mm")),
        ('Y', format!("52mm, {tiny}, 700mm")),
    ] {
        let source = format!("saber 0.0\nblade {{ box {{ size = ({size}) }} }}");
        let diagnostic = open(source.as_bytes()).unwrap_err();
        assert!(diagnostic.message.starts_with(axis));
        assert_eq!(diagnostic.byte_offset, source.find(&tiny).unwrap());
    }

    let source = format!("saber 0.0\nblade {{ box {{ size = (52mm, 32mm, {tiny}) }} }}");
    let mesh = build(&open(source.as_bytes()).unwrap());
    assert!(mesh.positions.iter().any(|position| position[2] == 0.0));
    assert!(
        mesh.positions
            .iter()
            .any(|position| position[2] == f32::from_bits(1))
    );
}

#[test]
fn diagnoses_missing_delimiters_and_trailing_content() {
    let missing = b"saber 0.0\nblade { box { size = (52mm, 32mm, 700mm) }";
    let diagnostic = open(missing).unwrap_err();
    assert!(diagnostic.message.contains("expected `}`"));
    assert_eq!(diagnostic.byte_offset, missing.len());

    let mut trailing = SAMPLE.to_vec();
    trailing.extend(b"unexpected {}");
    let diagnostic = open(&trailing).unwrap_err();
    assert!(diagnostic.message.contains("end of the definition"));
    assert_eq!(diagnostic.byte_offset, SAMPLE.len());
}

#[test]
fn rejects_the_poc_syntax_and_other_versions() {
    for source in [
        b"saber \"Compact Prism\" version 0.1 { part blade {} }".as_slice(),
        b"saber 1.0\nblade { box { size = (52mm, 32mm, 700mm) } }",
    ] {
        let diagnostic = open(source).unwrap_err();
        assert!(diagnostic.message.contains("language version"));
        assert_eq!((diagnostic.line, diagnostic.column), (1, 7));
        assert_eq!(diagnostic.byte_offset, 6);
    }
}

#[test]
fn reports_invalid_utf8_using_byte_and_character_positions() {
    let prefix = "\u{feff}saber 0.0\r\n// 刃";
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
    for properties in ["", "color = context.playerColor", "emission = 1"] {
        let source = format!(
            "saber 0.0\nblade {{ material {{ {properties} }} box {{ size = (52mm, 32mm, 700mm) }} }}"
        );
        assert_eq!(open(source.as_bytes()).unwrap().material(), default);
    }
}

#[test]
fn material_accepts_srgb_channels_and_bounded_emission_without_changing_the_mesh() {
    let mesh = build(&open(SAMPLE).unwrap());
    for (text, expected) in [("0", 0.0), ("1.5", 1.5), ("8.000", 8.0)] {
        let source = format!(
            "saber 0.0\nblade {{ box {{ size = (52mm, 32mm, 700mm) }}\n  material {{ emission = {text}// test comment\n    color = #00fF2A }}\n}}"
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
        let prefix = format!(
            "saber 0.0\r\n// 刃\r\nblade {{ box {{ size = (52mm, 32mm, 700mm) }}\r\n  material {{\r\n    {property} = "
        );
        for value in values {
            let source = format!("{prefix}{value}\r\n  }}\r\n}}");
            let diagnostic = open(source.as_bytes()).unwrap_err();
            assert!(
                diagnostic.message.contains(message),
                "{value}: {diagnostic}"
            );
            assert_eq!(diagnostic.byte_offset, prefix.len());
            assert_eq!(
                (diagnostic.line, diagnostic.column),
                (5, property.len() + 8)
            );
        }
    }
}

#[test]
fn blade_requires_one_box_and_rejects_duplicate_material_blocks_and_properties() {
    for (body, message) in [
        ("material {}", "expected `box`"),
        (
            "box { size = (1mm, 1mm, 1mm) } box {}",
            "duplicate blade block `box`",
        ),
        (
            "material {} material {}",
            "duplicate blade block `material`",
        ),
        (
            "material { color = #000000 color = #FFFFFF }",
            "duplicate material property `color`",
        ),
        (
            "material { emission = 1 emission = 2 }",
            "duplicate material property `emission`",
        ),
    ] {
        let diagnostic = open(format!("saber 0.0\nblade {{ {body} }}").as_bytes()).unwrap_err();
        assert!(diagnostic.message.contains(message), "{diagnostic}");
    }
}

#[test]
fn build_handle_and_blade_keep_distinct_materials_and_meet_at_zero() {
    let blade =
        "blade { box { size = (52mm, 32mm, 700mm) } material { color = #40C080 emission = 1.5 } }";
    let handle =
        "handle { material { color = #A1530B emission = 0.5 } box { size = (28mm, 24mm, 180mm) } }";
    let blade_only = open(SAMPLE).unwrap();
    assert!(build_handle(&blade_only).is_none());
    assert_eq!(blade_only.handle_material(), None);
    for body in [format!("{blade}\n{handle}"), format!("{handle}\n{blade}")] {
        let definition = open(format!("saber 0.0\n{body}").as_bytes()).unwrap();
        assert_eq!(build(&definition), build(&blade_only));
        assert_eq!(
            definition.material().color,
            BladeColor::FixedSrgb([0x40, 0xC0, 0x80])
        );
        assert_eq!(definition.material().emission, 1.5);
        assert_eq!(
            definition.handle_material(),
            Some(BladeMaterial {
                color: BladeColor::FixedSrgb([0xA1, 0x53, 0x0B]),
                emission: 0.5,
            })
        );

        let mesh = build_handle(&definition).unwrap();
        assert_eq!(
            bounds(&mesh),
            ([-0.014, -0.012, -0.18], [0.014, 0.012, 0.0])
        );
        assert_prism_faces(&mesh, [0.0, 0.0, -0.09]);
    }
}

#[test]
fn handle_uses_material_defaults_and_top_level_blocks_are_unique() {
    let blade = "blade { box { size = (52mm, 32mm, 700mm) } }";
    let handle = "handle { box { size = (28mm, 24mm, 180mm) } }";
    let source = format!("saber 0.0\n{blade}\n{handle}");
    assert_eq!(
        open(source.as_bytes()).unwrap().handle_material(),
        Some(BladeMaterial::default())
    );
    for (prefix, invalid, message) in [
        (
            format!("saber 0.0\n{blade}\n"),
            blade,
            "duplicate `blade` block",
        ),
        (format!("{source}\n"), handle, "duplicate `handle` block"),
        (format!("saber 0.0\n{handle}"), "", "expected `blade`"),
        (
            format!("saber 0.0\n{blade}\nhandle {{ box {{ size = ("),
            "0mm, 24mm, 180mm) } }",
            "X dimension must be positive",
        ),
        (
            format!("{source}\n"),
            "unexpected {}",
            "expected the end of the definition",
        ),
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
