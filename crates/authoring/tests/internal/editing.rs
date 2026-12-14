use super::*;
use scriptsaber_lang::{CoordinateReference, EditableCoordinate};

#[test]
fn coordinate_edits_preserve_unit_sign_and_decimal_places() {
    for (suffix, expected) in [("mm", "+012.5000"), ("cm", "+001.2500"), ("m", "+000.0125")] {
        let unit = Unit::from_suffix(suffix).unwrap();
        assert_eq!(
            format_number("+000.0000", unit, 0.0125 * unit.per_base, 0.0125),
            expected
        );
    }
}

#[test]
fn ranges_use_original_utf8_coordinates_across_boundary_insertions() {
    let source = "\u{feff}猫\r\nab";
    let edits = [
        Replacement {
            range: 3..6,
            text: "犬".into(),
        },
        Replacement {
            range: 6..8,
            text: "\n".into(),
        },
        Replacement {
            range: 8..8,
            text: "!".into(),
        },
        Replacement {
            range: 8..9,
            text: "A".into(),
        },
    ];
    let (changed, reverse) = apply(source, &edits);
    assert_eq!(changed, "\u{feff}犬\n!Ab");
    assert_eq!(apply(&changed, &reverse).0, source);
}

#[test]
fn reverse_preserves_the_order_of_adjacent_deletions() {
    let source = "\u{feff}猫\r\n";
    let edits = [
        Replacement {
            range: 3..6,
            text: String::new(),
        },
        Replacement {
            range: 6..8,
            text: String::new(),
        },
    ];
    let (changed, reverse) = apply(source, &edits);
    assert_eq!(changed, "\u{feff}");
    assert_eq!(apply(&changed, &reverse).0, source);
}

#[test]
fn an_unavailable_requested_axis_rejects_the_entire_motion() {
    let source = "shared_y: (-15mm, shared_y)";
    let handle = SceneHandle {
        step: 4,
        role: "control1".to_owned(),
        position_m: [-0.015, 0.008],
        coordinates: [Some(11..14), None],
        argument_span: 10..27,
        role_span: None,
        provenance: [
            CoordinateProvenance {
                expression_span: 11..16,
                editable: Some(EditableCoordinate {
                    number_span: 11..14,
                    unit: "mm",
                }),
                references: Vec::new(),
            },
            CoordinateProvenance {
                expression_span: 18..26,
                editable: None,
                references: vec![CoordinateReference {
                    reference_span: 18..26,
                    binding_span: 0..8,
                }],
            },
        ],
    };
    for y in [7.0, 8.0] {
        let error = drag_replacements(source, &handle, [Some(-12.0), Some(y)], ['X', 'Y'])
            .err()
            .unwrap();
        assert!(error.to_string().contains("Y expression bytes 18..26"));
        assert!(error.to_string().contains("binding bytes 0..8"));
    }

    let edits = drag_replacements(source, &handle, [Some(-12.0), None], ['X', 'Y']).unwrap();
    assert_eq!(apply(source, &edits).0, "shared_y: (-12mm, shared_y)");
}
