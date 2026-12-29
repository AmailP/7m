# Why this copy is here

This is gilrs-core 0.6.8, which reads the gamepads and wheels under Bevy, as published on
crates.io (its examples left out), with one correction by the project itself: commit
`409fef63b6ec181aca93036b927014bf37be7832` of <https://gitlab.com/gilrs-project/gilrs>,
25 October 2026, the part in `src/platform/macos/`.

On macOS 0.6.8 gives the D-pad's names to buttons 16 to 19. The D-pad of a device that has
those buttons (a G29 has 25) then never reaches the game: gilrs's filter that makes D-pad
presses of a hat switch stands back, and Bevy drops what is left.

The other change is ours: `src/lib.rs` begins by allowing its own warnings, as cargo does for a
crate from crates.io.

It is a copy and not a pin to that commit, because the commit's tree also changes how rumble is
found on Linux, and a pin would make every clean build fetch from two more hosts.

It goes when a release later than 0.6.8 holds the correction: update the crate, then delete this
folder and the `[patch.crates-io]` entry in the workspace's `Cargo.toml`.

The licence is the project's: MIT or Apache 2.0, both texts beside this file.
