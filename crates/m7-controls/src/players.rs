//! Who has what: the driver's own file (`assets/controls/players.json`), which names the devices
//! in use and gives each of their layouts to a player.
//!
//! - `devices`: a device by its kind (`keyboard`) to its layouts, each to the number of the
//!   player it belongs to, from 1. A device that is not named is not in use; one that is has a
//!   player for each of its layouts.
//!
//! The game's file gives both of the keyboard's layouts to player 1. Two players on one keyboard
//! is `"arrows": 1, "letters": 2`. The gamepads, the wheel and the touch layer have no layouts in
//! a file yet and are player 1's.
//!
//! A normal run takes the player's own copy, if there is one, whole in place of the game's
//! (`settings::load_player`).

use super::actions::DeviceKind;
use super::bindings::LAYOUTS;
use super::device_file::DeviceFile;
use m7_files::data_file::{join, key, path, FileError};
use m7_files::paths;
use std::path::Path;
use std::sync::OnceLock;

/// The most players there are. (A choice: as many as the views a window is split into,
/// `views::MAX`.)
pub const PLAYERS_MAX: usize = 4;

/// How many players the game has a car for: the first ones. (One: `input` reads player 1's seat.)
const DRIVING: usize = 1;

const GAME_FILE: &str = "assets/controls/players.json";
const GAME: &str = include_str!("../../../assets/controls/players.json");

/// The devices whose layouts a file gives out: the name it calls each, and its layouts.
static DEVICES: [(&str, DeviceKind, &[&str]); 1] = [("keyboard", DeviceKind::Keyboard, &LAYOUTS)];

/// A layout of a device and the player it is given to.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Assignment {
    device: DeviceKind,
    layout: String,
    /// From 1.
    player: usize,
}

/// Whose each layout of the devices in use is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Players {
    given: Vec<Assignment>,
}

/// This run's: put here once by `Players::take`, else the game's.
static PLAYERS: OnceLock<Players> = OnceLock::new();

/// Who has what in this run.
pub fn players() -> &'static Players {
    PLAYERS.get_or_init(Players::built_in)
}

impl Players {
    /// The game's own.
    pub fn built_in() -> Players {
        Players::from_text(GAME_FILE, GAME).unwrap_or_else(|e| panic!("{e}"))
    }

    /// Those of a file, `file` its name for the errors. It is whole: what it names has to be
    /// there, and each layout of a device it names has a player.
    pub fn from_text(file: &str, text: &str) -> Result<Players, FileError> {
        let file = DeviceFile::open(file, text, "players")?;
        let (r, root) = file.json();
        let at = path("devices");
        let mut given = Vec::new();
        for (name, v) in r.entries(r.get(root, &[], "devices")?, &at)? {
            let at = join(&at, key(name));
            let Some((_, device, layouts)) = DEVICES.iter().find(|d| d.0 == name) else {
                let known = DEVICES.map(|d| format!("\"{}\"", d.0)).join(", ");
                let what = format!("\"{name}\" is not a device with layouts to give ({known})");
                return Err(r.err(&at, what));
            };
            let entries = r.entries(v, &at)?;
            for (layout, player) in &entries {
                let at = join(&at, key(layout));
                if !layouts.iter().any(|l| l == layout) {
                    let known = layouts.join("\" and \"");
                    let what = format!("the {name} has no such layout: it has \"{known}\"");
                    return Err(r.err(&at, what));
                }
                let n = r.num(player, &at)?;
                let player = (1..=PLAYERS_MAX).find(|p| *p as f64 == n).ok_or_else(|| {
                    let what = format!("should be a player, 1 to {PLAYERS_MAX}, is {n}");
                    r.err(&at, what)
                })?;
                given.push(Assignment {
                    device: *device,
                    layout: layout.to_string(),
                    player,
                });
            }
            let missing = layouts.iter().find(|l| !entries.iter().any(|e| e.0 == **l));
            if let Some(l) = missing {
                return Err(r.err(&at, format!("the layout \"{l}\" has no player")));
            }
        }
        Ok(Players { given })
    }

    /// The player's own file under `config`, for this run; the game's without one, or when it is
    /// refused. A line that says why it is.
    fn with_player(config: &Path) -> (Players, Option<String>) {
        let file = paths::players_file(config);
        if !m7_files::store::exists(&file) {
            return (Players::built_in(), None);
        }
        let name = file.display().to_string();
        let read = m7_files::store::read_to_string(&file)
            .map_err(|e| format!("cannot read {name}: {e}"))
            .and_then(|text| Players::from_text(&name, &text).map_err(|e| e.to_string()));
        match read {
            Ok(own) => (own, None),
            Err(e) => {
                let said = format!("{e} (the game's own is used in its place)");
                (Players::built_in(), Some(said))
            }
        }
    }

    /// Takes the player's own file under `config` for this run (`with_player`): at the start of
    /// a normal run, before anything asks who has what. What there is to say of it: refused, or
    /// a layout whose keys do nothing now (`idle`).
    pub(super) fn take(config: &Path) -> Vec<String> {
        let (own, said) = Players::with_player(config);
        let said = said.into_iter().chain(own.idle()).collect();
        let _ = PLAYERS.set(own);
        said
    }

    /// A line for each layout that nobody who drives has.
    fn idle(&self) -> Vec<String> {
        let mut said = Vec::new();
        for (name, device, layouts) in &DEVICES {
            for layout in *layouts {
                let whose = match self.player(*device, layout) {
                    None => "nobody's: its keys do nothing now".to_string(),
                    Some(p) if p > DRIVING => format!(
                        "player {p}'s, who has no car yet: its keys do nothing now, but for those \
                         of the whole game (pause, screenshot)"
                    ),
                    Some(_) => continue,
                };
                said.push(format!(
                    "players.json: the {name}'s layout \"{layout}\" is {whose}"
                ));
            }
        }
        said
    }

    /// The player `layout` of `device` is given to, from 1; none for a device not in use.
    pub fn player(&self, device: DeviceKind, layout: &str) -> Option<usize> {
        self.given
            .iter()
            .find(|g| g.device == device && g.layout == layout)
            .map(|g| g.player)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_file::edited;
    use serde_json::{json, Value};

    fn read(edit: impl Fn(&mut Value)) -> Result<Players, FileError> {
        Players::from_text("mine.json", &edited(GAME, edit))
    }

    /// The game's policy: every layout of the keyboard is player 1's.
    #[test]
    fn the_games_file_gives_every_layout_to_player_1() {
        let game = Players::built_in();
        for layout in LAYOUTS {
            assert_eq!(game.player(DeviceKind::Keyboard, layout), Some(1));
        }
        assert_eq!(game.player(DeviceKind::Keyboard, "middle"), None);
        assert_eq!(game.player(DeviceKind::Controller, "arrows"), None);
        assert_eq!(*players(), game);
    }

    #[test]
    fn a_layout_is_given_to_another_player_or_the_device_left_out() {
        let two = read(|v| v["devices"]["keyboard"]["letters"] = json!(2)).unwrap();
        assert_eq!(two.player(DeviceKind::Keyboard, "arrows"), Some(1));
        assert_eq!(two.player(DeviceKind::Keyboard, "letters"), Some(2));
        let none = read(|v| v["devices"] = json!({})).unwrap();
        assert_eq!(none.player(DeviceKind::Keyboard, "arrows"), None);
    }

    #[test]
    fn what_cannot_be_given_is_refused_with_its_place() {
        let refused = |edit: &dyn Fn(&mut Value), field: &str, says: &str| {
            let text = edited(GAME, |v| edit(v));
            let e = Players::from_text("mine.json", &text).expect_err(field);
            assert_eq!((e.file.as_str(), e.field.as_str()), ("mine.json", field));
            assert!(e.what.contains(says), "{says}: {e}");
            let last = field.rsplit('.').next().unwrap();
            let line = text.lines().nth(e.line - 1).unwrap();
            assert!(last.is_empty() || line.contains(last), "{line}: {e}");
        };
        refused(
            &|v| v["devices"]["typewriter"] = json!({}),
            "devices.typewriter",
            "not a device",
        );
        refused(
            &|v| v["devices"]["keyboard"]["middle"] = json!(1),
            "devices.keyboard.middle",
            "no such layout",
        );
        refused(
            &|v| v["devices"]["keyboard"] = json!({ "arrows": 1 }),
            "devices.keyboard",
            "\"letters\" has no player",
        );
        for n in [json!(0), json!(5), json!(1.5)] {
            refused(
                &|v| v["devices"]["keyboard"]["letters"] = n.clone(),
                "devices.keyboard.letters",
                "1 to 4",
            );
        }
        refused(
            &|v| v["devices"]["keyboard"]["letters"] = json!("two"),
            "devices.keyboard.letters",
            "a number",
        );
        refused(
            &|v| {
                v.as_object_mut().unwrap().remove("devices");
            },
            "",
            "\"devices\" is missing",
        );
        refused(&|v| v["kind"] = json!("keyboard"), "kind", "\"players\"");
    }

    /// A layout of nobody's, or of a player without a car, is named at the start; the game's
    /// file leaves none.
    #[test]
    fn a_layout_whose_keys_do_nothing_is_told_of() {
        assert_eq!(Players::built_in().idle(), Vec::<String>::new());
        let two = read(|v| v["devices"]["keyboard"]["letters"] = json!(2)).unwrap();
        let said = two.idle();
        assert_eq!(said.len(), 1, "{said:?}");
        for word in ["\"letters\"", "player 2's", "do nothing now", "pause"] {
            assert!(said[0].contains(word), "{word}: {said:?}");
        }
        let none = read(|v| v["devices"] = json!({})).unwrap();
        let said = none.idle();
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(said[0].contains("\"arrows\" is nobody's: its keys do nothing now"));
        assert!(said[1].contains("\"letters\" is nobody's"), "{said:?}");
    }

    /// The player's copy comes first; one that is refused leaves the game's, with a line.
    #[test]
    fn a_players_own_file() {
        let dir = std::env::temp_dir().join(format!("m7-players-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Players::with_player(&dir), (Players::built_in(), None));
        let file = paths::players_file(&dir);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let two = |v: &mut Value| v["devices"]["keyboard"]["letters"] = json!(2);
        std::fs::write(&file, edited(GAME, two)).unwrap();
        assert_eq!(Players::with_player(&dir), (read(two).unwrap(), None));
        std::fs::write(&file, "{").unwrap();
        let (own, said) = Players::with_player(&dir);
        assert_eq!(own, Players::built_in());
        assert!(said.unwrap().contains("players.json:1: not JSON"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
