use scriptsaber_abi::{TrailFrame, TrailProjection, TrailSection};
use scriptsaber_geometry::trail::{
    TrailHistorySample, TrailSettings, TrailState, update_trail_geometry,
};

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
