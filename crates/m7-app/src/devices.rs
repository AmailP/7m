//! Where gamepads, wheels and pedals come into the game, and whether a run reads them at all. A run
//! for a picture or a measurement goes the same whatever is plugged in or in somebody's hands.

use bevy::app::PluginGroupBuilder;
use bevy::gilrs::GilrsPlugin;
use bevy::prelude::*;

/// The engine's plugins without its reader of controllers, which is one of the [`Sources`].
pub fn engine() -> PluginGroupBuilder {
    DefaultPlugins.build().disable::<GilrsPlugin>()
}

/// Whether this run reads the controllers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Devices {
    Read,
    /// None is opened, nor a wheel's force feedback; and why.
    Ignored(&'static str),
}

impl Devices {
    /// A run whose window is `hidden` reads none. A run for pictures or a bench (`tool`) reads none
    /// either, but for the one that logs what they send (`log`, `--pad-debug`).
    pub fn of(hidden: bool, tool: bool, log: bool) -> Devices {
        match (hidden, tool && !log) {
            (true, _) => Devices::Ignored("the window is hidden"),
            (false, true) => Devices::Ignored("a picture or bench run"),
            _ => Devices::Read,
        }
    }

    pub fn read(self) -> bool {
        self == Devices::Read
    }

    /// Adds what brings the controllers in (`Sources`), if this run reads them.
    pub fn add<M>(self, app: &mut App, sources: impl bevy::app::Plugins<M>) {
        match self {
            Devices::Read => {
                app.add_plugins(sources);
            }
            Devices::Ignored(why) => info!("gamepads, wheels and pedals are ignored in this run: {why}"),
        }
    }
}

/// All that brings a controller into the game: the engine's own reader (left out of
/// [`engine`]), and on iOS, where that finds none, ours.
pub struct Sources;

impl Plugin for Sources {
    fn build(&self, app: &mut App) {
        app.add_plugins(GilrsPlugin);
        #[cfg(target_os = "ios")]
        app.add_plugins(crate::ios_pad::IosPadPlugin);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The engine brings in no controller by itself, and `main` starts it from here.
    #[test]
    fn the_engine_comes_without_its_reader() {
        assert!(DefaultPlugins.build().enabled::<GilrsPlugin>());
        assert!(!engine().enabled::<GilrsPlugin>());
        let main = include_str!("main.rs");
        assert!(main.contains("devices::engine()") && !main.contains("DefaultPlugins"));
    }

    #[test]
    fn a_hidden_run_and_a_tool_run_read_no_device() {
        for (tool, log) in [(false, false), (true, false), (false, true), (true, true)] {
            assert!(!Devices::of(true, tool, log).read(), "hidden: {tool} {log}");
        }
        assert!(!Devices::of(false, true, false).read());
        // A normal start, and the runs that are for looking at a device.
        assert!(Devices::of(false, false, false).read());
        assert!(Devices::of(false, false, true).read());
        assert!(Devices::of(false, true, true).read());
    }
}
