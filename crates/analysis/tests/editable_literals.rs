use scriptsaber_analysis::{LiteralValue, analyze};
use scriptsaber_model::{Dimension, ValueType};

#[test]
fn editable_literals_share_ranges_between_enumeration_and_lookup() {
    let source = r##"meta {"note":"日本語 -91mm true #123456"}
        // 日本語 +92mm false #abcdef
        param width = 2mm range(1mm, 4mm) step(1mm) label("日本語 93mm")
        let offset = -3mm-2mm
        blade {
            event pulse = when true
            let body = box(2mm, 2mm, 2mm).bend(18deg, axis = y).mirror(z).radial(3)
        }
        grip {}
        trail {
            let sheet = line(z = 0mm, width = width, color = context.playerColor, blend = alpha)
            let edge = line(z = 1mm, width = 2mm, color = #aBcDeF)
        }
        adjust { showTrail = false trailOpacity = 0.5 }
    "##;
    let analysis = analyze(source);
    assert!(
        analysis.diagnostics().is_empty(),
        "{:?}",
        analysis.diagnostics()
    );
    let offset = source.find("-3mm-2mm").unwrap();
    let signed = analysis.editable_literal_at(offset).unwrap();
    assert_eq!(signed.range, offset..offset + 4);
    assert_eq!(signed.value_type, ValueType::Number(Dimension::Length));
    assert_eq!(
        signed.value,
        LiteralValue::Number {
            value: -0.003,
            unit: "mm",
            integer: false
        }
    );
    assert_eq!(analysis.editable_literal_at(offset + 4), None);
    assert_eq!(
        analysis.editable_literal_at(offset + 5).unwrap().range,
        offset + 5..offset + 8
    );

    for (text, skip, value) in [
        (
            "axis = y",
            7,
            LiteralValue::Enum {
                value: "y",
                candidates: &["x", "y"],
            },
        ),
        (
            "mirror(z)",
            7,
            LiteralValue::Enum {
                value: "z",
                candidates: &["x", "y", "z"],
            },
        ),
        (
            "blend = alpha",
            8,
            LiteralValue::Enum {
                value: "alpha",
                candidates: &["additive", "alpha"],
            },
        ),
        (
            "radial(3)",
            7,
            LiteralValue::Number {
                value: 3.0,
                unit: "",
                integer: true,
            },
        ),
        ("when true", 5, LiteralValue::Bool(true)),
        ("showTrail = false", 12, LiteralValue::Bool(false)),
        ("#aBcDeF)", 0, LiteralValue::Color([0xab, 0xcd, 0xef])),
        (
            "range(1mm",
            6,
            LiteralValue::Number {
                value: 0.001,
                unit: "mm",
                integer: false,
            },
        ),
        (
            "step(1mm",
            5,
            LiteralValue::Number {
                value: 0.001,
                unit: "mm",
                integer: false,
            },
        ),
    ] {
        let position = source.find(text).unwrap() + skip;
        assert_eq!(
            analysis.editable_literal_at(position).unwrap().value,
            value,
            "{text}"
        );
    }
    for excluded in ["-91mm", "+92mm", "93mm", "context.playerColor"] {
        assert_eq!(
            analysis.editable_literal_at(source.find(excluded).unwrap()),
            None
        );
    }
    assert_eq!(
        analysis.editable_literal_at(source.find("= width").unwrap() + 2),
        None
    );
    assert_eq!(
        analysis.editable_literal_at(source.find('日').unwrap() + 1),
        None
    );
    assert_eq!(analysis.editable_literal_at(source.len()), None);
    assert_eq!(analysis.editable_literal_at(usize::MAX), None);
    let literals = analysis.editable_literals();
    assert!(
        literals
            .windows(2)
            .all(|pair| pair[0].range.end <= pair[1].range.start)
    );
    for literal in literals {
        assert!(source.get(literal.range.clone()).is_some());
        for position in literal.range.clone() {
            assert_eq!(analysis.editable_literal_at(position), Some(literal));
        }
    }
}

#[test]
fn invalid_enum_candidate_is_excluded_and_later_literals_recover() {
    let source = "blade {
        let bad = box(1mm, 1mm, 1mm).bend(20deg, axis = z)
        let good = box(1mm, 1mm, 1mm).mirror(z)
    } grip {} trail {}";
    let analysis = analyze(source);
    assert!(!analysis.diagnostics().is_empty());
    assert_eq!(
        analysis.editable_literal_at(source.find("z)").unwrap()),
        None
    );
    assert!(
        analysis
            .editable_literal_at(source.rfind("z)").unwrap())
            .is_some()
    );
}
