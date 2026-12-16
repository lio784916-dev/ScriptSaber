use scriptsaber_analysis::{Scope, analyze};
use scriptsaber_model::ValueType;
const BASE: &str = "blade {let b=box(1mm,1mm,1mm)} grip {} trail {} ";

#[test]
fn static_arguments_use_globals_and_burst_resolves_local_event() {
    let text = format!(
        "let width = 10mm
         let tint = #112233
         param amount = 2 range(1, 4) step(1)
         let hit = 1
         {BASE}particles {{
             let width = point()
             let tint = point()
             let amount = point()
             event hit = when events.noteCut.count > 0
             let p = sphere(width).onFrame {{ self.rate(2) }}
             let q = point(color = tint).burst(on = hit, count = amount)
         }}"
    );
    scriptsaber_lang::open(text.as_bytes()).unwrap();
    let a = analyze(&text);
    assert!(a.diagnostics().is_empty(), "{:?}", a.diagnostics());
    for name in ["p", "q"] {
        let emitter = a.declarations().iter().find(|d| d.name == name).unwrap();
        assert_eq!(emitter.value_type, ValueType::Particle, "{name}");
    }
    assert_eq!(
        a.scope_at(text.find("self.rate").unwrap()),
        Some(Scope::Frame)
    );
    for (argument, name, scope) in [
        ("sphere(width", "width", Scope::Global),
        ("color = tint", "tint", Scope::Global),
        ("count = amount", "amount", Scope::Global),
        ("on = hit", "hit", Scope::Particles),
    ] {
        let start = text.find(argument).unwrap() + argument.len() - name.len();
        let declaration = a
            .declarations()
            .iter()
            .find(|d| d.name == name && d.scope == scope)
            .unwrap();
        assert!(
            a.references().iter().any(|r| {
                r.range == (start..start + name.len()) && r.declaration == declaration.range
            }),
            "{argument}"
        );
    }
}

#[test]
fn recovers_types_and_handlers() {
    let valid = "event hit=when events.noteCut.count>0 let p=point().burst(on=hit,count=2).burst(on=events.noteCut,count=1).onFrame{self.rate(2) self.color(#123456)} let s=sphere(2mm,shape=spark,space=local) delete s";
    for bad in ["", "let broken=point(rate=1m) "] {
        let text = format!("{BASE}particles {{{bad}{valid}}}");
        let a = analyze(&text);
        assert_eq!(
            a.diagnostics().len(),
            usize::from(!bad.is_empty()),
            "{:?}",
            a.diagnostics()
        );
        assert!(a.declarations().iter().any(|d| d.name == "s"
            && d.scope == Scope::Particles
            && d.value_type == ValueType::Particle
            && d.deleted_at.is_some()));
    }
}
#[test]
fn completes_particle_scopes() {
    for (prefix, labels) in [
        ("", &["particles"][..]),
        ("particles {let p=", &["point", "line", "sphere"]),
        (
            "particles {let p=line(",
            &["bottom", "top", "rate", "color"],
        ),
        ("particles {let p=point(space=", &["world", "local"]),
        (
            "particles {let p=point(shape=",
            &["soft", "circle", "diamond", "spark", "ring"],
        ),
        ("particles {let p=point(blend=", &["additive", "alpha"]),
        ("particles {let p=point().", &["burst", "onFrame"]),
        ("particles {let p=point().burst(", &["on", "count"]),
        ("particles {let p=point().burst(on=events.", &["noteCut"]),
        ("particles {let p=point().onFrame{self.", &["rate", "color"]),
    ] {
        let text = format!("{BASE}{prefix}");
        let a = analyze(&text);
        let got = a.complete(text.len()).candidates;
        for label in labels {
            assert!(
                got.iter().any(|c| c.label == *label),
                "{prefix} {label} {got:?}"
            )
        }
    }
}

#[test]
fn recovers_multiple_errors_and_preserves_step_spans() {
    let text = format!(
        "{BASE}particles {{ let a=point(size=1s) let b=line(bottom=2m) let c=point(shape=bad) let d=point().burst(on=events.combo,count=1) let e=point() }}"
    );
    let a = analyze(&text);
    assert_eq!(a.diagnostics().len(), 4, "{:?}", a.diagnostics());
    assert!(
        a.declarations()
            .iter()
            .any(|d| d.name == "e" && d.value_type == ValueType::Particle)
    );
    let text = format!(
        "{BASE}particles {{ let p=point().burst(on=events.noteCut,count=2).onFrame{{self.rate(1)}} delete p }}"
    );
    let a = analyze(&text);
    let steps = scriptsaber_lang::geometry_steps(text.as_bytes()).unwrap();
    for step in &steps[1..] {
        assert_eq!(a.scope_at(step.name_span.start), Some(Scope::Particles));
        assert_eq!(&text[step.name_span.clone()], step.operation);
    }
}
