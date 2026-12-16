use scriptsaber_frame::FrameProgramExt;
use scriptsaber_lang::{geometry_steps, open};
use scriptsaber_model::*;
const BASE: &str = "blade {let body=box(1mm,1mm,1mm)} grip {} trail {} ";
fn source(body: &str) -> String {
    format!("{BASE}particles {{ {body} }}")
}
#[test]
fn defaults_ranges_and_adjustments() {
    let d=open(source("let p=point() let l=line() let s=sphere(500mm, space=local,shape=spark,seed=-4,rate=256,lifetime=2s,speed=20m/1s,inherit=1,gravity=-5,drag=20,size=200mm,endSize=200mm,opacity=1,emission=8,bloom=1,blend=alpha,color=gradient(0 context.playerColor,1 #123456))").as_bytes()).unwrap();
    let p = &d.particles()[0];
    assert_eq!(p.source, ParticleSource::Point { z: 1. });
    assert_eq!(
        (p.rate, p.lifetime, p.size, p.opacity, p.emission),
        (24., 0.4, 0.014, 0.8, 1.5)
    );
    assert_eq!(
        d.particles()[1].source,
        ParticleSource::Line {
            bottom: 0.,
            top: 1.
        }
    );
    let s = &d.particles()[2];
    assert_eq!(
        (s.stretch, s.seed, s.space, s.blend),
        (1., -4, ParticleSpace::Local, TrailBlend::Alpha)
    );
    let text = format!(
        "param width=10mm range(0mm,40mm) step(1mm) {} adjust {{param.width=20mm thickness=2 length=0.5}}",
        source(
            "let p=sphere(radius=width,x=width,y=1m,z=1m,size=width,endSize=1mm) let l=line(bottom=1m,top=2m)"
        )
    );
    let d = open(text.as_bytes()).unwrap();
    let p = &d.particles()[0];
    assert_eq!(
        p.source,
        ParticleSource::Sphere {
            z: 0.5,
            radius: 0.04
        }
    );
    assert_eq!(
        (
            p.x_for_hand(FrameHand::Left),
            p.x_for_hand(FrameHand::Right),
            p.y,
            p.size,
            p.end_size
        ),
        (-0.04, 0.04, 2., 0.04, 0.002)
    );
    assert_eq!(
        d.particles()[1].source,
        ParticleSource::Line {
            bottom: 0.5,
            top: 1.
        }
    );
    for field in ["length", "thickness"] {
        let d =
            open(format!("{} adjust {{{field}=0}}", source("let p=line()")).as_bytes()).unwrap();
        assert!(!d.particles()[0].visible)
    }
}
#[test]
fn rejects_invalid_sources_chains_and_events() {
    for expr in [
        "point(x=1)",
        "point(z=1s)",
        "line(z=1m)",
        "line(top=0m)",
        "sphere()",
        "sphere(0mm)",
        "sphere(501mm)",
        "point(rate=257)",
        "point(rate=-1)",
        "point(seed=1.2)",
        "point(speed=1m)",
        "point(lifetime=0s)",
        "point(inherit=2)",
        "point(size=201mm)",
        "point(endSize=-1mm)",
        "point(shape=star)",
        "point(space=view)",
        "point(stretch=11)",
        "point(gravity=6)",
        "point(bloom=2)",
        "point(bad=1)",
        "point(rate=1,rate=2)",
        "point().burst(on=unknown,count=2)",
        "point().burst(on=events.combo,count=1)",
        "point().burst(on=events.noteCut,count=129)",
        "point().burst(on=events.noteCut,count=1.5)",
        "point().onFrame{self.rate(1s)}",
        "point().onFrame{self.bad(0)}",
        "point().onFrame{self.color(#111111)}.burst(on=events.noteCut,count=1)",
    ] {
        assert!(
            open(source(&format!("let p={expr}")).as_bytes()).is_err(),
            "{expr}"
        );
    }
    for bad in [
        source("} particles {"),
        BASE.replace("1mm)}", "1mm).onFrame{self.rate(2)}}"),
        BASE.replace(
            "trail {}",
            "trail {let t=line(z=1m,width=1mm).onFrame{self.rate(0)}}",
        ),
    ] {
        assert!(open(bad.as_bytes()).is_err(), "{bad}")
    }
}
#[test]
fn deletion_reclaims_capacity_and_retargets_handlers() {
    let eight = (0..8)
        .map(|i| format!("let p{i}=point() "))
        .collect::<String>();
    assert!(open(source(&format!("{eight}let n=point()")).as_bytes()).is_err());
    let text = source(&format!(
        "{eight}delete p0 let p0=point().onFrame{{self.rate(12)}}"
    ));
    let d = open(text.as_bytes()).unwrap();
    let mut out = [FrameUpdate::default()];
    d.frame_program().unwrap().evaluate(0., &mut out).unwrap();
    assert_eq!(out[0].target, FrameTarget::Particle(7));
    let steps = geometry_steps(text.as_bytes()).unwrap();
    let last = steps.last().unwrap();
    assert_eq!(&text[last.name_span.clone()], "let");
    assert_eq!(&*last.target, "particles.p0");
    assert_eq!(steps[9].operation, "delete");
}
#[test]
fn burst_only_history_counts_edges_and_hand_events() {
    let d=open(source("event hit=when events.noteCut.count>0 let p=point(rate=0).burst(on=hit,count=128).burst(count=1,on=events.noteCut)").as_bytes()).unwrap();
    let prog = d.frame_program().unwrap();
    let mut history = prog.history_for(FramePart::Particles).unwrap();
    for time in [1., 2.] {
        history
            .notify(
                time,
                FrameNotification::Cut {
                    hand: FrameHand::Right,
                    kind: FrameEvent::NoteCut,
                },
            )
            .unwrap()
    }
    let bursts = &d.particles()[0].bursts;
    for (i, n) in [1, 2].into_iter().enumerate() {
        assert_eq!(
            history.burst_firings(FrameHand::Right, bursts[i].on),
            Some(n)
        );
        assert_eq!(
            history.burst_firings(FrameHand::Left, bursts[i].on),
            Some(0)
        )
    }
    let d = open(source("let p=point().burst(on=events.noteCut,count=1)").as_bytes()).unwrap();
    assert_eq!(d.frame_program().unwrap().input_mask(), FRAME_INPUT_EVENTS);
}

#[test]
fn dynamic_updates_and_deletion_preserve_live_indices() {
    let text = source(
        "let gone=point().onFrame{self.rate(42)} let live=point().onFrame{self.rate(1) self.color(#abcdef) self.rate(saber.speed/(1m/1s)) self.color(gradient(0 context.playerColor,1 #ffffff))} delete gone",
    );
    let d = open(text.as_bytes()).unwrap();
    let mut updates = [FrameUpdate::default(); 2];
    assert_eq!(
        d.frame_program().unwrap().evaluate(300., &mut updates),
        Ok(2)
    );
    assert!(updates.iter().all(|u| u.target == FrameTarget::Particle(0)));
    assert_eq!(updates[0].paint, FramePaint::Rate(256.));
    assert!(matches!(updates[1].paint, FramePaint::Gradient(_)));
}
