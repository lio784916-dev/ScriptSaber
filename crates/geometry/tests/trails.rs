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
fn matches_legacy_at_adjacent_subdivision_thresholds() {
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
    // The two Y values in each view are adjacent f32 values on opposite sides
    // of the first split in the old C# implementation.
    for (projection, middle_y, expected) in [
        (TrailProjection::default(), 0.007129157, 3),
        (TrailProjection::default(), 0.0071291574, 4),
        (screen, 0.0071291584, 3),
        (screen, 0.007129159, 5),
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
                    tip: [x, y, 1.0],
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
