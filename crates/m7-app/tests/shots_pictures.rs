//! `--shots` draws what `--screenshot` draws, at any size of the scene: on `low` a picture of 1600x900 is over the
//! level's pixels, so the 3D view is drawn smaller and shown enlarged (`camera::fit_view`), without the HUD's camera.

use bevy::image::{CompressedImageFormats, Image, ImageSampler, ImageType};
use std::path::{Path, PathBuf};
use std::process::Command;

fn picture(path: &Path) -> (u32, u32, Vec<u8>) {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let kind = ImageType::Extension("png");
    let i = Image::from_buffer(
        &bytes,
        kind,
        CompressedImageFormats::NONE,
        true,
        ImageSampler::Default,
        Default::default(),
    );
    let i = i.unwrap();
    (i.width(), i.height(), i.data.clone().unwrap())
}

/// The game with these options, in a hidden window, its files in `home`.
fn run(home: &Path, options: &[&str]) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_7m"));
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("M7_") {
            cmd.env_remove(&k);
        }
    }
    cmd.args(options).args([
        "--at",
        "circuit",
        "--size",
        "1600x900",
        "--time",
        "2026-06-21T15:00",
    ]);
    let out = cmd
        .env("M7_HOME", home)
        .env("M7_SNAPSHOT_AT_FRAME", "999999")
        .output()
        .expect("7m runs");
    assert!(
        out.status.success(),
        "{options:?}:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The upper middle of the picture, which the HUD leaves free, is the same to a step or two of 255 (in the
/// screenshot the car settles by the clock, so not to the bit).
#[test]
#[ignore = "needs a graphics card"]
fn a_picture_from_a_list_is_the_screenshot_without_the_hud() {
    let home = std::env::temp_dir().join(format!("m7-shots-pictures-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let file = |name: &str| -> PathBuf { home.join(name) };
    for level in ["low", "high"] {
        let (one, listed, list) = (file("one.png"), file("listed.png"), file("shots.txt"));
        run(
            &home,
            &["--screenshot", one.to_str().unwrap(), "--quality", level],
        );
        std::fs::write(&list, format!("{} circuit chase\n", listed.display())).unwrap();
        run(
            &home,
            &["--shots", list.to_str().unwrap(), "--quality", level],
        );
        let (a, b) = (picture(&one), picture(&listed));
        assert_eq!((a.0, a.1), (1600, 900));
        assert_eq!((a.0, a.1), (b.0, b.1), "{level}");
        let (mut light, mut apart, mut n) = (0.0, 0.0, 0.0);
        for y in 150..450 {
            for x in 450..1150 {
                let at = 4 * (y * 1600 + x);
                for c in at..at + 3 {
                    light += f64::from(b.2[c]);
                    apart += f64::from(a.2[c].abs_diff(b.2[c]));
                    n += 1.0;
                }
            }
        }
        assert!(
            light / n > 40.0,
            "{level}: a picture of brightness {:.1}",
            light / n
        );
        assert!(
            apart / n < 2.0,
            "{level}: {:.2} of 255 apart on the mean",
            apart / n
        );
    }
    std::fs::remove_dir_all(&home).unwrap();
}
