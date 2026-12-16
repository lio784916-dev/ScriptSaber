use scriptsaber_abi::{ParticleCamera, ParticleVertex, TrailFrame};
use scriptsaber_geometry::particles::{Particles, Sample};
use scriptsaber_model::*;

fn emitter() -> ParticleEmitterDefinition {
    ParticleEmitterDefinition {
        name: String::new(),
        source: ParticleSource::Point { z: 1. },
        x: 0.,
        y: 0.,
        visible: true,
        rate: 0.,
        seed: 23,
        space: ParticleSpace::World,
        lifetime: 2.,
        speed: 0.,
        inherit: 0.,
        gravity: 0.,
        drag: 0.,
        shape: ParticleShape::Spark,
        size: 0.1,
        end_size: 0.1,
        stretch: 1.,
        color: TrailColor::Solid(BladeColor::PlayerColor),
        opacity: 1.,
        emission: 2.,
        bloom: 0.5,
        blend: TrailBlend::Additive,
        bursts: vec![],
    }
}
fn sample(e: &[ParticleEmitterDefinition], time: f32, x: f32, n: u64) -> Sample<'_> {
    Sample {
        emitters: e,
        hand: FrameHand::Right,
        pose: TrailFrame {
            time,
            bottom: [x, 0., 0.],
            rotation: [0., 0., 0., 1.],
        },
        camera: ParticleCamera {
            position: [0.; 3],
            right: [1., 0., 0.],
            up: [0., 1., 0.],
            forward: [0., 0., 1.],
        },
        player: [255, 0, 0],
        updates: &[],
        bursts: [n; MAX_PARTICLE_EMITTERS],
    }
}
fn draw(p: &mut Particles, s: Sample) -> Vec<ParticleVertex> {
    let mut v = vec![ParticleVertex::default(); 1024];
    let mut ids = [0; 1536];
    let n = p.render(s, &mut v, &mut ids, true).unwrap();
    v.truncate(4 * (n.alpha + n.additive) as usize);
    v
}
fn center(v: &[ParticleVertex], i: usize) -> f32 {
    (v[0].position[i] + v[2].position[i]) / 2.
}
#[test]
fn lifetime_boundary_is_independent_of_frame_steps() {
    let mut e = [emitter()];
    e[0].rate = 9.;
    e[0].lifetime = 1.;
    e[0].speed = 1.;
    let run = |steps| {
        let mut p = Particles::default();
        for i in 0..steps {
            let t = 2. * i as f32 / steps as f32;
            draw(&mut p, sample(&e, t, t, 0));
        }
        draw(&mut p, sample(&e, 2., 2., 0))
    };
    let direct = run(1);
    assert_eq!(direct.len(), 9 * 4);
    for steps in [2, 120, 180] {
        assert_eq!(direct, run(steps));
    }
}
#[test]
fn simultaneous_births_keep_definition_order_across_frame_steps() {
    let mut e = [emitter(), emitter()];
    e[0].rate = 256.;
    e[1].rate = 1.;
    e[1].color = TrailColor::Solid(BladeColor::FixedSrgb([0, 0, 255]));
    let run = |intermediate| {
        let mut p = Particles::default();
        draw(&mut p, sample(&e, 599., 0., 0));
        if intermediate {
            draw(&mut p, sample(&e, 600. - 1. / 16384., 0., 0));
        }
        draw(&mut p, sample(&e, 600., 0., 0));
        draw(&mut p, sample(&e, 600. + 255. / 256., 0., 0))
    };
    let direct = run(false);
    assert_eq!(direct.len(), MAX_PARTICLES * 4);
    assert_eq!(direct[0].rgb, [0., 0., 2.]);
    let stepped = run(true);
    assert!(
        direct == stepped,
        "frame steps changed the surviving vertices"
    );
}

#[test]
fn deterministic_birth_times_and_seed() {
    let mut e = [emitter()];
    e[0].rate = 32.;
    e[0].speed = 1.;
    e[0].drag = 2.;
    e[0].gravity = 1.;
    e[0].source = ParticleSource::Sphere { z: 1., radius: 0.1 };
    let run = |e: &[_], steps| {
        let mut p = Particles::default();
        for i in 0..steps {
            let t = i as f32 / steps as f32;
            draw(&mut p, sample(e, t, t, 0));
        }
        draw(&mut p, sample(e, 1., 1., 0))
    };
    let a = run(&e, 1);
    assert_eq!(a.len(), 128);
    assert_eq!(a, run(&e, 60));
    assert_eq!(a, run(&e, 90));
    e[0].seed += 1;
    assert_ne!(a, run(&e, 60));
}
#[test]
fn short_lived_emissions_overwrite_existing_bursts() {
    let mut e = [emitter(), emitter(), emitter()];
    e[1].lifetime = 0.5;
    e[2].rate = 256.;
    e[2].lifetime = 0.125;
    e[2].speed = 1.;
    let run = |steps| {
        let mut p = Particles::default();
        let mut bursts = [0; MAX_PARTICLE_EMITTERS];
        bursts[..2].fill(128);
        let mut vertices = Vec::new();
        for i in 0..=steps {
            let t = 1.75 * i as f32 / steps as f32;
            vertices = draw(
                &mut p,
                Sample {
                    bursts,
                    ..sample(&e, t, t, 0)
                },
            );
        }
        vertices
    };
    let stepped = run(112);
    let direct = run(1);
    assert_eq!(stepped.len(), 128 * 4);
    assert_eq!(direct.len(), 128 * 4);
    assert_eq!(direct, stepped);
}

#[test]
fn competing_emitters_keep_the_same_vertices_after_skipping_history() {
    let mut e = [emitter(), emitter()];
    e[0].rate = 128.;
    e[0].speed = 1.;
    e[1].rate = 256.;
    e[1].lifetime = 0.125;
    e[1].speed = 2.;
    let run = |steps| {
        let mut p = Particles::default();
        draw(&mut p, sample(&e, 0., 0., 0));
        for i in 1..steps {
            let t = 4. * i as f32 / steps as f32;
            draw(&mut p, sample(&e, t, t, 0));
        }
        draw(&mut p, sample(&e, 4., 4., 0))
    };
    let stepped = run(256);
    assert_eq!(stepped.len(), 256 * 4);
    assert_eq!(run(1), stepped);
}

#[test]
fn overwrite_oldest_bursts_rewind_and_reset() {
    let e = [emitter()];
    let mut p = Particles::default();
    draw(&mut p, sample(&e, 0., 0., 256));
    let v = draw(&mut p, sample(&e, 0.25, 1., 257));
    assert_eq!(v.len(), 1024);
    assert_eq!(center(&v[1020..], 0), 1.);
    assert_eq!(center(&v[1016..], 0), 0.);
    assert_eq!(draw(&mut p, sample(&e, 0.25, 1., 257)), v);
    assert!(draw(&mut p, sample(&e, 0., 0., 257)).is_empty());
    p.reset();
    assert_eq!(draw(&mut p, sample(&e, 0., 0., 2)).len(), 8);
}
#[test]
fn world_local_inheritance_stretch_and_alpha_order() {
    let mut e = [emitter(), emitter(), emitter()];
    e[0].inherit = 1.;
    e[1].space = ParticleSpace::Local;
    e[1].blend = TrailBlend::Alpha;
    e[2].source = ParticleSource::Point { z: 10. };
    e[2].blend = TrailBlend::Alpha;
    let mut p = Particles::default();
    draw(&mut p, sample(&e, 0., 0., 0));
    draw(&mut p, sample(&e, 0.5, 1., 1));
    let v = draw(&mut p, sample(&e, 1., 3., 1));
    assert_eq!(center(&v, 0), 2.);
    assert!((v[1].position[0] - v[0].position[0] - 1.6).abs() < 1e-5);
    assert_eq!(center(&v[4..], 2), 10.);
    assert_eq!(center(&v[8..], 0), 3.);
}
#[test]
fn dynamic_paints_bad_camera_and_short_copy() {
    let e = [emitter()];
    let mut p = Particles::default();
    draw(&mut p, sample(&e, 0., 0., 0));
    let updates = [FramePaint::Rate(4.), FramePaint::Solid([0, 255, 0])].map(|paint| FrameUpdate {
        target: FrameTarget::Particle(0),
        paint,
    });
    let mut bad = sample(&e, 1., 0., 1);
    bad.camera.up = bad.camera.right;
    assert!(p.render(bad, &mut [], &mut [], true).is_none());
    let mut v = [ParticleVertex::default(); 8];
    let s = || Sample {
        updates: &updates,
        ..sample(&e, 0.5, 0., 0)
    };
    assert_eq!(
        p.render(s(), &mut v, &mut [0; 11], true).unwrap().additive,
        2
    );
    assert_eq!(v[0], ParticleVertex::default());
    let v = draw(&mut p, s());
    assert_eq!(v.len(), 8);
    assert_eq!(v[0].rgb, [0., 2., 0.]);
    assert_eq!(v[0].intensity, 0.875);
}
#[test]
fn gravity_with_and_without_drag() {
    let mut e = [emitter(), emitter()];
    e[0].gravity = 1.;
    e[1].gravity = 1.;
    e[1].drag = 1.;
    let mut p = Particles::default();
    draw(&mut p, sample(&e, 0., 0., 1));
    let v = draw(&mut p, sample(&e, 1., 0., 1));
    assert!((center(&v, 1) + 4.905).abs() < 1e-5);
    assert!((center(&v[4..], 1) + 9.81 / std::f32::consts::E).abs() < 1e-5);
}

#[test]
fn gradient_and_diameter_follow_age() {
    let mut e = [emitter()];
    e[0].end_size = 0.;
    e[0].color = TrailColor::Gradient(vec![
        GradientStop {
            position: 0.,
            color: BladeColor::PlayerColor,
        },
        GradientStop {
            position: 1.,
            color: BladeColor::FixedSrgb([0, 0, 255]),
        },
    ]);
    let mut p = Particles::default();
    draw(&mut p, sample(&e, 0., 0., 1));
    let v = draw(&mut p, sample(&e, 1., 0., 1));
    assert_eq!(v[0].uv, [-1., -1.]);
    assert_eq!(v[0].bloom, 0.5);
    assert_eq!(v[0].intensity, 0.5);
    assert_eq!(v[0].shape, 3);
    assert_eq!(v[0].rgb[0], v[0].rgb[2]);
    assert!((v[0].rgb[0] - 0.43172).abs() < 1e-4);
    assert!((v[1].position[0] - v[0].position[0] - 0.05).abs() < 1e-6);
    assert!(draw(&mut p, sample(&e, 2., 0., 1)).is_empty());
}
