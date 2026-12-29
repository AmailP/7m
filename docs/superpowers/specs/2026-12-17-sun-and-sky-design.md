# Sun and sky for the real day: design

## Intent

The owner wants the sun to stand where it really stands over the scene today, to rise and
set at the real times with realistic light and sky colours, and later to see the real
day's clouds. A time shift in the settings lets the player move away from the clock (to
drive at sunset at lunchtime, or in daylight in the evening).

## Stages

1. **Sun, sky and time shift** (this design, built first).
2. **Clouds from point data**: low, middle and high cloud cover and wind for the scene's
   location, fetched once at start from Open-Meteo (CC BY 4.0 data; the free service is
   for non-commercial use), with generated cloud shapes matching those amounts. Off by
   default and switched on in the drawer; a clear sky with no network.
3. **Clouds placed from the satellite cloud mask**: EUMETSAT Meteosat derived products
   (cloud mask, and on the newer satellites cloud-top height and optical thickness), which
   the EUMETSAT Data Policy lists as "Core": free and unrestricted, CC BY 4.0, live. Needs
   a EUMETSAT account and key and a netCDF/GRIB reader.

Stages 2 and 3 get their own designs; nothing in stage 1 is built for them beyond keeping
the sky's code open to a cloud layer.

## Goals (stage 1)

- The sun's direction computed for the scene's latitude and longitude (`origin_latlon` of
  the baked scene; for the parking lot, the same point as the road scene) and the shown
  date and time, with a published solar position algorithm (NOAA's, after Meeus; about
  0.01 degree). Atmospheric refraction near the horizon included.
- Shown time = the computer's clock (converted to UTC) + the time shift. The sun moves with
  it as the session goes on.
- A sun disc in the sky.
- The sky's colours, the haze/fog colour, the sun's colour and strength, the ambient light
  and the shaded-side fill (`SkyFill`) all follow the sun, so noon, golden hour, sunset and
  dusk come out of the model, not from hand-picked colour sets.
- **Time shift** in the drawer: hours, from -12 to +12 h, step 15 minutes, saved with the
  settings; the drawer shows the real and the shown local time (Europe/Rome) and today's
  sunrise and sunset at the scene.
- A command-line `--time` (a date and time, or an offset) for screenshots and the owner's
  note sets: the notes' `.txt` and `--shots` lines carry the shown time so a view
  re-renders under the same sun.

## Non-goals

- Night lighting (street lamps, headlights, a night sky with moon and stars).
- Clouds (stages 2 and 3).
- The browser build: it must still compile, and keeps today's painted midday sky, fixed
  sun and lights, with no time shift (call by Claude).
- Weather effects on the road (wet surface, rain).

## Anti-goals

- Hand-tuned colour tables per time of day: the colours come from a scattering model.
- A frame rate under 60 fps on the Tusa road at any time of day.
- Any change to the physics, the roadster's trace or the self-test's existing lines. The
  self-test and the tests never read the wall clock: they use a fixed time.

## Constraints

- Bevy 0.20, desktop builds; WebGL2 (the browser) has no compute shaders.
- The 3D view renders into an image target without HDR today (`camera.rs`); Bevy's
  physically based atmosphere needs an HDR camera.
- The shadow cascades must keep working as the sun moves; very low sun makes long shadows
  and shadow-map acne to watch for. (Later, 19 December 2026: past the last cascade Bevy
  draws everything sunlit, so at dawn road beyond the 140 m reach of `high` showed in the
  sun and fell into the hills' shade as the car neared it. `high` now reaches 650 m, the
  trees' draw range, with 4096-texel maps; figures and cost in `docs/design.md`, "The
  ground's shadows".)
- Every assumed value flagged with its basis (AGENTS.md).

## Night until night lighting exists (call by Claude; the owner did not object)

(Replaced on 28 December 2026: the cars have lamps, and after dusk it gets dark; `docs/design.md`,
"The cars' lamps".)

The sun's position is always the true one for the shown time, but the light is not let
fall below its level at the end of civil twilight (sun 6 degrees below the horizon): after
dusk the scene stays in a deep-blue twilight, drivable without lamps. This is a stand-in,
flagged as such in the code and the manual, removed when night lighting is built. The
drawer's time shift is the way to daylight.

## Approaches considered

- **Bevy's physically based atmosphere** (`Atmosphere` on the camera, the sun as its light):
  multiple scattering computed on the GPU, correct colours at every sun angle including
  twilight, and aerial perspective for the far hills. Needs the 3D view in HDR (and its
  tonemapping and exposure reviewed for every scene), and costs GPU time every frame.
- **Our own analytic sky model** on the existing dome (a published clear-sky model such as
  Preetham or Hosek-Wilkie, evaluated per dome vertex on the CPU when the sun moves): almost
  free, works in any renderer, less rich in twilight, and the haze/fog and light colours
  derived from the same model.
- **Keyframed colour sets** for dawn, noon, dusk: rejected, hand-picked colours (anti-goal).

**Chosen:** Bevy's atmosphere, measured first. The sky model is chosen once at start from
the saved preset; the automatic quality governor never switches it mid-drive (call by
Claude). If the Tusa road cannot hold 60 fps with it
at the low and medium presets, those presets use the analytic dome instead (and the browser
keeps its painted dome).

## iPad (call by Claude)

Not in this round: the iPad build keeps today's sky, like the browser, until its touch menu
has room for the time shift.

## Left to the builder

- Where the sun and sky code lives (a new `sky.rs` beside `world.rs` is suggested).
- Exposure handling across noon and twilight once the view is HDR.
- How the shown time is passed to offscreen runs and recorded in the notes' `.txt`.
- The time-zone conversion (Europe/Rome with its daylight-saving rule) without a new
  dependency if possible; a new crate needs its reason given.
- Tests: solar position against published values for given dates and places; sunrise and
  sunset times at the scene; the light never below the twilight floor; the self-test
  unchanged.

## Docs and pictures

Manual (the time shift, the twilight stand-in), the help card only if a key is added,
`docs/developing.md` (`--time`), `docs/design.md` (the sky model and its limits),
CHANGELOG, and new screenshots at sunrise, noon and sunset on the Tusa road.
