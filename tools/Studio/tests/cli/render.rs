use super::*;

const WIDTH: usize = 1040;
const HEIGHT: usize = 384;
const BETWEEN_SABERS: usize = 220;

type Pixel = [u8; 3];

fn pixels(studio: &Studio, name: &str) -> Vec<Pixel> {
    let png = fs::read(studio.path(name)).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&png[12..16], b"IHDR");
    assert_eq!(
        u32::from_be_bytes(png[16..20].try_into().unwrap()) as usize,
        WIDTH
    );
    assert_eq!(
        u32::from_be_bytes(png[20..24].try_into().unwrap()) as usize,
        HEIGHT
    );
    assert_eq!(&png[24..29], &[8, 2, 0, 0, 0]);
    assert_eq!(&png[37..41], b"IDAT");

    // Studio emits RGB rows with the None filter in stored DEFLATE blocks.
    let mut input = &png[43..];
    let mut raw = Vec::new();
    loop {
        let header = input[0];
        assert!(header <= 1);
        let length = u16::from_le_bytes([input[1], input[2]]);
        assert_eq!(!length, u16::from_le_bytes([input[3], input[4]]));
        let end = 5 + usize::from(length);
        raw.extend_from_slice(&input[5..end]);
        input = &input[end..];
        if header == 1 {
            break;
        }
    }
    assert_eq!(raw.len(), HEIGHT * (1 + 3 * WIDTH));
    raw.as_chunks::<{ 1 + 3 * WIDTH }>()
        .0
        .iter()
        .flat_map(|row| {
            assert_eq!(row[0], 0);
            row[1..].as_chunks::<3>().0.iter().copied()
        })
        .collect()
}

fn assert_blade_change(before: &[Pixel], after: &[Pixel], left: bool) {
    let mut visibly_brighter = 0;
    for (index, (&base, &frame)) in before.iter().zip(after).enumerate() {
        if base == frame {
            continue;
        }
        let [x, y] = [index % WIDTH, index / WIDTH];
        assert!(
            (16..680).contains(&x),
            "section or border changed at {x},{y}"
        );
        assert_eq!(
            y < BETWEEN_SABERS,
            left,
            "the other saber changed at {x},{y}"
        );
        visibly_brighter += usize::from(
            frame[1].saturating_sub(base[1]) > 60 && frame[2].saturating_sub(base[2]) > 40,
        );
    }
    assert!(
        visibly_brighter > 1_000,
        "only {visibly_brighter} pixels visibly used the fast color"
    );
}

#[test]
fn etched_render_applies_frame_color_to_each_saber_independently() {
    let studio = Studio::new();
    studio.success(
        &["example", "etched-saber"],
        "step 22\nrender base.png\n\
         speed left 0\nspeed right 8\nframe on\nrender right-frame.png\n\
         speed left 8\nspeed right 0\nrender left-frame.png\ndump frame.toml\n\
         frame off\nrender frame-off.png\n",
    );
    let base = pixels(&studio, "base.png");
    assert_blade_change(&base, &pixels(&studio, "right-frame.png"), false);
    assert_blade_change(&base, &pixels(&studio, "left-frame.png"), true);
    assert_eq!(base, pixels(&studio, "frame-off.png"));

    studio.success(&["restore", "frame.toml"], "render restored.png\n");
    assert_eq!(
        fs::read(studio.path("left-frame.png")).unwrap(),
        fs::read(studio.path("restored.png")).unwrap()
    );
}

fn red_bounds(pixels: &[Pixel], ys: std::ops::Range<usize>) -> Option<[[usize; 2]; 2]> {
    let mut bounds = None;
    for y in ys {
        for x in 16..680 {
            let [r, g, b] = pixels[y * WIDTH + x].map(u16::from);
            if r > 80 && g * 2 < r && b * 2 < r {
                let [lo, hi] = bounds.get_or_insert([[x, y]; 2]);
                *lo = [lo[0].min(x), lo[1].min(y)];
                *hi = [hi[0].max(x), hi[1].max(y)];
            }
        }
    }
    bounds
}

fn assert_bounds(actual: Option<[[usize; 2]; 2]>, expected: [[usize; 2]; 2]) {
    let actual = actual.expect("no saber-colored pixels in this region");
    assert!(
        actual
            .as_flattened()
            .iter()
            .zip(expected.as_flattened())
            .all(|(actual, expected)| actual.abs_diff(*expected) <= 2),
        "expected bounds {expected:?} but got {actual:?}"
    );
}

#[test]
fn swing_trail_adds_color_in_front_of_the_mesh_without_changing_the_static_view() {
    let studio = Studio::new();
    studio.success(
        &["example", "compact-prism-core"],
        "step 3\nswing on\nswing time 0.25\nrender trail.png\nswing off\nrender static.png\n",
    );
    let trail = pixels(&studio, "trail.png");
    let static_image = pixels(&studio, "static.png");

    // At 0.25 s the swing angle is zero, so the mesh matches the static pose and
    // every changed pixel comes from the additive trail.
    let mut changed = 0;
    let mut strongest_red = 0_u16;
    for (index, (&trail, &static_pixel)) in trail.iter().zip(&static_image).enumerate() {
        if trail == static_pixel {
            continue;
        }
        let [x, y] = [index % WIDTH, index / WIDTH];
        assert!(
            (16..680).contains(&x),
            "the section panel changed at {x},{y}"
        );
        assert!((50..368).contains(&y), "a border changed at {x},{y}");
        for (after, before) in trail.into_iter().zip(static_pixel) {
            assert!(
                after >= before,
                "the trail darkened a channel at {x},{y}: {trail:?} < {static_pixel:?}"
            );
        }
        changed += 1;
        strongest_red = strongest_red.max(u16::from(trail[0]) - u16::from(static_pixel[0]));
    }
    assert!(changed > 5_000, "only {changed} pixels received the trail");
    assert!(
        strongest_red > 64,
        "the brightest trail pixel lifted red by only {strongest_red}"
    );
}

#[test]
fn swing_trail_uses_frame_color_updates() {
    let studio = Studio::new();
    studio.write(
        "trail-color.scriptsaber",
        "blade { let body = box(10mm, 10mm, 1000mm).move(z = 500mm) }\n\
         grip {}\n\
         trail { let ribbon = plane(bottom = 100mm, top = 500mm, color = #112233) }\n\
         on frame {\n\
             let t = (saber.speed / (8m / 1s)).clamp(0, 1)\n\
             trail.ribbon.color(mix(#112233, #AABBCC, t))\n\
         }\n",
    );
    let output = studio.success(
        &["open", "trail-color.scriptsaber"],
        "step 3\nframe on\nswing on\nmotion 0\nmotion 0.25\n",
    );
    let mut lines = output.lines().filter(|line| !line.is_empty()).rev();
    let moving: Value = serde_json::from_str(lines.next().unwrap()).unwrap();
    let start: Value = serde_json::from_str(lines.next().unwrap()).unwrap();
    let start_color = start["hands"]["left"]["trails"][0]["colorsSrgb"][0]
        .as_array()
        .unwrap();
    let moving_color = moving["hands"]["left"]["trails"][0]["colorsSrgb"][0]
        .as_array()
        .unwrap();
    assert_eq!(start_color, &vec![json!(0x11), json!(0x22), json!(0x33)]);
    assert_ne!(start_color, moving_color);
    assert_eq!(
        moving["hands"]["left"]["trails"][0]["bloomAlphas"][0],
        json!(0.0)
    );
}

#[test]
fn swing_trail_uses_static_gradient_colors() {
    let studio = Studio::new();
    studio.write(
        "trail-gradient.scriptsaber",
        "blade { let body = box(10mm, 10mm, 1000mm).move(z = 500mm) }\n\
         grip {}\n\
         trail { let ribbon = plane(bottom = 100mm, top = 500mm, color = gradient(0 #112233, 1 #AABBCC)) }\n\
         on frame {}\n",
    );
    let output = studio.success(
        &["open", "trail-gradient.scriptsaber"],
        "step 3\nswing on\nmotion 0\nmotion 0.25\n",
    );
    let mut lines = output.lines().filter(|line| !line.is_empty()).rev();
    let _moving: Value = serde_json::from_str(lines.next().unwrap()).unwrap();
    let start: Value = serde_json::from_str(lines.next().unwrap()).unwrap();
    let start_colors = start["hands"]["left"]["trails"][0]["colorsSrgb"]
        .as_array()
        .unwrap();
    assert_eq!(start_colors.first().unwrap(), &json!([170, 187, 204]));
    assert_eq!(start_colors.last().unwrap(), &json!([17, 34, 51]));
    assert_ne!(start_colors.first(), start_colors.last());
    assert_eq!(
        start["hands"]["left"]["trails"][0]["bloomAlphas"][0],
        json!(0.0)
    );
}

#[test]
fn render_uses_independent_poses_and_a_shared_orbit_camera() {
    let studio = Studio::new();
    studio.write(
        SOURCE,
        "blade { let body = box(50mm, 50mm, 400mm).move(z = 200mm).color(#FF4400) }",
    );
    studio.success(
        &["open", SOURCE],
        "step 3\ncamera set 0 0 0 1 0 0 0\nrender default-pose.png\n\
         pose right set true 0 -0.17 0.10 0 180 0\nrender moved.png\n\
         pose right set false 0 -0.17 0.10 0 180 0\nrender hidden.png\n\
         camera set 0 0 90 2 0 0 0.10\nrender orbit.png\ndump pose.toml\n",
    );
    let default_pose = pixels(&studio, "default-pose.png");
    let moved = pixels(&studio, "moved.png");
    let hidden = pixels(&studio, "hidden.png");
    let orbit = pixels(&studio, "orbit.png");

    let left = 0..BETWEEN_SABERS;
    let right = BETWEEN_SABERS..HEIGHT;
    assert_bounds(
        red_bounds(&default_pose, left.clone()),
        [[348, 113], [611, 146]],
    );
    assert_bounds(
        red_bounds(&default_pose, right.clone()),
        [[348, 272], [611, 304]],
    );
    assert_eq!(
        red_bounds(&default_pose, left.clone()),
        red_bounds(&moved, left.clone())
    );
    assert_bounds(red_bounds(&moved, right.clone()), [[150, 305], [413, 337]]);
    assert_eq!(red_bounds(&moved, left.clone()), red_bounds(&hidden, left));
    assert_eq!(red_bounds(&hidden, right), None);
    assert_bounds(red_bounds(&orbit, 0..HEIGHT), [[379, 176], [395, 307]]);

    for image in [&moved, &hidden, &orbit] {
        for (current, default) in image
            .as_chunks::<WIDTH>()
            .0
            .iter()
            .zip(default_pose.as_chunks::<WIDTH>().0)
        {
            assert_eq!(current[680..], default[680..]);
        }
    }

    fs::remove_file(studio.path(SOURCE)).unwrap();
    studio.success(&["restore", "pose.toml"], "render restored-orbit.png\n");
    assert_eq!(
        fs::read(studio.path("orbit.png")).unwrap(),
        fs::read(studio.path("restored-orbit.png")).unwrap()
    );
}
