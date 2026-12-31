//! The cars: every folder `cars/<key>` with its `car.ron` (what it is and how it drives) and its
//! `<key>.glb` (how it looks), read once at the start. The folder's name is the car's key. The
//! player's own folder of cars (`paths::cars_dir`) comes before the game's: a folder there with
//! the key of one of the game's cars stands in its place, and what it does not hold (the model,
//! the setups) is that car's. A car with a fault is left out, and what is wrong is said; the
//! others drive. A folder more is a car more, but the files of old stay the game's own car's
//! (`CarFolder::extra`). A folder without `physics` is a vehicle that is only parked: it has its
//! `game:` part with a name and `parked:`, and its model. In a browser the page's own files are fetched before the game starts (`web`).

#[cfg(not(target_arch = "wasm32"))]
use crate::cars::game::is_only_parked;
use crate::cars::game::{Game, OnlyParked, Parked};
use crate::cars::CarKind;
use crate::vehicle_kinds::VehicleKind;
use m7_physics::car_file::CarFile;
use m7_physics::standing::Standing;
#[cfg(not(target_arch = "wasm32"))]
use m7_physics::car_file::NAME;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

/// A car as read.
pub struct CarFolder {
    pub key: String,
    pub file: CarFile,
    pub game: Game,
    /// Its model file, and its name for messages.
    pub model: Vec<u8>,
    pub model_name: String,
    /// The setups that come with it: name, JSON text.
    pub setups: Vec<(String, String)>,
    /// A player's car under a key that is none of the game's: a copy still says of itself what the
    /// car it was copied from says, so it is not the car of the files that name none.
    pub extra: bool,
    /// Left out after it was read: its model does not fit it (`leave_out`).
    out: AtomicBool,
}

impl CarFolder {
    pub fn new(key: &str, file: CarFile, game: Game, model: (String, Vec<u8>), setups: Vec<(String, String)>) -> CarFolder {
        let (model_name, model) = model;
        CarFolder { key: key.into(), file, game, model, model_name, setups, extra: false, out: AtomicBool::new(false) }
    }

    pub fn is_out(&self) -> bool {
        self.out.load(Ordering::Relaxed)
    }
}

/// A kind of vehicle that stands parked, as read: a car of the run, or a folder without `physics`.
pub struct ParkedFolder {
    pub key: String,
    pub figures: Parked,
    /// Its own colours (none: the palette's).
    pub colours: Vec<crate::vehicle_kinds::Colour>,
    /// The car it is when driven, by its place among the cars read.
    pub car: Option<usize>,
    /// Its own model file, its name for messages first (none: the car's).
    pub model: Option<(String, Vec<u8>)>,
    /// As `CarFolder::extra`.
    pub extra: bool,
    out: AtomicBool,
    body: OnceLock<Standing>,
}

impl ParkedFolder {
    pub fn new(key: &str, game: OnlyParked, model: (String, Vec<u8>)) -> ParkedFolder {
        ParkedFolder { key: key.into(), figures: game.parked, colours: game.own_colours, car: None, model: Some(model), extra: false, out: AtomicBool::new(false), body: OnceLock::new() }
    }

    /// It as a body that is hit: by its file, or by the physics of the car it is. Worked out when it is
    /// first asked for.
    pub fn body(&self) -> &Standing {
        self.body.get_or_init(|| match (self.figures.body(), self.car) {
            (Some(own), _) => own,
            (None, Some(i)) => Standing::of(&read()[i].file),
            (None, None) => unreachable!("a folder without physics has its own `standing` (`OnlyParked::read`)"),
        })
    }

    /// Whether it is left out of the run: its own file is refused, or its car's is and it has none.
    pub fn is_out(&self) -> bool {
        let cars = || self.car.is_some_and(|i| read()[i].is_out());
        self.out.load(Ordering::Relaxed) || (self.model.is_none() && cars())
    }
}

/// One folder, read.
#[allow(clippy::large_enum_variant)]
pub enum Folder {
    Car(CarFolder),
    Parked(ParkedFolder),
}

/// Every folder, read: the cars in their order, the vehicles that are only parked, and what is wrong
/// with those left out.
#[derive(Default)]
pub struct Read {
    pub cars: Vec<CarFolder>,
    pub parked: Vec<ParkedFolder>,
    pub faults: Vec<String>,
}

impl Read {
    pub fn add(&mut self, folder: Result<Folder, String>) {
        match folder {
            Ok(Folder::Car(c)) => self.cars.push(c),
            Ok(Folder::Parked(p)) => self.parked.push(p),
            Err(e) => self.faults.push(e),
        }
    }

    /// What the run keeps: the cars, and every kind that is parked, in their order
    /// (`Parked::order`), the cars that are among them.
    fn kept(mut self) -> Run {
        in_order(&mut self.cars);
        let mut parked = self.parked;
        for p in &mut parked {
            let is_it = |c: &CarFolder| Some(&c.key) == p.figures.car.as_ref();
            p.car = self.cars.iter().position(is_it);
        }
        parked.extend(self.cars.iter().enumerate().filter_map(|(i, c)| {
            let figures = c.game.parked.clone()?;
            Some(ParkedFolder { key: c.key.clone(), figures, colours: c.game.own_colours.clone(), car: Some(i), model: None, extra: c.extra, out: AtomicBool::new(false), body: OnceLock::new() })
        }));
        parked.sort_by(|a, b| {
            let at = |p: &ParkedFolder| p.figures.order.unwrap_or(u32::MAX);
            at(a).cmp(&at(b)).then(a.extra.cmp(&b.extra)).then_with(|| a.key.cmp(&b.key))
        });
        Run { cars: self.cars, parked }
    }
}

struct Run {
    cars: Vec<CarFolder>,
    parked: Vec<ParkedFolder>,
}

impl Run {
    /// The names in the parked kinds' files that no folder has. (The kind is parked all the same:
    /// the name is passed over.)
    fn no_such_names(&self) -> Vec<String> {
        let (kinds, cars) = (|n: &String| self.parked.iter().any(|p| p.key == *n), |n: &String| self.cars.iter().any(|c| c.key == *n));
        let mut said = Vec::new();
        for p in &self.parked {
            let instead = p.figures.roadside.iter().flat_map(|r| &r.instead).filter(|n| !kinds(n));
            said.extend(instead.map(|n| format!("cars/{}: instead: no vehicle '{n}' is parked", p.key)));
            let car = p.figures.car.iter().filter(|n| !cars(n));
            said.extend(car.map(|n| format!("cars/{}: car: there is no car '{n}'", p.key)));
        }
        said
    }
}

/// The cars of this run, in their order (`Game::order`), and its parked kinds.
static RUN: OnceLock<Run> = OnceLock::new();

/// The cars read, those left out since among them (`CarFolder::is_out`): a car's place here is
/// its place for the whole run.
pub fn read() -> &'static [CarFolder] {
    &run().cars
}

/// The parked kinds read, those left out since among them.
pub fn parked() -> &'static [ParkedFolder] {
    &run().parked
}

fn run() -> &'static Run {
    #[cfg(test)]
    let run = RUN.get_or_init(|| {
        let read = read_from(None, &games_folders());
        assert!(read.faults.is_empty(), "{}", read.faults.join("\n"));
        read.kept()
    });
    #[cfg(not(test))]
    let run = RUN.get().expect("the cars are read at the start (`car_files::install`)");
    run
}

/// The game's own cars, by the list of its files, that this run does not have: a folder that is
/// missing leaves no fault to be said (`selftest`).
pub fn missing() -> Vec<&'static str> {
    let list = include_str!("../../../packaging/models.txt");
    let own = list.lines().filter_map(|l| l.split_once("  cars/")?.1.split_once('/'));
    let is_there = |key: &str| {
        CarKind::all().any(|k| k.key() == key && !k.folder().extra)
            || VehicleKind::all().any(|k| k.name() == key && !k.folder().extra)
    };
    own.map(|(key, _)| key).filter(|key| !is_there(key)).collect()
}

/// Leave a car out for the rest of the run, before one is chosen; `why`: what is wrong.
pub fn leave_out(kind: CarKind, why: &str) {
    say_left_out(why);
    read()[kind.index()].out.store(true, Ordering::Relaxed);
}

/// Leave a vehicle that is only parked out for the rest of the run.
pub fn leave_out_parked(kind: VehicleKind, why: &str) {
    say_left_out(why);
    parked()[kind.index()].out.store(true, Ordering::Relaxed);
}

fn say_left_out(why: &str) {
    bevy::log::warn!("{why}");
    eprintln!("7m: {why}\n7m: this car is left out");
}

/// Keep the cars for the rest of the run, in their order; each fault is said. None left: an
/// error.
pub fn keep(read: Read) -> Result<(), String> {
    for f in &read.faults {
        say_left_out(f);
    }
    if read.cars.is_empty() {
        return Err("no car to drive: a car is a folder cars/<key> with a car.ron and a <key>.glb".into());
    }
    let run = read.kept();
    for line in run.no_such_names() {
        bevy::log::warn!("{line}");
        eprintln!("7m: {line}");
    }
    RUN.set(run).map_err(|_| "the cars are already read".to_string())
}

fn in_order(cars: &mut [CarFolder]) {
    cars.sort_by(|a, b| {
        let at = |c: &CarFolder| c.game.order.unwrap_or(u32::MAX);
        at(a).cmp(&at(b)).then(a.extra.cmp(&b.extra)).then_with(|| a.key.cmp(&b.key))
    });
}

/// A car's `car.ron`, whole.
pub fn parse(file: &str, text: &str) -> Result<(CarFile, Game), String> {
    let car = CarFile::read(file, text).map_err(|e| e.0)?;
    let game = Game::read(file, text, &car)?;
    Ok((car, game))
}

/// Whether a folder's name can be a car's key: it is written in `car.json`, in setups and on the
/// command line. (No `_`: `CarKind::parse` reads one as a `-`.)
pub fn is_key(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Read every car for the rest of the run.
#[cfg(not(target_arch = "wasm32"))]
pub fn install() -> Result<(), String> {
    // (A car that cannot be built says so by a panic, whose own message would only repeat it.)
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let read = read_from(Some(&crate::paths::cars_dir()), &games_folders());
    std::panic::set_hook(hook);
    keep(read)
}

/// Where the game's own cars may lie; the first folder that has any is theirs.
#[cfg(not(target_arch = "wasm32"))]
fn games_folders() -> Vec<PathBuf> {
    // (The tests take the checkout's, whatever folder they are started in.)
    if cfg!(test) {
        return vec![PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/cars"))];
    }
    crate::world_fetch::beside_the_game("cars")
}

/// The folders in `dir`, by name (none if it is not there).
#[cfg(not(target_arch = "wasm32"))]
fn folders_in(dir: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut names: Vec<String> = entries
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort();
    names
}

/// Every car of the player's `own` folder and of the first of `games` that has any, in their
/// order; and what is wrong with those that cannot be driven. A player's car is also built once,
/// on each of its tyre sets: the game's are by the tests.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn read_from(own: Option<&Path>, games: &[PathBuf]) -> Read {
    let games = games.iter().find(|g| folders_in(g).iter().any(|k| g.join(k).join(NAME).is_file()));
    let folders: Vec<&Path> = own.into_iter().chain(games.map(PathBuf::as_path)).collect();
    let mut keys: Vec<String> = folders.iter().flat_map(|f| folders_in(f)).collect();
    keys.sort();
    keys.dedup();
    let mut read = Read::default();
    for key in keys {
        let extra = !games.is_some_and(|g| g.join(&key).is_dir());
        let mut folder = read_one(&key, own, &folders);
        match &mut folder {
            Ok(Folder::Car(c)) => c.extra = extra,
            Ok(Folder::Parked(p)) => p.extra = extra,
            Err(_) => {}
        }
        read.add(folder);
    }
    in_order(&mut read.cars);
    read.faults.extend(flags_apart(&mut read.cars));
    read
}

/// Take out the player's cars more that give a flag another form than a car before them does (a
/// value, or none): the command line is read by one form. (A folder in a game car's place is not
/// looked at.)
#[cfg(not(target_arch = "wasm32"))]
fn flags_apart(cars: &mut Vec<CarFolder>) -> Vec<String> {
    let mut faults = Vec::new();
    let mut known = std::collections::BTreeMap::new();
    let flags = |c: &CarFolder| -> Vec<(String, bool)> {
        c.game.options.iter().filter_map(|o| o.flag.as_ref()).map(|f| (f.name.clone(), f.value.is_some())).collect()
    };
    known.extend(cars.iter().filter(|c| !c.extra).flat_map(flags));
    cars.retain(|c| {
        let apart = flags(c).into_iter().find(|(name, value)| known.get(name).is_some_and(|k| k != value));
        match apart.filter(|_| c.extra) {
            Some((name, value)) => {
                let (its, theirs) = if value { ("a value", "none") } else { ("no value", "one") };
                faults.push(format!("cars/{}: {name} takes {its}, another car's takes {theirs}", c.key));
                false
            }
            None => {
                known.extend(flags(c));
                true
            }
        }
    });
    faults
}

/// The largest text (`car.ron`, a setup) and the largest model that are read [bytes]: a folder can come from anywhere. The
/// largest of the game's own are 69 kB and 0.44 MB.
#[cfg(not(target_arch = "wasm32"))]
const MOST_TEXT: u64 = 1 << 20;
#[cfg(not(target_arch = "wasm32"))]
const MOST_MODEL: u64 = 16 << 20;

/// A file, if it is no larger than `most`.
#[cfg(not(target_arch = "wasm32"))]
fn read_up_to(path: &Path, most: u64) -> Result<Vec<u8>, String> {
    use std::io::Read as _;
    let said = |e: std::io::Error| format!("{}: {e}", path.display());
    let mut bytes = Vec::new();
    let file = std::fs::File::open(path).map_err(said)?;
    file.take(most + 1).read_to_end(&mut bytes).map_err(said)?;
    if bytes.len() as u64 > most {
        return Err(format!("{}: larger than the {} MB such a file may have", path.display(), most >> 20));
    }
    Ok(bytes)
}

#[cfg(not(target_arch = "wasm32"))]
fn read_text(path: &Path) -> Result<String, String> {
    String::from_utf8(read_up_to(path, MOST_TEXT)?).map_err(|e| format!("{}: {e}", path.display()))
}

/// The folder `key`, each of its files from the first of `folders` that has it.
#[cfg(not(target_arch = "wasm32"))]
fn read_one(key: &str, own: Option<&Path>, folders: &[&Path]) -> Result<Folder, String> {
    if !is_key(key) {
        return Err(format!("cars/{key}: a car's folder has a name of small letters, digits and -"));
    }
    let find = |name: &str| -> Result<PathBuf, String> {
        let mut at = folders.iter().map(|f| f.join(key).join(name));
        at.find(|p| p.is_file()).ok_or_else(|| {
            let looked: Vec<String> = folders.iter().map(|f| f.join(key)).filter(|f| f.is_dir()).map(|f| f.display().to_string()).collect();
            format!("no file {name} in {}", looked.join(", "))
        })
    };
    let path = find(NAME)?;
    let file = path.display().to_string();
    let text = read_text(&path)?;
    let model = || -> Result<(String, Vec<u8>), String> {
        let model = find(&format!("{key}.glb"))?;
        let bytes = read_up_to(&model, MOST_MODEL)?;
        Ok((model.display().to_string(), bytes))
    };
    if is_only_parked(&text) {
        let game = OnlyParked::read(&file, &text)?;
        return Ok(Folder::Parked(ParkedFolder::new(key, game, model()?)));
    }
    let (car, game) = parse(&file, &text)?;
    if own.is_some_and(|o| path.starts_with(o)) {
        car.try_building(&file).map_err(|e| e.0)?;
    }
    let model = model()?;
    let mut setups = Vec::new();
    for name in game.setups.iter().map(|s| &s.name) {
        crate::control::valid_setup_name(name).map_err(|e| format!("{file}: {e}"))?;
        let path = find(&format!("setups/{name}.json"))?;
        setups.push((name.clone(), read_text(&path)?));
    }
    Ok(Folder::Car(CarFolder::new(key, car, game, model, setups)))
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

    fn keys(cars: &[CarFolder]) -> Vec<&str> {
        cars.iter().map(|c| c.key.as_str()).collect()
    }

    /// The game's own cars, in their order, as its folders have them.
    fn games() -> Vec<String> {
        crate::folders::driven().into_iter().map(|f| f.key).collect()
    }

    /// A car in the player's own folder is taken before the game's; the others are the game's,
    /// and so is the model the player's folder does not have.
    #[test]
    fn a_players_file_goes_before_the_games() {
        let own = scratch("own");
        let text = std::fs::read_to_string(game().join("piera").join(NAME)).unwrap();
        let changed = text.replacen("wheelbase: 1.84,", "wheelbase: 1.85,", 1);
        assert_ne!(text, changed);
        std::fs::write(own.join("piera").join(NAME), changed).unwrap();
        let Read { cars, faults, .. } = read_from(Some(&own), &[game()]);
        assert!(faults.is_empty(), "{faults:?}");
        assert_eq!(keys(&cars), games());
        assert_eq!(cars[2].file.physics.wheelbase, 1.85);
        assert_eq!(cars[2].model, CarKind::Piera.folder().model);
        assert_eq!(cars[5].file.physics.wheelbase, CarKind::Berta.file().physics.wheelbase);
        let _ = std::fs::remove_dir_all(&own);
    }

    /// A car with a wrong file is left out, the game's own not in its place, and the fault is said
    /// with its file and line; so is a folder without files. The others are there.
    #[test]
    fn a_car_with_a_fault_is_left_out() {
        let own = scratch("wrong");
        std::fs::write(own.join("piera").join(NAME), "(format: 1, physics: (wheelbas: 1.0))").unwrap();
        std::fs::create_dir_all(own.join("empty")).unwrap();
        std::fs::create_dir_all(own.join("Big Car")).unwrap();
        std::fs::create_dir_all(own.join("big_car")).unwrap();
        let Read { cars, faults, .. } = read_from(Some(&own), &[game()]);
        assert_eq!(keys(&cars), games().into_iter().filter(|k| *k != "piera").collect::<Vec<_>>());
        assert_eq!(faults.len(), 4, "{faults:?}");
        assert!(faults[0].contains("Big Car") && faults[0].contains("small letters"), "{faults:?}");
        assert!(faults[1].contains("big_car") && faults[1].contains("small letters"), "{faults:?}");
        assert!(faults[2].contains("no file car.ron") && faults[2].contains("empty"), "{faults:?}");
        assert!(faults[3].contains("piera") && faults[3].contains("line 1") && faults[3].contains("wheelbas"), "{faults:?}");
        let _ = std::fs::remove_dir_all(&own);
    }

    /// One more folder, a copy under a name of its own: the game lists it after its own cars, with
    /// its own setups folder, and it is the same car.
    #[test]
    fn a_folder_more_is_a_car_more() {
        let own = scratch("more");
        std::fs::remove_dir_all(own.join("piera")).unwrap();
        std::fs::create_dir_all(own.join("prova")).unwrap();
        let text = std::fs::read_to_string(game().join("piera").join(NAME)).unwrap();
        let text = text.replacen("label: \"la Piera\"", "label: \"la Prova\"", 1);
        let order = text.lines().find(|l| l.trim_start().starts_with("order:")).unwrap();
        std::fs::write(own.join("prova").join(NAME), text.replacen(order, "", 1)).unwrap();
        std::fs::copy(game().join("piera/piera.glb"), own.join("prova/prova.glb")).unwrap();
        let Read { cars, faults, .. } = read_from(Some(&own), &[game()]);
        assert!(faults.is_empty(), "{faults:?}");
        assert_eq!(keys(&cars), [games(), vec!["prova".into()]].concat());
        let more = &cars[games().len()];
        assert_eq!(more.game.label, "la Prova");
        assert_eq!(format!("{:?}", more.file.params()), format!("{:?}", CarKind::Piera.params()));
        let _ = std::fs::remove_dir_all(&own);
    }

    /// A copy of the car of the files that name none, only its name changed, comes after it and is
    /// known for a car more; a folder in a game car's place is that car.
    #[test]
    fn a_copy_does_not_take_its_cars_place() {
        let own = scratch("copy");
        std::fs::remove_dir_all(own.join("piera")).unwrap();
        for key in ["rossa", "scheggia"] {
            std::fs::create_dir_all(own.join(key)).unwrap();
            std::fs::copy(game().join("scheggia").join(NAME), own.join(key).join(NAME)).unwrap();
        }
        std::fs::copy(game().join("scheggia/scheggia.glb"), own.join("rossa/rossa.glb")).unwrap();
        std::fs::create_dir_all(own.join("rossa/setups")).unwrap();
        for name in ["road.json", "drift.json"] {
            std::fs::copy(game().join("scheggia/setups").join(name), own.join("rossa/setups").join(name)).unwrap();
        }
        let Read { cars, faults, .. } = read_from(Some(&own), &[game()]);
        assert!(faults.is_empty(), "{faults:?}");
        assert_eq!(keys(&cars)[..3], ["scheggia", "rossa", "camoscio"]);
        let extra: Vec<bool> = cars.iter().map(|c| c.extra).collect();
        assert_eq!(extra, (0..=games().len()).map(|i| i == 1).collect::<Vec<_>>());
        let _ = std::fs::remove_dir_all(&own);
    }

    /// A flag has one form for every car: a player's car more that gives it another is left out.
    #[test]
    fn a_flag_has_one_form() {
        let own = scratch("flags");
        std::fs::rename(own.join("piera"), own.join("rossa")).unwrap();
        let text = std::fs::read_to_string(game().join("piera").join(NAME)).unwrap();
        let (at, end) = (text.find("\"--sunroof\"").unwrap(), text.len());
        let value = at + text[at..end].find("value:").unwrap();
        let line = value + text[value..].find('\n').unwrap();
        std::fs::write(own.join("rossa").join(NAME), format!("{}{}", &text[..value], &text[line..])).unwrap();
        std::fs::copy(game().join("piera/piera.glb"), own.join("rossa/rossa.glb")).unwrap();
        let Read { cars, faults, .. } = read_from(Some(&own), &[game()]);
        assert_eq!(keys(&cars), games());
        assert!(faults.len() == 1 && faults[0].contains("--sunroof takes no value"), "{faults:?}");
        let _ = std::fs::remove_dir_all(&own);
    }

    /// No car at all stops the start.
    #[test]
    fn no_car_is_an_error() {
        assert!(keep(Read::default()).unwrap_err().contains("no car to drive"));
    }

    /// The list of the game's files names its cars: none is missing from a checkout.
    #[test]
    fn none_of_the_games_cars_is_missing() {
        assert_eq!(missing(), Vec::<&str>::new());
        let list = include_str!("../../../packaging/models.txt");
        assert_eq!(list.lines().filter(|l| l.contains("  cars/")).count(), games().len() + crate::folders::only_parked().len());
    }

    /// A car's own colours take the palette's place: its paint option names them, its flag takes them,
    /// and the parked ones wear them. What is wrong with them is told.
    #[test]
    fn a_car_brings_its_own_colours() {
        use crate::vehicle_kinds::own_or_palette;
        let text = std::fs::read_to_string(game().join("gipippa").join(NAME)).unwrap();
        let with = |own: &str, first: &str| {
            let s = text.replacen("        label: \"la Gipippa\",", &format!("        label: \"la Gipippa\", own_colours: [{own}],"), 1);
            s.replacen("colour: \"orange\"", &format!("colour: \"{first}\""), 1)
        };
        let two = "(\"lime\", (0.4, 0.7, 0.2)), (\"snow_white\", (0.9, 0.9, 0.9))";
        let car = parse("gipippa/car.ron", &with(two, "snow-white")).unwrap();
        let paint = car.1.options.iter().find(|o| o.colour.is_some()).unwrap();
        assert_eq!((paint.first, car.1.own_colours[1].1), (1, [0.9, 0.9, 0.9, 1.0]));
        let one = "(\"lime\", (0.4, 0.7, 0.2))";
        for (own, first, why) in [
            (two.to_string(), "orange", "\"orange\" is none of own_colours: lime, snow_white"),
            ([one, one].join(", "), "lime", "\"lime\" is there twice"),
            (one.replace("0.7", "70"), "lime", "from 0 to 1"),
            (one.replace("lime", "Lime"), "Lime", "small letters"),
            (one.replace("lime", "12"), "12", "small letters"),
            (vec![one; 17].join(", "), "lime", "at most 16"),
        ] {
            let e = parse("gipippa/car.ron", &with(&own, first)).map(|_| ()).unwrap_err();
            assert!(e.contains(why) && e.contains(", line "), "{own}: {e}");
        }
        let bus = std::fs::read_to_string(game().join("bus").join(NAME)).unwrap();
        let bus = bus.replacen("        label: \"il Bus\",", &format!("        label: \"il Bus\", own_colours: [{two}],"), 1);
        assert_eq!(OnlyParked::read("bus", &bus.replacen("colours: 6,", "", 1)).unwrap().own_colours.len(), 2);
        let e = OnlyParked::read("bus", &bus).map(|_| ()).unwrap_err();
        assert!(e.contains("colours is of the palette"), "{e}");
        // (None of its own: the palette, as it is.)
        let palette = own_or_palette(&[]);
        assert!(palette.iter().zip(crate::vehicle_kinds::PALETTE).all(|(a, b)| (a.0.as_str(), a.1) == b) && palette.len() == 16);
    }

    /// What is wrong in the game's part is told with its line, and what only a player's car can
    /// have wrong too: one that cannot be built.
    #[test]
    fn a_wrong_part_for_the_game_is_told_where_and_why() {
        let text = std::fs::read_to_string(game().join("piera").join(NAME)).unwrap();
        for (from, to, why) in [
            ("does: Roof", "does: Door", "Door"),
            ("colour: \"red\"", "colour: \"tartan\"", "\"tartan\" is no colour of the palette"),
            ("colours: 6,", "colours: 60,", "parked: colours: 1 to 16"),
            ("roadside: (share: 0.12)", "roadside: (share: 0.0)", "parked: a share is above 0"),
            ("            roadside: (share: 0.12)", "            standing: (mass: 1.0, front: 0.5, cg_height: 0.5, yaw_inertia: 1.0, handbrake: (0.0, 1.0), tyre: (radius: 0.3, patch: (0.1, 0.1), slide: (0.8, 0.8), stiffness: (1.0, 1.0), relaxation: 0.5, rolling: 0.01)),\n            roadside: (share: 0.12)", "parked: standing is of a folder without physics"),
            ("(\"driveline.clutch_capacity\"", "(\"driveline.clutch\"", "\"driveline.clutch\" is no common row"),
            ("sets: TyrePressure(Front)", "sets: BeamBar", "needs a twist beam at the rear"),
            ("speedometer: (to: 120, step: 20)", "speedometer: (to: 120, step: 0.0001)", "to is 1 to 40 of them"),
            ("\"needle_speed\"", "\"needle_sped\"", "\"needle_sped\" is no part the game knows"),
        ] {
            let bad = text.replacen(from, to, 1);
            assert_ne!(bad, text, "{from}");
            let e = parse("piera/car.ron", &bad).map(|_| ()).unwrap_err();
            assert!(e.contains(why) && e.contains(", line "), "{to}: {e}");
        }
        // (Each setup is a file read at the start: one of a name, and no more than a car can use.)
        let text_of = |n: usize, name: &dyn Fn(usize) -> String| {
            let list: String = (0..n).map(|i| format!("(name: \"{}\"), ", name(i))).collect();
            text.replacen("        label: \"la Piera\",", &format!("        label: \"la Piera\", setups: [{list}],"), 1)
        };
        for (bad, why) in [(text_of(2, &|_| "a".into()), "\"a\" is there twice"), (text_of(51, &|i| format!("s{i}")), "50 at most")] {
            let e = parse("piera/car.ron", &bad).map(|_| ()).unwrap_err();
            assert!(e.contains(why), "{e}");
        }
        let own = scratch("built");
        let from = text.find("mount: Body([").unwrap();
        let body_mount = &text[from..from + text[from..].find("])").unwrap() + 2];
        std::fs::write(own.join("piera").join(NAME), text.replacen(body_mount, "mount: Axle", 1)).unwrap();
        let Read { cars, faults, .. } = read_from(Some(&own), &[game()]);
        assert!(cars.len() == games().len() - 1 && faults[0].contains("cannot be built"), "{faults:?}");
        let _ = std::fs::remove_dir_all(&own);
    }

    /// Every kind that stands parked is a body that can be hit, and one its file says is near those the
    /// physics gives.
    #[test]
    fn every_parked_kind_is_a_body() {
        for p in parked() {
            let started = std::time::Instant::now();
            let b = *p.body();
            let (f, r) = (b.wheels[0][0] - b.cg[0], b.cg[0] - b.wheels[2][0]);
            let radii = b.yaw_inertia / (b.mass * f * r);
            println!("{:10} {:6.1} kg, front {:.3}, yaw {:6.0} ({radii:.2} m a b), {:?}", p.key, b.mass, r / (f + r), b.yaw_inertia, started.elapsed());
            assert!((f + r - p.figures.wheelbase).abs() < 0.02, "{}: {} m", p.key, f + r);
            assert!((500.0..1200.0).contains(&b.mass) && (0.9..1.7).contains(&radii), "{}", p.key);
        }
        // Il Bus is the minibus's shell and running gear: what its file says is the minibus's physics.
        let bus = parked().iter().find(|p| p.key == "bus").unwrap().body();
        let berta = Standing::of(&read().iter().find(|c| c.key == "berta").unwrap().file);
        for (own, its) in [(bus.mass, berta.mass), (bus.yaw_inertia, berta.yaw_inertia), (bus.cg[1], berta.cg[1])] {
            assert!((own / its - 1.0).abs() < 0.01, "{own} against {its}");
        }
        assert!((bus.cg[0] - berta.cg[0]).abs() < 0.02, "{} against {}", bus.cg[0], berta.cg[0]);
        // One that is short of it is refused.
        let bus = std::fs::read_to_string(game().join("bus").join(NAME)).unwrap();
        for (from, to, why) in [("standing:", "sitting:", "sitting"), ("mass: 1073.0", "mass: 0.0", "above 0"), ("front: 0.42", "front: 1.2", "share")] {
            let e = OnlyParked::read("bus", &bus.replacen(from, to, 1)).map(|_| ()).unwrap_err();
            assert!(e.contains(why), "{e}");
        }
    }

    /// A file of any size may lie in a player's folder: one that is too large is not read, and its car is left out.
    #[test]
    fn a_file_too_large_is_not_read() {
        let own = scratch("large");
        let text = std::fs::read_to_string(game().join("piera").join(NAME)).unwrap();
        for (name, most) in [("piera.glb", MOST_MODEL), (NAME, MOST_TEXT)] {
            std::fs::write(own.join("piera").join(NAME), &text).unwrap();
            let file = std::fs::File::create(own.join("piera").join(name)).unwrap();
            file.set_len(most + 1).unwrap();
            let Read { cars, faults, .. } = read_from(Some(&own), &[game()]);
            assert!(cars.len() == games().len() - 1 && faults.len() == 1 && faults[0].contains(name) && faults[0].contains("larger than"), "{faults:?}");
        }
        let _ = std::fs::remove_dir_all(&own);
    }

    /// A name that no folder has is said, and the vehicle is parked all the same; a word that no
    /// file has is refused by that word, `physics` misspelt too.
    #[test]
    fn a_wrong_name_in_a_parked_vehicles_file_is_said() {
        let bus = std::fs::read_to_string(game().join("bus").join(NAME)).unwrap();
        let read = |changed: String| {
            let mut read = Read::default();
            read.add(OnlyParked::read("bus", &changed).map(|o| {
                let (key, figures) = ("bus".to_string(), o.parked);
                Folder::Parked(ParkedFolder { key, figures, colours: Vec::new(), car: None, model: None, extra: false, out: AtomicBool::new(false), body: OnceLock::new() })
            }));
            (read.faults.clone(), read.kept().no_such_names())
        };
        let (faults, names) = read(bus.replacen("\"piera\"", "\"pierra\"", 1));
        assert!(faults.is_empty(), "{faults:?}");
        // (Alone here, so the minibus, whose shell it is, is not there either.)
        assert!(names.iter().any(|n| n.contains("cars/bus") && n.contains("'pierra'")), "{names:?}");
        let (faults, _) = read(bus.replacen("    game: (", "    phisics: (mass: 1.0),\n    game: (", 1));
        assert!(faults.len() == 1 && faults[0].contains("phisics"), "{faults:?}");
        // The game's own folders name no one who is not there.
        assert_eq!(run().no_such_names(), Vec::<String>::new());
    }
}
