# Changelog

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
