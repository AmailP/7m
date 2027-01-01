//! The functions a wheel, its pedals or another controller can be bound to, one control each
//! (`wheel::Profile`): what they are called in the player's file and on the drawer's page.

/// Driving functions a device can bind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Func {
    Steer,
    Throttle,
    Brake,
    Clutch,
    ShiftUp,
    ShiftDown,
    Handbrake,
    Reset,
    Camera,
    /// The timed run's restart (circuit, yard, coast road); unbound until the driver binds it.
    RestartRun,
    /// The timed run's start, stopped in a start box (and the name prompt's Confirm,
    /// `name_prompt::wheel_picks`); unbound until the driver binds it.
    StartRun,
    /// The car's own control (`input::car_control`: the roof, the 4x4 lever); unbound
    /// until the driver binds it.
    CarControl,
    // On the globe (`globe::Hands`).
    GlobePanWest,
    GlobePanEast,
    GlobePanNorth,
    GlobePanSouth,
    GlobeIn,
    GlobeOut,
    GlobeDrive,
    /// Closes the globe.
    Back,
}

pub const NFUNC: usize = 20;

impl Func {
    pub const ALL: [Func; NFUNC] = [
        Func::Steer,
        Func::Throttle,
        Func::Brake,
        Func::Clutch,
        Func::ShiftUp,
        Func::ShiftDown,
        Func::Handbrake,
        Func::Reset,
        Func::Camera,
        Func::RestartRun,
        Func::StartRun,
        Func::CarControl,
        Func::GlobePanWest,
        Func::GlobePanEast,
        Func::GlobePanNorth,
        Func::GlobePanSouth,
        Func::GlobeIn,
        Func::GlobeOut,
        Func::GlobeDrive,
        Func::Back,
    ];

    pub fn idx(self) -> usize {
        Func::ALL.iter().position(|f| *f == self).unwrap()
    }

    pub fn key(self) -> &'static str {
        match self {
            Func::Steer => "steer",
            Func::Throttle => "throttle",
            Func::Brake => "brake",
            Func::Clutch => "clutch",
            Func::ShiftUp => "shift_up",
            Func::ShiftDown => "shift_down",
            Func::Handbrake => "handbrake",
            Func::Reset => "reset",
            Func::Camera => "camera",
            Func::RestartRun => "restart_run",
            Func::StartRun => "start_run",
            Func::CarControl => "car_control",
            Func::GlobePanWest => "globe_pan_west",
            Func::GlobePanEast => "globe_pan_east",
            Func::GlobePanNorth => "globe_pan_north",
            Func::GlobePanSouth => "globe_pan_south",
            Func::GlobeIn => "globe_in",
            Func::GlobeOut => "globe_out",
            Func::GlobeDrive => "globe_drive",
            Func::Back => "back",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Func::Steer => "Steering",
            Func::Throttle => "Throttle",
            Func::Brake => "Brake",
            Func::Clutch => "Clutch",
            Func::ShiftUp => "Shift up",
            Func::ShiftDown => "Shift down",
            Func::Handbrake => "Handbrake",
            Func::Reset => "Reset car",
            Func::Camera => "Camera",
            Func::RestartRun => "Restart run",
            Func::StartRun => "Start run",
            Func::CarControl => "Car's own control",
            Func::GlobePanWest => "Globe: west",
            Func::GlobePanEast => "Globe: east",
            Func::GlobePanNorth => "Globe: north",
            Func::GlobePanSouth => "Globe: south",
            Func::GlobeIn => "Globe: closer",
            Func::GlobeOut => "Globe: farther",
            Func::GlobeDrive => "Globe: drive",
            Func::Back => "Globe: close",
        }
    }

    /// Analogue functions capture an axis with its range; the others the next button.
    pub fn analog(self) -> bool {
        matches!(
            self,
            Func::Steer | Func::Throttle | Func::Brake | Func::Clutch
        )
    }

    /// Steering is two-sided (−1..1 around the rest position); everything else 0..1.
    pub fn bipolar(self) -> bool {
        self == Func::Steer
    }

    /// The function whose control this one has while nothing is said of its own: the paddles
    /// zoom, and "Start run" chooses, as it does on a card (`name_prompt::wheel_picks`).
    pub fn follows(self) -> Option<Func> {
        match self {
            Func::GlobeIn => Some(Func::ShiftUp),
            Func::GlobeOut => Some(Func::ShiftDown),
            Func::GlobeDrive => Some(Func::StartRun),
            _ => None,
        }
    }

    pub fn prompt(self) -> &'static str {
        match self {
            Func::Steer => "Centre the wheel, turn it fully RIGHT, then back to centre.",
            Func::Throttle | Func::Brake | Func::Clutch => {
                "Release the pedal, press it fully, then release."
            }
            _ => "Press the button (or pedal / lever) for this function.",
        }
    }
}
