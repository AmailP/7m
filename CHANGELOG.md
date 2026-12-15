# Changelog

## Unreleased

- New default keys: the arrows or W A S D drive, Space is the handbrake, K or E shifts up
  and M or Q shifts down. The engine swap moved from E to L, the engine sound from M to V
  the screenshot with notes from K to I (F12 still works) and the next scene from N to G.
  N now selects neutral at once, as clicking the gamepad's right stick does. R, Backspace,
  C, B, F, P and T are unchanged.
- The keyboard can be remapped: the setup drawer's new **Keyboard** tab lists every action
  with its one or two keys; click a slot and press a key. A key that another action has is
  taken only after a confirming click, the driving controls always keep a key, H, F1,
  Tab, Esc and the F keys stay fixed, and **Reset to defaults** brings the layout back.
  Saved in `controls.json` under `"keyboard"` (files without it get the defaults). The help
  screen, the HUD and the telemetry panel show the keys as bound.
- Off the road the car drives on the ground that is drawn. The terrain around the car
  (160 m, 100 m on `low`) is drawn at its full 2 m detail wherever you are, rebuilt as you
  drive; away from the roads it was drawn at 4-16 m, up to 0.5-1 m off the ground the
  wheels felt on hillsides and metres on rock. The wheels now feel the 2 m mesh's own
  triangles rather than a smooth surface between the height samples (a few decimetres
  apart on rough ground).

## 0.2.1

- Gamepad: the stick turns the steering wheel no faster than hands can (800 deg/s of steering wheel, about 0.4 s from straight to full lock), with the input aids on or off.
- Removed the short early test road scene (`ss113`); Tusa to Cefalù is the real-road scene.
- Gamepad: flick steering, on by default. A quick flick of the stick to the edge now turns
  the wheels steadily at the keyboard's rate for as long as it lasts and lets them come
  back like a released key, so a short flick is a small correction instead of a
  near-full-lock jab; small and slow stick movements stay proportional, and catching a
  slide is unchanged. A switch in the Controller tab (F2), "flick steering", turns it off
  (saved in `controls.json`).

## 0.2.0

- The game is now called just "7m" (it was "7m: Parking Lot Drift").
- Windows package: one-click launchers for the road and the parking lot, a short how-to, and "Send my notes", which packs the notes folder into one zip to send.
- Real road: 29 km of the SS113 coast road from Castel di Tusa to Cefalù, baked from open
  map and lidar data and streamed while driving, with Castel di Tusa's streets, station
  and car parks drivable. The scene is inside every package (credits: `SCENE-LICENCE.md`).
- Windows build (64-bit, zip).
- Graphics quality presets (`--quality low|medium|high|auto`) with a frame-rate governor,
  and `--bench`.
- Parked vehicles in the villages, screenshot key (K or F12) that records where the view is.
- Notes on screenshots: after K the game holds still; click the picture to pin numbered notes,
  saved with the picture, a pinned copy and the ground point of each note to `7m-notes` on
  the Desktop.
- Web build (experimental).
- New help screen (H, F1 or Start): a centred card with the keys in sections, drawn as
  keycaps, and the scene credits.
- The speed is now a dial beside the rev counter, as on the car's dash.
- Setup drawer: the "Changed from default" list puts each value under its name, so long
  names no longer run into the values.
- The README is now short; the details moved to `docs/manual.md`, `docs/real-roads.md` and
  `docs/developing.md`.

## 0.1.0 (2026-12-11)

First public release.

- Parking-lot drift game with sim-level physics: RK4 at 1 kHz, flexible spaceframe
  (FEM, reduced to its lowest elastic modes), link suspension, Magic Formula tyres with
  enveloping contact on 3D ground, engine, clutch, gearbox and limited-slip differential.
- Two engines (2.0 l / 180 bhp and 1.6 l / 135 bhp), switchable while driving.
- Keyboard, gamepad, and steering wheel with pedals (bindings learnt in the Controller
  tab); force feedback for Logitech wheels of the G29 family.
- Setup drawer with every tunable, named setups, telemetry plots, 5-minute replay.
- Live-tuning control channel (`--control`, off by default) and the `m7-mcp` server.
- User files in a per-user folder (`M7_HOME` overrides).
- macOS app bundle and dmg; Linux AppDir build script.
