//! The cars' files, `cars/<key>/car.ron`: each car's physics, read once at the start
//! (`m7_physics::car_file`). A car's file in the player's own folder of cars
//! (`paths::cars_dir`) is taken before the game's own; a car without a file, or with a wrong
//! one, or without the engines and tyres the game names for it (`fits`), stops the run with what is wrong. In a browser the page's own files are fetched before
//! the game starts (`web`).

use crate::cars::CarKind;
use m7_physics::car_file::CarFile;
#[cfg(not(target_arch = "wasm32"))]
use m7_physics::car_file::NAME;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The cars of this run, in `CarKind::ALL`'s order.
static CARS: OnceLock<Vec<CarFile>> = OnceLock::new();

/// Read every car for the rest of the run.
#[cfg(not(target_arch = "wasm32"))]
pub fn install() -> Result<(), String> {
    // (A car that cannot be built says so by a panic, whose own message would only repeat it.)
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let cars = read_from(Some(&crate::paths::cars_dir()), &games_folders());
    std::panic::set_hook(hook);
    keep(cars?)
}

/// Read every car from the texts the page fetched, in `CarKind::ALL`'s order.
#[cfg(target_arch = "wasm32")]
pub fn install_texts(texts: &[(String, String)]) -> Result<(), String> {
    keep(all_or_faults(CarKind::ALL.into_iter().zip(texts).map(|(k, (file, text))| {
        let car = CarFile::read(file, text).map_err(|e| e.0)?;
        fits(k, file, &car).map(|()| car)
    }))?)
}

fn keep(cars: Vec<CarFile>) -> Result<(), String> {
    CARS.set(cars).map_err(|_| "the cars are already read".to_string())
}

/// A car's file as read.
pub fn of(kind: CarKind) -> &'static CarFile {
    #[cfg(test)]
    let cars = CARS.get_or_init(|| read_from(None, &games_folders()).unwrap_or_else(|e| panic!("{e}")));
    #[cfg(not(test))]
    let cars = CARS.get().expect("the cars' files are read at the start (`car_files::install`)");
    &cars[kind as usize]
}

/// The folders of the game's own cars, the first that has a car's file gives it.
#[cfg(not(target_arch = "wasm32"))]
fn games_folders() -> Vec<PathBuf> {
    // (The tests take the checkout's, whatever folder they are started in.)
    if cfg!(test) {
        return vec![PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/cars"))];
    }
    crate::world_fetch::beside_the_game("cars")
}

/// Every car, from the player's `own` folder if its file is there, else from the first of the
/// game's that has it; all that is wrong, if anything is. A player's car is also built once, on
/// each of its tyre sets: the game's are by the tests.
#[cfg(not(target_arch = "wasm32"))]
fn read_from(own: Option<&Path>, games: &[PathBuf]) -> Result<Vec<CarFile>, String> {
    all_or_faults(CarKind::ALL.into_iter().map(|k| {
        let folders = || own.into_iter().chain(games.iter().map(PathBuf::as_path));
        let Some(folder) = folders().find(|f| f.join(k.key()).join(NAME).is_file()) else {
            let looked: Vec<String> = folders().map(|f| f.display().to_string()).collect();
            return Err(format!("no file {}/{NAME} in any folder of cars: {}", k.key(), looked.join(", ")));
        };
        let home = folder.join(k.key());
        let file = home.join(NAME).display().to_string();
        let car = CarFile::load(&home).map_err(|e| e.0)?;
        fits(k, &file, &car)?;
        if own == Some(folder) {
            car.try_building(&file).map_err(|e| e.0)?;
        }
        Ok(car)
    }))
}

/// Whether a file has the engines and tyre sets the game names for its car (`CarDef::engines`,
/// `CarDef::tyres`): what it draws and lists goes by their place.
fn fits(kind: CarKind, file: &str, car: &CarFile) -> Result<(), String> {
    let engines: Vec<&str> = kind.engines().iter().map(|(code, _)| *code).collect();
    let has: Vec<&str> = car.physics.engines.iter().map(|e| e.id.as_str()).collect();
    if has != engines {
        return Err(format!("{file}: engines {has:?}, and the game has {} with {engines:?}, in this order", kind.label()));
    }
    let tyres = kind.def().tyres;
    let has: Vec<&str> = car.physics.tyres.iter().map(|t| t.key.as_str()).collect();
    if has != tyres {
        return Err(format!("{file}: tyre sets {has:?}, and the game has {} with {tyres:?}, in this order", kind.label()));
    }
    Ok(())
}

fn all_or_faults(read: impl Iterator<Item = Result<CarFile, String>>) -> Result<Vec<CarFile>, String> {
    let (cars, faults): (Vec<_>, Vec<_>) = read.partition(Result::is_ok);
    if faults.is_empty() {
        Ok(cars.into_iter().flatten().collect())
    } else {
        Err(faults.into_iter().filter_map(Result::err).collect::<Vec<_>>().join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> PathBuf {
        games_folders().remove(0)
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("m7-car-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("piera")).unwrap();
        d
    }

    /// A car in the player's own folder is taken before the game's; the others are the game's.
    #[test]
    fn a_players_file_goes_before_the_games() {
        let own = scratch("own");
        let text = std::fs::read_to_string(game().join("piera").join(NAME)).unwrap();
        let changed = text.replacen("wheelbase: 1.84,", "wheelbase: 1.85,", 1);
        assert_ne!(text, changed);
        std::fs::write(own.join("piera").join(NAME), changed).unwrap();
        let cars = read_from(Some(&own), &[game()]).unwrap();
        assert_eq!(cars[CarKind::Piera as usize].physics.wheelbase, 1.85);
        assert_eq!(cars[CarKind::Bus as usize].physics.wheelbase, of(CarKind::Bus).physics.wheelbase);
        let _ = std::fs::remove_dir_all(&own);
    }

    /// A wrong file and a missing one are both said, each by its file; the game's own car does
    /// not stand in for a wrong one of the player's.
    #[test]
    fn what_is_wrong_is_said_file_by_file() {
        let own = scratch("wrong");
        std::fs::write(own.join("piera").join(NAME), "(format: 1, physics: (wheelbas: 1.0))").unwrap();
        let said = read_from(Some(&own), &[game()]).unwrap_err();
        assert!(said.contains("piera") && said.contains("line 1") && said.contains("wheelbas"), "{said}");
        let said = read_from(None, &[own.clone()]).unwrap_err();
        assert_eq!(said.lines().count(), CarKind::ALL.len(), "{said}");
        assert!(said.contains("no file bus/car.ron"), "{said}");
        let _ = std::fs::remove_dir_all(&own);
    }

    /// A player's car has to have the engines and tyre sets the game names, and to be one that can
    /// be built.
    #[test]
    fn a_players_car_has_to_fit_the_game() {
        let own = scratch("fit");
        let text = std::fs::read_to_string(game().join("piera").join(NAME)).unwrap();
        let from = text.find("mount: Body([").unwrap();
        let body_mount = &text[from..from + text[from..].find("])").unwrap() + 2];
        for (from, to, why) in [
            ("key: \"cross-ply\"", "key: \"slicks\"", "tyre sets [\"radial\", \"slicks\"]"),
            ("id: \"0.5\"", "id: \"0.7\"", "engines [\"0.7\"]"),
            // (A final drive in the axle, on an axle that is none.)
            (body_mount, "mount: Axle", "cannot be built"),
        ] {
            assert!(text.contains(from), "{from}");
            std::fs::write(own.join("piera").join(NAME), text.replacen(from, to, 1)).unwrap();
            let said = read_from(Some(&own), &[game()]).map(|_| ()).unwrap_err();
            assert!(said.contains("piera/car.ron") && said.contains(why), "{said}");
        }
        let _ = std::fs::remove_dir_all(&own);
    }

    /// The game's own files have what the game names, and a car that lets the player choose
    /// tyres has sets to choose from.
    #[test]
    fn the_games_lists_are_the_files() {
        for k in CarKind::ALL {
            fits(k, k.key(), of(k)).unwrap();
            if crate::cars::options::find(k, crate::cars::options::Role::Tyres).is_some() {
                assert!(of(k).physics.tyres.len() > 1, "{}", k.key());
            }
        }
    }
}
