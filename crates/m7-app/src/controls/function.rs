//! The function table: everything a player can ask of the game through a device, one row
//! per function, as a car is one folder. A row says how the function is
//! named in files, what kind of control gives it, whose it is, when it acts, and its words
//! for the tabs and the help card. Which key, button or axis gives it is not here: that is
//! a binding.

use crate::controls::wheel_functions::Func;

/// How many functions there are.
pub const NFUNCTION: usize = 104;

// (`FunctionSet` has a bit per function.)
const _: () = assert!(NFUNCTION <= u128::BITS as usize);

/// What a player can ask for. The order is the table's (`TABLE`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Function {
    Steer,
    SteerLeft,
    SteerRight,
    Throttle,
    Brake,
    Clutch,
    Handbrake,
    ShiftUp,
    ShiftDown,
    Neutral,
    Gear1,
    Gear2,
    Gear3,
    Gear4,
    Gear5,
    Gear6,
    GearReverse,
    /// The car's own control (`input::car_control`): a roof that opens, else the 4x4 lever.
    CarControl,
    Lights,
    SignalLeft,
    SignalRight,
    Engine,
    InputAids,
    Reset,
    BackToStart,
    StartRun,
    RestartRun,
    /// The next car.
    Car,
    /// A car from the list.
    ChooseCar,
    Camera,
    Minimap,
    Body,
    NextScene,
    /// The globe of the world scene, opened and closed.
    Globe,
    /// A scene from the list.
    ChooseScene,
    EngineSound,
    Pause,
    Screenshot,
    Help,
    Drawer,
    ControllerTab,
    Telemetry,
    FullScreen,
    CourseMap,
    Quit,
    Menu,
    Accept,
    Back,
    Resume,
    Replay,
    Up,
    Down,
    Left,
    Right,
    /// The records pane's best times: by car, or by driver.
    SwitchTable,
    ReplayPlay,
    ReplayBack,
    ReplayForward,
    ReplayPrevSlide,
    ReplayNextSlide,
    ReplayFaster,
    ReplaySlower,
    ReplayFirst,
    ReplayLast,
    ReplaySeek,
    ReplaySpeed,
    GlobePanWest,
    GlobePanEast,
    GlobePanNorth,
    GlobePanSouth,
    GlobeIn,
    GlobeOut,
    GlobeNextArea,
    GlobeDrive,
    /// The bricks on this machine, or the online ones.
    GlobeSource,
    MapForward,
    MapBack,
    MapLeft,
    MapRight,
    MapUp,
    MapDown,
    MapTurnLeft,
    MapTurnRight,
    MapPitchUp,
    MapPitchDown,
    MapRollLeft,
    MapRollRight,
    MapLevel,
    MapFast,
    MapPrevLine,
    MapNextLine,
    MapFirst,
    MapLast,
    MapGoTo,
    /// The race editor's (`course_map::editor`), and what is in its hand.
    MapRace,
    MapStart,
    MapSplit,
    MapFinish,
    MapCones,
    MapRemove,
    MapUndo,
    MapTry,
    MapSave,
    MapNote,
}

/// What a function takes from the control that gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A position −1..1.
    Axis,
    /// A position 0..1.
    Value,
    /// On while the control is held.
    Held,
    /// Once for each press.
    Press,
    /// One of a list: a car, a scene, a replay speed.
    Choice,
}

/// Whose a function is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Acts on the car and the view of the player who gave it.
    Player,
    /// One for the game, taken from any player's device.
    Shared,
    /// Answers what is open, from the devices of the player it is for.
    Card,
}

/// When a function acts. The game is in one mode at a time (driving, the replay, the
/// globe, the course map); a card lies over the mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct When {
    pub driving: bool,
    /// The game is paused.
    pub replay: bool,
    pub globe: bool,
    /// The course map is open.
    pub map: bool,
    pub card: bool,
}

impl When {
    const NEVER: When = When {
        driving: false,
        replay: false,
        globe: false,
        map: false,
        card: false,
    };
    const DRIVING: When = When {
        driving: true,
        ..When::NEVER
    };
    const REPLAY: When = When {
        replay: true,
        ..When::NEVER
    };
    const GLOBE: When = When {
        globe: true,
        ..When::NEVER
    };
    const MAP: When = When {
        map: true,
        ..When::NEVER
    };
    const CARD: When = When {
        card: true,
        ..When::NEVER
    };
    /// Driving and in the replay.
    const ALWAYS: When = When {
        driving: true,
        replay: true,
        ..When::NEVER
    };
    /// In every mode: what the globe leaves working too.
    const ALWAYS_AND_GLOBE: When = When {
        globe: true,
        ..When::ALWAYS
    };
    /// Driving, and on the globe (which holds the game still).
    const DRIVING_AND_GLOBE: When = When {
        globe: true,
        ..When::DRIVING
    };
    const ALWAYS_AND_MAP: When = When {
        map: true,
        ..When::ALWAYS
    };
    const CARD_GLOBE_AND_MAP: When = When {
        card: true,
        map: true,
        ..When::GLOBE
    };

    /// Some mode has both.
    fn meets(self, other: When) -> bool {
        (self.driving && other.driving)
            || (self.replay && other.replay)
            || (self.globe && other.globe)
            || (self.map && other.map)
    }

    /// Acts in the replay and in no other mode.
    fn replay_only(self) -> bool {
        self.replay && !self.driving && !self.globe && !self.map
    }

    /// Acts while driving and in no other mode.
    pub fn driving_only(self) -> bool {
        self.driving && !self.replay && !self.globe && !self.map
    }

    /// Acts both driving and in the replay.
    fn always(self) -> bool {
        self.driving && self.replay
    }
}

/// One row of the table.
// (Nothing reads yet which functions repeat, nor the help card's words.)
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Copy, Debug)]
pub struct FunctionDef {
    pub function: Function,
    /// Its name in files; never renamed.
    pub key: &'static str,
    pub kind: Kind,
    pub scope: Scope,
    pub when: When,
    /// A press that comes again while the control is held.
    pub repeats: bool,
    /// Its name in the drawer's tabs.
    pub title: &'static str,
    /// Its words on the help card.
    pub help: &'static str,
}

const fn row(
    function: Function,
    key: &'static str,
    kind: Kind,
    scope: Scope,
    when: When,
    title: &'static str,
    help: &'static str,
) -> FunctionDef {
    FunctionDef {
        function,
        key,
        kind,
        scope,
        when,
        repeats: false,
        title,
        help,
    }
}

const fn repeating(d: FunctionDef) -> FunctionDef {
    FunctionDef { repeats: true, ..d }
}

/// Every function, in the enum's order.
#[rustfmt::skip] // (a table: one row, two lines)
pub const TABLE: [FunctionDef; NFUNCTION] = {
    use Function as F;
    use Kind::{Axis, Choice, Held, Press, Value};
    use Scope::{Card, Player, Shared};
    const DRIVING: When = When::DRIVING;
    const ALWAYS: When = When::ALWAYS;
    const REPLAY: When = When::REPLAY;
    const GLOBE: When = When::GLOBE;
    const MAP: When = When::MAP;
    const CARD: When = When::CARD;
    [
        // The player's.
        row(F::Steer, "steer", Axis, Player, DRIVING,
            "Steering", "steer"),
        row(F::SteerLeft, "steer_left", Held, Player, DRIVING,
            "steer left", "steer"),
        row(F::SteerRight, "steer_right", Held, Player, DRIVING,
            "steer right", "steer"),
        row(F::Throttle, "throttle", Value, Player, DRIVING,
            "throttle", "throttle"),
        row(F::Brake, "brake", Value, Player, DRIVING,
            "brake", "brake"),
        row(F::Clutch, "clutch", Value, Player, DRIVING,
            "Clutch", "clutch"),
        row(F::Handbrake, "handbrake", Held, Player, DRIVING,
            "handbrake", "handbrake"),
        row(F::ShiftUp, "shift_up", Press, Player, DRIVING,
            "shift up", "shift up / down"),
        row(F::ShiftDown, "shift_down", Press, Player, DRIVING,
            "shift down", "shift up / down"),
        row(F::Neutral, "neutral", Press, Player, DRIVING,
            "neutral", "neutral"),
        row(F::Gear1, "gear_1", Held, Player, DRIVING,
            "gear 1", "first gear (shifter)"),
        row(F::Gear2, "gear_2", Held, Player, DRIVING,
            "gear 2", "second gear (shifter)"),
        row(F::Gear3, "gear_3", Held, Player, DRIVING,
            "gear 3", "third gear (shifter)"),
        row(F::Gear4, "gear_4", Held, Player, DRIVING,
            "gear 4", "fourth gear (shifter)"),
        row(F::Gear5, "gear_5", Held, Player, DRIVING,
            "gear 5", "fifth gear (shifter)"),
        row(F::Gear6, "gear_6", Held, Player, DRIVING,
            "gear 6", "sixth gear (shifter)"),
        row(F::GearReverse, "gear_reverse", Held, Player, DRIVING,
            "reverse gear", "reverse gear (shifter)"),
        // (In the replay a roof only: that is the function's rule, `input`, not the row's.)
        row(F::CarControl, "car_control", Press, Player, ALWAYS,
            "car's own control",
            "car's own control"),
        row(F::Lights, "lights", Press, Player, ALWAYS,
            "lights off / low / high", "lights: off / low / high"),
        row(F::SignalLeft, "signal_left", Press, Player, ALWAYS,
            "turn signal left", "turn signal left / right"),
        row(F::SignalRight, "signal_right", Press, Player, ALWAYS,
            "turn signal right", "turn signal left / right"),
        row(F::Engine, "engine", Press, Player, ALWAYS,
            "switch engine", "switch engine"),
        row(F::InputAids, "input_aids", Press, Player, ALWAYS,
            "input aids on / off", "input aids: on / off"),
        row(F::Reset, "reset", Press, Player, DRIVING,
            "reset the car", "reset"),
        row(F::BackToStart, "back_to_start", Press, Player, DRIVING,
            "back to the start", "back to the start"),
        row(F::StartRun, "start_run", Press, Player, DRIVING,
            "start the run",
            "timed run: start / restart"),
        row(F::RestartRun, "restart_run", Press, Player, DRIVING,
            "restart the run (circuit, yard, coast road)",
            "timed run: start / restart"),
        row(F::Car, "car", Press, Player, DRIVING,
            "next car",
            "next car"),
        row(F::ChooseCar, "choose_car", Choice, Player, CARD,
            "choose a car", "drive the chosen car"),
        row(F::Camera, "camera", Press, Player, ALWAYS,
            "camera", "camera: chase / cockpit / orbit / top"),
        row(F::Minimap, "minimap", Press, Player, ALWAYS,
            "minimap near / wide / off", "minimap: near / wide / off"),
        row(F::Body, "body", Press, Player, ALWAYS,
            "body view", "body: solid / translucent / frame"),
        // One for the game.
        row(F::NextScene, "next_scene", Press, Shared, DRIVING,
            "next place", "next place"),
        row(F::Globe, "globe", Press, Shared, When::DRIVING_AND_GLOBE,
            "globe", "open / close the globe"),
        row(F::ChooseScene, "choose_scene", Choice, Shared, CARD,
            "choose a scene", "go to the chosen scene"),
        row(F::EngineSound, "engine_sound", Press, Shared, ALWAYS,
            "engine sound on / off", "engine sound: on / off"),
        row(F::Pause, "pause", Press, Shared, ALWAYS,
            "pause / replay", "pause / back to the live car"),
        row(F::Screenshot, "screenshot", Press, Shared, When::ALWAYS_AND_GLOBE,
            "screenshot + notes", "screenshot, then pin notes on it"),
        row(F::Help, "help", Press, Shared, ALWAYS,
            "help", "this help"),
        // (The drawer and its tab: off the touch layer only, a rule of theirs.)
        row(F::Drawer, "drawer", Press, Shared, ALWAYS,
            "setup drawer", "setup drawer; Keyboard tab: keys"),
        row(F::ControllerTab, "controller_tab", Press, Shared, ALWAYS,
            "controller tab", "controller: gamepad, wheel, pedals"),
        row(F::Telemetry, "telemetry", Press, Shared, When::ALWAYS_AND_GLOBE,
            "telemetry plots", "telemetry plots"),
        // (On a computer only: `screen::CAN_FILL`.)
        row(F::FullScreen, "full_screen", Press, Shared, When::ALWAYS_AND_GLOBE,
            "full screen", "full screen / window"),
        row(F::CourseMap, "course_map", Press, Shared, When::ALWAYS_AND_MAP,
            "course map", "course map: open / close"),
        row(F::Quit, "quit", Press, Shared, ALWAYS,
            "quit", "quit"),
        row(F::Menu, "menu", Press, Shared, ALWAYS,
            "touch menu", "open / close the touch menu"),
        // What a card takes.
        row(F::Accept, "accept", Press, Card, CARD,
            "accept", "confirm"),
        row(F::Back, "back", Press, Card, When::CARD_GLOBE_AND_MAP,
            "back", "close the card, the globe or the map"),
        row(F::Resume, "resume", Press, Card, CARD,
            "resume", "close the menu and drive on"),
        row(F::Replay, "replay", Press, Card, CARD,
            "replay", "from the menu to the replay"),
        row(F::Up, "up", Press, Card, CARD,
            "up", "the row above"),
        row(F::Down, "down", Press, Card, CARD,
            "down", "the row below"),
        row(F::Left, "left", Press, Card, CARD,
            "left", "one to the left"),
        row(F::Right, "right", Press, Card, CARD,
            "right", "one to the right"),
        row(F::SwitchTable, "switch_table", Press, Card, CARD,
            "by car / by driver", "the records pane: best times by car / by driver"),
        // The replay's.
        row(F::ReplayPlay, "replay_play", Press, Shared, REPLAY,
            "play / pause the replay", "play / pause the replay"),
        repeating(row(F::ReplayBack, "replay_back", Press, Shared, REPLAY,
            "one frame back", "one frame back")),
        repeating(row(F::ReplayForward, "replay_forward", Press, Shared, REPLAY,
            "one frame forward", "one frame forward")),
        row(F::ReplayPrevSlide, "replay_prev_slide", Press, Shared, REPLAY,
            "previous slide", "previous slide"),
        row(F::ReplayNextSlide, "replay_next_slide", Press, Shared, REPLAY,
            "next slide", "next slide"),
        row(F::ReplayFaster, "replay_faster", Press, Shared, REPLAY,
            "replay faster", "replay speed up"),
        row(F::ReplaySlower, "replay_slower", Press, Shared, REPLAY,
            "replay slower", "replay speed down"),
        row(F::ReplayFirst, "replay_first", Press, Shared, REPLAY,
            "start of the recording", "start of the recording"),
        row(F::ReplayLast, "replay_last", Press, Shared, REPLAY,
            "end of the recording", "end of the recording"),
        row(F::ReplaySeek, "replay_seek", Value, Shared, REPLAY,
            "place in the recording", "go to a place in the recording"),
        row(F::ReplaySpeed, "replay_speed", Choice, Shared, REPLAY,
            "replay speed", "choose the replay speed"),
        // The globe's.
        row(F::GlobePanWest, "globe_pan_west", Held, Shared, GLOBE,
            "globe west", "turn the earth: west"),
        row(F::GlobePanEast, "globe_pan_east", Held, Shared, GLOBE,
            "globe east", "turn the earth: east"),
        row(F::GlobePanNorth, "globe_pan_north", Held, Shared, GLOBE,
            "globe north", "turn the earth: north"),
        row(F::GlobePanSouth, "globe_pan_south", Held, Shared, GLOBE,
            "globe south", "turn the earth: south"),
        row(F::GlobeIn, "globe_in", Held, Shared, GLOBE,
            "globe closer", "closer"),
        row(F::GlobeOut, "globe_out", Held, Shared, GLOBE,
            "globe farther", "farther"),
        row(F::GlobeNextArea, "globe_next_area", Press, Shared, GLOBE,
            "next area", "over the next area's start"),
        row(F::GlobeDrive, "globe_drive", Press, Shared, GLOBE,
            "drive there", "drive there"),
        row(F::GlobeSource, "globe_source", Press, Shared, GLOBE,
            "this machine / online", "bricks: this machine / online"),
        // The course map's.
        row(F::MapForward, "map_forward", Held, Shared, MAP,
            "map: forward", "fly forward"),
        row(F::MapBack, "map_back", Held, Shared, MAP,
            "map: back", "fly back"),
        row(F::MapLeft, "map_left", Held, Shared, MAP,
            "map: left", "fly left"),
        row(F::MapRight, "map_right", Held, Shared, MAP,
            "map: right", "fly right"),
        row(F::MapUp, "map_up", Held, Shared, MAP,
            "map: up", "up"),
        row(F::MapDown, "map_down", Held, Shared, MAP,
            "map: down", "down"),
        row(F::MapTurnLeft, "map_turn_left", Held, Shared, MAP,
            "map: turn left", "turn left"),
        row(F::MapTurnRight, "map_turn_right", Held, Shared, MAP,
            "map: turn right", "turn right"),
        row(F::MapPitchUp, "map_pitch_up", Held, Shared, MAP,
            "map: look up", "look up"),
        row(F::MapPitchDown, "map_pitch_down", Held, Shared, MAP,
            "map: look down", "look down"),
        row(F::MapRollLeft, "map_roll_left", Held, Shared, MAP,
            "map: roll left", "roll left"),
        row(F::MapRollRight, "map_roll_right", Held, Shared, MAP,
            "map: roll right", "roll right"),
        row(F::MapLevel, "map_level", Press, Shared, MAP,
            "map: level", "level the view"),
        row(F::MapFast, "map_fast", Held, Shared, MAP,
            "map: faster", "five times faster"),
        row(F::MapPrevLine, "map_prev_line", Press, Shared, MAP,
            "map: previous line", "over the line before"),
        row(F::MapNextLine, "map_next_line", Press, Shared, MAP,
            "map: next line", "over the next line"),
        row(F::MapFirst, "map_first", Press, Shared, MAP,
            "map: start line", "over the start line"),
        row(F::MapLast, "map_last", Press, Shared, MAP,
            "map: finish line", "over the finish line"),
        row(F::MapGoTo, "map_go_to", Press, Shared, MAP,
            "map: go to", "go to a kilometre, a line, a place or a street"),
        row(F::MapRace, "map_race", Press, Shared, MAP,
            "map: race editor", "make a race: open / close"),
        row(F::MapStart, "map_start", Press, Shared, MAP,
            "map: the start", "race editor: the start"),
        row(F::MapSplit, "map_split", Press, Shared, MAP,
            "map: a split", "race editor: a split"),
        row(F::MapFinish, "map_finish", Press, Shared, MAP,
            "map: the finish", "race editor: the finish"),
        row(F::MapCones, "map_cones", Press, Shared, MAP,
            "map: cones", "race editor: cones"),
        row(F::MapRemove, "map_remove", Press, Shared, MAP,
            "map: take away", "race editor: take away what is chosen"),
        row(F::MapUndo, "map_undo", Press, Shared, MAP,
            "map: undo", "race editor: undo the last step"),
        row(F::MapTry, "map_try", Press, Shared, MAP,
            "map: try it", "race editor: try the race"),
        row(F::MapSave, "map_save", Press, Shared, MAP,
            "map: save", "race editor: save the race"),
        // (The mouse's is a click on the ground.)
        row(F::MapNote, "map_note", Press, Shared, MAP,
            "map: note", "a pin under the cross-hair"),
    ]
};

impl Function {
    /// Every function, in the table's order.
    pub const ALL: [Function; NFUNCTION] = {
        let mut all = [Function::Steer; NFUNCTION];
        let mut i = 0;
        while i < NFUNCTION {
            all[i] = TABLE[i].function;
            i += 1;
        }
        all
    };

    /// Its place in the table.
    pub fn idx(self) -> usize {
        self as usize
    }

    /// Its row.
    pub fn def(self) -> &'static FunctionDef {
        static ROWS: [FunctionDef; NFUNCTION] = TABLE;
        &ROWS[self.idx()]
    }

    /// Acts both driving and in the replay.
    pub fn acts_always(self) -> bool {
        self.def().when.always()
    }

    /// Acts in the replay and in no other mode.
    pub fn is_the_replays(self) -> bool {
        self.def().when.replay_only()
    }

    /// The driving functions a key gives: they always keep at least one.
    pub fn driving(self) -> bool {
        matches!(
            self,
            Function::Throttle | Function::Brake | Function::SteerLeft | Function::SteerRight
        )
    }

    /// Whether both act on the course map alone, whose keys held with the command modifier are other keys
    /// than without it.
    pub fn both_the_maps(self, other: Function) -> bool {
        self.def().when == When::MAP && other.def().when == When::MAP
    }

    /// The function a file names `k`.
    pub fn from_key(k: &str) -> Option<Function> {
        Function::ALL.into_iter().find(|f| f.def().key == k)
    }

    /// Whether one control of a device may carry both: no mode has both, or one of the two
    /// is a card's (the card, when up, takes it first), or one is the replay's and the
    /// other acts always (in the replay the replay's comes first).
    pub fn shares_a_control_with(self, other: Function) -> bool {
        let (a, b) = (self.def(), other.def());
        // Two that a card takes would both answer it.
        if a.when.card && b.when.card {
            return false;
        }
        !a.when.meets(b.when)
            || a.scope == Scope::Card
            || b.scope == Scope::Card
            || (a.when.replay_only() && b.when.always())
            || (b.when.replay_only() && a.when.always())
    }
}

/// The wheel's functions (until the wheel is read from a file).
impl From<Func> for Function {
    fn from(f: Func) -> Function {
        match f {
            Func::Steer => Function::Steer,
            Func::Throttle => Function::Throttle,
            Func::Brake => Function::Brake,
            Func::Clutch => Function::Clutch,
            Func::ShiftUp => Function::ShiftUp,
            Func::ShiftDown => Function::ShiftDown,
            Func::Handbrake => Function::Handbrake,
            Func::Reset => Function::Reset,
            Func::Camera => Function::Camera,
            Func::RestartRun => Function::RestartRun,
            Func::StartRun => Function::StartRun,
            Func::CarControl => Function::CarControl,
            Func::GlobePanWest => Function::GlobePanWest,
            Func::GlobePanEast => Function::GlobePanEast,
            Func::GlobePanNorth => Function::GlobePanNorth,
            Func::GlobePanSouth => Function::GlobePanSouth,
            Func::GlobeIn => Function::GlobeIn,
            Func::GlobeOut => Function::GlobeOut,
            Func::GlobeDrive => Function::GlobeDrive,
            Func::Back => Function::Back,
        }
    }
}

/// The functions the keyboard offers for change, as the Keyboard tab groups them (and the help
/// card does).
// (The check of a keyboard's file reads which functions they are, `bindings`.)
pub const KEYBOARD_GROUPS: [(&str, &[Function]); 4] = [
    (
        "Drive",
        &[
            Function::Throttle,
            Function::Brake,
            Function::SteerLeft,
            Function::SteerRight,
            Function::Handbrake,
            Function::ShiftUp,
            Function::ShiftDown,
            Function::Neutral,
            Function::Engine,
            Function::CarControl,
            Function::Lights,
            Function::SignalLeft,
            Function::SignalRight,
            Function::InputAids,
        ],
    ),
    (
        "Car & scene",
        &[
            Function::Car,
            Function::StartRun,
            Function::Reset,
            Function::BackToStart,
            Function::RestartRun,
            Function::NextScene,
            Function::Globe,
        ],
    ),
    (
        "View",
        &[
            Function::Camera,
            Function::Body,
            Function::EngineSound,
            Function::Minimap,
            Function::CourseMap,
        ],
    ),
    ("Pause & tools", &[Function::Pause, Function::Screenshot]),
];

/// A set of functions, a bit for each.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct FunctionSet(u128);

impl FunctionSet {
    fn bit(f: Function) -> u128 {
        1 << f.idx()
    }

    pub fn insert(&mut self, f: Function) {
        self.0 |= Self::bit(f);
    }

    /// `f` added when `on`; one that is in it already stays.
    pub fn insert_if(&mut self, f: Function, on: bool) {
        if on {
            self.insert(f);
        }
    }

    pub fn contains(self, f: Function) -> bool {
        self.0 & Self::bit(f) != 0
    }

    pub fn clear(&mut self) {
        self.0 = 0;
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The functions in either.
    pub fn union(self, other: FunctionSet) -> FunctionSet {
        FunctionSet(self.0 | other.0)
    }

    /// The functions in this one and not in `other`.
    pub fn minus(self, other: FunctionSet) -> FunctionSet {
        FunctionSet(self.0 & !other.0)
    }

    /// The functions in it, in the table's order.
    pub fn iter(self) -> impl Iterator<Item = Function> {
        Function::ALL.into_iter().filter(move |f| self.contains(*f))
    }
}

impl std::fmt::Debug for FunctionSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::keymap::OFFERED;

    fn count(p: impl Fn(&FunctionDef) -> bool) -> usize {
        TABLE.iter().filter(|d| p(d)).count()
    }

    fn set(fs: &[Function]) -> FunctionSet {
        let mut s = FunctionSet::default();
        for f in fs {
            s.insert(*f);
        }
        s
    }

    #[test]
    fn a_hundred_and_four_rows_each_its_variants() {
        assert_eq!(TABLE.len(), 104);
        for (i, d) in TABLE.iter().enumerate() {
            assert_eq!(d.function.idx(), i, "{}", d.key);
            assert_eq!(Function::ALL[i], d.function);
            assert_eq!(d.function.def().key, d.key);
        }
    }

    #[test]
    fn keys_are_unique_and_todays_stay() {
        // The keyboard's 23 and the 12 of `Func::key`, 25 between them, written out:
        // they are in players' files.
        for k in [
            "steer_left",
            "steer_right",
            "throttle",
            "brake",
            "handbrake",
            "shift_up",
            "shift_down",
            "neutral",
            "car_control",
            "engine",
            "input_aids",
            "reset",
            "back_to_start",
            "start_run",
            "restart_run",
            "car",
            "camera",
            "minimap",
            "body",
            "next_scene",
            "globe",
            "engine_sound",
            "pause",
            "screenshot",
            "steer",
            "clutch",
        ] {
            assert!(Function::from_key(k).is_some(), "{k}");
        }
        for (i, a) in TABLE.iter().enumerate() {
            assert_eq!(Function::from_key(a.key), Some(a.function), "{}", a.key);
            for b in &TABLE[i + 1..] {
                assert_ne!(a.key, b.key);
            }
        }
        assert_eq!(Function::from_key("no_such_function"), None);
    }

    #[test]
    fn groups_counts() {
        let replay = |d: &FunctionDef| d.scope == Scope::Shared && d.key.starts_with("replay_");
        let globe = |d: &FunctionDef| d.scope == Scope::Shared && d.key.starts_with("globe_");
        let map = |d: &FunctionDef| d.scope == Scope::Shared && d.key.starts_with("map_");
        assert_eq!(count(|d| d.scope == Scope::Player), 32);
        assert_eq!(count(|d| d.scope == Scope::Card), 9);
        assert_eq!(count(replay), 11);
        assert_eq!(count(globe), 9);
        assert_eq!(count(map), 29);
        assert_eq!(count(|d| d.scope == Scope::Shared), 63);
        let rest = |d: &FunctionDef| d.scope == Scope::Shared && !replay(d) && !globe(d) && !map(d);
        assert_eq!(count(rest), 14);
    }

    #[test]
    fn every_row_has_words() {
        for d in &TABLE {
            assert!(!d.title.trim().is_empty(), "{} has no title", d.key);
            assert!(!d.help.trim().is_empty(), "{} has no help", d.key);
        }
    }

    /// Held down, only the replay's steps come again.
    #[test]
    fn the_replays_steps_repeat() {
        let repeats: Vec<Function> = TABLE
            .iter()
            .filter(|d| d.repeats)
            .map(|d| d.function)
            .collect();
        assert_eq!(repeats, [Function::ReplayBack, Function::ReplayForward]);
        assert!(TABLE.iter().all(|d| !d.repeats || d.kind == Kind::Press));
    }

    #[test]
    fn a_and_accept_share_shift_up_and_camera_do_not() {
        assert!(Function::ShiftDown.shares_a_control_with(Function::Accept));
        assert!(!Function::ShiftUp.shares_a_control_with(Function::Camera));
        assert!(Function::Camera.shares_a_control_with(Function::ReplayFaster));
        // Space: the handbrake driving, play in the replay.
        assert!(Function::Handbrake.shares_a_control_with(Function::ReplayPlay));
        // Two of a card's, two of the replay's, two of the globe's: no.
        assert!(!Function::Accept.shares_a_control_with(Function::Back));
        assert!(!Function::ReplayFirst.shares_a_control_with(Function::ReplayLast));
        assert!(!Function::GlobeIn.shares_a_control_with(Function::Telemetry));
        // The keyboard's keys: the arrows and Home (the replay's, the globe's, a card's), Enter
        // (the browser's restart too), Esc.
        for keys in [
            &[
                Function::Throttle,
                Function::ReplayFaster,
                Function::GlobePanNorth,
                Function::Up,
            ][..],
            &[Function::ReplayFirst, Function::GlobeNextArea],
            &[Function::RestartRun, Function::Accept, Function::GlobeDrive],
            &[Function::Quit, Function::Back],
        ] {
            for (i, a) in keys.iter().enumerate() {
                for b in &keys[i + 1..] {
                    assert!(a.shares_a_control_with(*b), "{a:?} {b:?}");
                }
            }
        }
        // Whichever is asked.
        for a in Function::ALL {
            for b in Function::ALL {
                assert_eq!(
                    a.shares_a_control_with(b),
                    b.shares_a_control_with(a),
                    "{a:?} {b:?}"
                );
            }
        }
    }

    #[test]
    fn the_wheels_functions_are_the_rows_of_their_keys() {
        for f in Func::ALL {
            assert_eq!(Function::from(f).def().key, f.key());
        }
        // The two the keyboard does not have keep the wheel's titles.
        for f in [Func::Steer, Func::Clutch] {
            assert_eq!(Function::from(f).def().title, f.title());
        }
    }

    /// The table's words for the keyboard's functions are the help card's.
    #[test]
    fn help_words_are_the_help_cards() {
        use crate::help::{COLUMNS, K};
        for a in OFFERED {
            let words = a.def().help;
            let found = COLUMNS
                .iter()
                .flat_map(|c| c.iter())
                .flat_map(|s| s.rows.iter())
                .any(|r| {
                    r.what == words
                        && r.keys.iter().any(|k| match *k {
                            K::Act(x) => x == a,
                            K::Pair(x, y) => x == a || y == a,
                            _ => false,
                        })
                });
            assert!(found, "{a:?}: the help card has no row \"{words}\"");
        }
    }

    #[test]
    fn the_keyboards_groups_have_each_of_its_functions_once() {
        let grouped = KEYBOARD_GROUPS.iter().flat_map(|g| g.1);
        assert_eq!(grouped.clone().count(), OFFERED.len());
        for f in OFFERED {
            assert_eq!(grouped.clone().filter(|g| **g == f).count(), 1, "{f:?}");
        }
    }

    #[test]
    fn a_set_takes_each_function() {
        let mut s = FunctionSet::default();
        assert!(s.is_empty());
        for f in Function::ALL {
            s.insert_if(f, false);
            assert!(!s.contains(f), "{f:?}");
            s.insert_if(f, true);
            s.insert_if(f, false);
            assert!(s.contains(f), "{f:?}");
        }
        assert_eq!(s.iter().count(), NFUNCTION);
    }

    #[test]
    fn a_set_is_cleared_whole() {
        let mut s = set(&[Function::Steer, Function::GlobeDrive]);
        assert!(!s.is_empty());
        s.clear();
        assert!(s.is_empty());
        assert_eq!(s.iter().next(), None);
    }

    #[test]
    fn a_set_is_walked_in_the_tables_order_each_once() {
        let s = set(&[
            Function::GlobeDrive,
            Function::Pause,
            Function::Steer,
            Function::Pause,
        ]);
        let got: Vec<Function> = s.iter().collect();
        assert_eq!(
            got,
            [Function::Steer, Function::Pause, Function::GlobeDrive]
        );
    }

    #[test]
    fn sets_join_and_part() {
        let a = set(&[Function::Reset, Function::Camera]);
        let b = set(&[Function::Camera, Function::Help]);
        assert_eq!(
            a.union(b),
            set(&[Function::Reset, Function::Camera, Function::Help])
        );
        assert_eq!(a.minus(b), set(&[Function::Reset]));
    }
}
