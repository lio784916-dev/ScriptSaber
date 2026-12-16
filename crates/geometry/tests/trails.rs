use scriptsaber_abi::{TrailFrame, TrailProjection, TrailSection};
use scriptsaber_geometry::trail::{
    TrailHistorySample, TrailSettings, TrailState, update_trail_geometry,
};

#[test]
fn last_stop_wins_at_every_duplicate_in_static_and_frame_paints() {
    use scriptsaber_geometry::trail::{sample_frame_color, sample_trail_color};
    use scriptsaber_model::{
        BladeColor, FrameGradient, FramePaint, GradientStop, TrailColor, TrailSample,
    };
    for (positions, age, winner) in [
        ([0., 0., 0.5, 1.], 0., 1),
        ([0., 0.5, 0.5, 1.], 0.5, 2),
        ([0., 0.5, 1., 1.], 1., 3),
        ([0.5; 4], 0.5, 3),
    ] {
        let stops: Vec<_> = positions
            .into_iter()
            .enumerate()
            .map(|(index, position)| GradientStop {
                position,
                color: if index == winner {
                    BladeColor::PlayerColor
                } else {
                    BladeColor::FixedSrgb([255, 0, 0])
                },
            })
            .collect();
        let paint = FramePaint::Gradient(FrameGradient::new(&stops).unwrap());
        let player = [10, 20, 30];
        let expected = TrailSample {
            color_srgb: player,
            bloom_alpha: 0.75,
        };
        assert_eq!(
            sample_trail_color(&TrailColor::Gradient(stops), age, player, 0.75),
            expected
        );
        assert_eq!(sample_frame_color(&paint, age, player, 0.75), expected);
    }
}

#[test]
fn subdivision_respects_world_and_screen_tolerances() {
    let screen = TrailProjection {
        matrix: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
        width: 1500.0,
        height: 1500.0,
    };
    let settings = TrailSettings {
        kind: 1,
        bottom: 0.033,
        top: 0.7,
        duration: 0.125,
        opacity: 0.73,
        ..TrailSettings::default()
    };
    for (projection, middle_y, expected) in [
        (TrailProjection::default(), 0.0039, 3),
        (TrailProjection::default(), 0.0041, 5),
        (screen, 0.0039, 3),
        (screen, 0.0041, 5),
    ] {
        let mut state = TrailState::default();
        let mut history = [TrailHistorySample::default(); 3];
        let mut sections = [TrailSection::default(); 17];
        let mut count = 0;
        for (time, x, y) in [
            (0.0, 0.0, 0.0),
            (0.03125, 0.1, middle_y),
            (0.0625, 0.2, 0.0),
        ] {
            count = update_trail_geometry(
                &mut state,
                &mut history,
                TrailFrame {
                    time,
                    bottom: [x, y, 0.0],
                    rotation: [0., 0., 0., 1.],
                },
                settings,
                projection,
                &mut sections,
            )
            .unwrap();
        }
        assert_eq!(count, expected);
        assert_eq!(sections[0].joins_previous, 0);
        assert!(
            sections[1..count]
                .iter()
                .all(|section| section.joins_previous == 1)
        );
    }
}

fn frame(t: f32, x: f32, y: f32) -> TrailFrame {
    TrailFrame {
        time: t / 128.,
        bottom: [x, y, 0.],
        rotation: [0., 0., 0., 1.],
    }
}

struct Playback {
    state: TrailState,
    history: [TrailHistorySample; 12],
    settings: TrailSettings,
    projection: TrailProjection,
}

impl Playback {
    fn new(kind: u32) -> Self {
        Self {
            state: Default::default(),
            history: Default::default(),
            settings: TrailSettings {
                kind,
                top: 1.,
                z: 1.,
                duration: 0.25,
                opacity: 1.,
                ..Default::default()
            },
            projection: Default::default(),
        }
    }

    fn push(&mut self, pose: TrailFrame) -> Vec<TrailSection> {
        let mut out = vec![TrailSection::default(); 100];
        let count = update_trail_geometry(
            &mut self.state,
            &mut self.history,
            pose,
            self.settings,
            self.projection,
            &mut out,
        )
        .unwrap();
        out.truncate(count);
        out
    }
}

fn at(sections: &[TrailSection], t: f32) -> TrailSection {
    *sections.iter().find(|s| s.time == t / 128.).unwrap()
}

fn close(a: [f32; 3], b: [f32; 3]) {
    assert!(
        a.into_iter().zip(b).all(|(x, y)| (x - y).abs() < 2e-6),
        "{a:?} != {b:?}"
    );
}

#[test]
fn two_poses_follow_a_screw_and_preserve_roll_pivot_and_blade_length() {
    for rise in [0., 0.3] {
        // Turning about world Z keeps the blade direction unchanged. Only
        // the measured roll can recover the circular path of the offset grip.
        let mut plane = Playback::new(1);
        let mut line = Playback::new(2);
        let a = frame(0., 1., 0.);
        let mut b = frame(4., 0., 1.);
        b.bottom[2] = rise;
        b.rotation = [0., 0., -1., -1.];
        for play in [&mut plane, &mut line] {
            assert!(play.push(a).is_empty());
        }
        let p = plane.push(b);
        let l = line.push(b);
        assert_eq!(p.len(), l.len());
        assert_eq!(p[0].first, a.bottom);
        assert_eq!(p.last().unwrap().first, b.bottom);
        assert!(p.len() > 2);
        for (s, t) in p.iter().zip(l) {
            let u = s.time / b.time;
            let (y, x) = (u * std::f32::consts::FRAC_PI_2).sin_cos();
            close(s.first, [x, y, rise * u]);
            close(s.second, [x, y, rise * u + 1.]);
            close(t.first, s.second);
            assert!((t.direction.iter().map(|v| v * v).sum::<f32>() - 1.).abs() < 1e-5);
        }
    }
}

#[test]
fn irregular_observations_refine_the_first_and_latest_intervals_then_reverse_in_time() {
    let mut play = Playback::new(1);
    let sample = |t: f32| frame(t, t * 0.1, (t - 4.).powi(2) * 0.03);
    play.push(sample(0.));
    let pair = play.push(sample(2.));
    assert_eq!(pair.len(), 2);
    let three = play.push(sample(6.));
    close(at(&three, 1.).first, sample(1.).bottom);
    close(at(&three, 4.).first, sample(4.).bottom);
    let d = frame(9., 0.9, 1.2);
    let four = play.push(d);
    // D adds 0.45 * t(t-2)(t-6) / (9*7*3) to the parabola.
    close(at(&four, 4.).first, [0.4, -0.45 * 16. / 189., 0.]);
    close(at(&four, 1.).first, at(&three, 1.).first);
    let mut reverse = Playback::new(1);
    let mut back = Vec::new();
    for mut pose in [d, sample(6.), sample(2.), sample(0.)] {
        pose.time = 9. / 128. - pose.time;
        back = reverse.push(pose);
    }
    for s in four
        .iter()
        .filter(|s| (2.0 / 128.0..=6.0 / 128.0).contains(&s.time))
    {
        close(at(&back, 9. - 128. * s.time).first, s.first);
    }
}

#[test]
fn finalized_sections_survive_reprojection_expiry_and_retry() {
    use scriptsaber_geometry::trail::TrailGeometryError;
    let mut play = Playback::new(2);
    play.settings.duration = 10. / 128.;
    let sample = |t: f32| frame(t, t * 0.05, (t - 4.).powi(2) * 0.02);
    for t in [0., 2., 6.] {
        play.push(sample(t));
    }
    let original = (play.state, play.history);
    let mut short = [TrailSection::default(); 1];
    let Err(TrailGeometryError::BufferTooSmall { sections, .. }) = update_trail_geometry(
        &mut play.state,
        &mut play.history,
        sample(9.),
        play.settings,
        play.projection,
        &mut short,
    ) else {
        panic!("expected short output")
    };
    assert_eq!(original, (play.state, play.history));
    assert_eq!(short, [TrailSection::default()]);
    let fixed = play.push(sample(9.));
    assert_eq!(sections, fixed.len());
    play.projection = TrailProjection {
        width: 1.,
        height: 1.,
        matrix: [
            [1., 0., 0., 0.],
            [0., 1., 0., 0.],
            [0., 0., 0., 0.],
            [0., 0., 0., 1.],
        ],
    };
    let later = play.push(sample(12.));
    assert_eq!(play.state.sample_count, 4);
    assert_eq!(later[0].age, 1.);
    assert_eq!(later[0].joins_previous, 0);
    let old: Vec<_> = fixed
        .iter()
        .filter(|s| (2.0 / 128.0..=6.0 / 128.0).contains(&s.time))
        .collect();
    assert!(old.len() > 2);
    for (a, b) in old.iter().zip(&later) {
        assert_eq!(
            (a.time, a.first, a.direction),
            (b.time, b.first, b.direction)
        );
        assert!(b.intensity < a.intensity);
    }
    let clipped = play.push(sample(13.25));
    close(clipped[0].first, [0.1625, 0.01125, 1.]);
    assert_eq!(clipped[0].age, 1.);
    assert_eq!(at(&clipped, 4.).direction, at(&fixed, 4.).direction);
}

#[test]
fn invalid_observations_gaps_and_ambiguous_half_turns_break_the_strip() {
    for bad in [
        TrailFrame {
            rotation: [0.; 4],
            ..frame(2., 2., 0.)
        },
        TrailFrame {
            rotation: [f32::NAN; 4],
            ..frame(2., 2., 0.)
        },
        frame(2., f32::INFINITY, 0.),
        frame(f32::NAN, 2., 0.),
        TrailFrame {
            rotation: [0., 0., 1., 1e-7],
            ..frame(2., 2., 0.)
        },
        frame(15., 2., 0.),
    ] {
        let mut play = Playback::new(1);
        play.push(frame(0., 0., 0.));
        play.push(frame(1., 1., 0.));
        play.push(bad);
        let next = if bad.time > 0.1 { 16. } else { 3. };
        play.push(frame(next, 3., 0.));
        let out = play.push(frame(next + 1., 4., 0.));
        assert_eq!(
            out.iter().map(|s| s.joins_previous).collect::<Vec<_>>(),
            if next == 16. {
                vec![0, 1, 0, 1, 1]
            } else {
                vec![0, 1, 0, 1]
            }
        );
        assert!(play.push(frame(0., 0., 0.)).is_empty());
    }
}

#[test]
fn constant_translation_clips_at_the_exact_time() {
    let mut play = Playback::new(1);
    play.settings.duration = 7. / 128.;
    for t in [0., 3., 5.] {
        play.push(frame(t, t, 0.));
    }
    let out = play.push(frame(9., 9., 0.));
    assert_eq!(out.len(), 4);
    for s in out {
        close(s.first, [128. * s.time, 0., 0.]);
    }
}

#[test]
fn ambiguous_outer_log_does_not_flip_the_observed_rotation() {
    let mut play = Playback::new(1);
    // The third pose is a half turn from the first interval's midpoint.
    for t in [0., 1., 2.] {
        let angle = t * std::f32::consts::FRAC_PI_3;
        let (sin, cos) = angle.sin_cos();
        let out = play.push(TrailFrame {
            rotation: [0., sin, 0., cos],
            ..frame(t, 0., 0.)
        });
        if t == 2. {
            for s in out {
                let (x, z) = (s.time * 128. * 2. * std::f32::consts::FRAC_PI_3).sin_cos();
                close(s.second, [x, 0., z]);
            }
        }
    }
}

#[test]
fn reversing_noncommuting_rotations_preserves_the_cubic_path() {
    let mut poses = [
        frame(0., 0., 0.),
        frame(2., 0.1, 0.),
        frame(5., 0.2, 0.1),
        frame(9., 0.4, 0.),
    ];
    poses[0].rotation = [0.3, 0.1, 0., 1.];
    poses[1].rotation = [0., 0.2, -0.1, 1.];
    poses[2].rotation = [0.1, 0.4, 0.3, 1.];
    poses[3].rotation = [0.2, 0., 0.2, 1.];
    let mut forward = Playback::new(1);
    let mut backward = Playback::new(1);
    let mut a = Vec::new();
    let mut b = Vec::new();
    for (pose, mut reverse) in poses.into_iter().zip(poses.into_iter().rev()) {
        a = forward.push(pose);
        reverse.time = 9. / 128. - reverse.time;
        reverse.rotation = reverse.rotation.map(|v| -v);
        b = backward.push(reverse);
    }
    let mid = at(&a, 3.5);
    let reversed = at(&b, 5.5);
    close(mid.first, reversed.first);
    close(mid.second, reversed.second);
    for s in a {
        let length = (0..3)
            .map(|i| (s.second[i] - s.first[i]).powi(2))
            .sum::<f32>()
            .sqrt();
        assert!((length - 1.).abs() < 2e-6);
    }
}
