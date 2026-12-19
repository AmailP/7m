# Car names: Italian names of our own

Each car gets a name with character: a nickname or model name of ours in the Italian
manner, with the trade's own word for its body beside it. The names are shown in the game
and the docs, and they become what is typed and saved, with everything a player has saved
carried over.

This list is a careful first pass by web search, made by someone who is not a lawyer. It
finds names in use; it does not search the trademark registers of Italy, the EU or
elsewhere. The choice of each name is the owner's.

## The naming rule (for `AGENTS.md`, "Ground rules")

> **Each car has a nickname of ours, said with its article, and a trade word.** "La
> Scheggia", "il Camoscio", "la Piera": the article belongs to the name wherever it
> is shown, as Italians say it. The nickname is coined the way
> Italians named their cars themselves: an animal, a diminutive, a given name, a word for
> how the car goes or what it is like, a number or a letter spelled out. The trade word is the
> coachbuilders' and the trade's common one for what the car is (barchetta, berlina,
> utilitaria, coppa, furgone, 4x4), written small. The bus is called by the plain word,
> "il Bus". A new nickname is searched on the web as a car, a maker
> and a nickname, past and present, in Italy and abroad, and is used when the search
> finds it free; the search and its date go in the car's design note. Docs introduce a
> car once as "la Piera, the city car" and then use the name; the game shows the
> name alone.

## The names

Checked on 19 December 2026 by web search ("as a car model, maker, nickname or
motorcycle"; some names shared one search). "Free" means the search found none. The
links are in the hand-over report, with the real cars' names that the rule keeps out of
this file.

| Car (key today) | Pick | Where it comes from | Other candidates |
|---|---|---|---|
| roadster (`roadster`) | **la Scheggia**, barchetta (`scheggia`) | A scheggia is a splinter, and "andare come una scheggia" is to go like a shot. Barchetta, little boat, is the coachbuilders' word since the late 1940s for an open two-seater with no roof to speak of. Free. | *Pelèr* (Lake Garda's morning wind): free. **Not cleared**: *Libellula* (a 1964 coachbuilt cabriolet), *Cavalletta* (a 1976 show car), *Settemme* (a current model's name and a past maker's name sit inside it). |
| hatchback 4x4 (`hatchback-4x4`) | **il Camoscio**, 4x4 (`camoscio`) | The chamois, sure-footed on the mountain. Free. | *Scarpone* (the mountain boot), *Capretta* (the little goat): free. *Stambecco*: **not cleared**, a vehicle in another driving game. |
| city car (`city-car`) | **la Piera**, utilitaria (`piera`) | A woman's name of the grandmothers' time, as families named the little car that was one of them; a pair with la Berta. Utilitaria is the period's class word. Free. | Free: *lo Scricciolo* (the wren, anything tiny), *il Borbottino* (the little grumbler, after its twin's sound), *la Bicilindrina*, *la Briciola*, *la Nocciolina*, *la Pulce*. **Not cleared**: *la Formichina* (a 1950s scooter carried the masculine form), *la Trottolina* (a 1940 microcar). |
| cup hatchback (`cup-hatchback`) | **la Peperina**, coppa (`peperina`) | A peperina is a peppery, lively one; coppa is the common word for a cup race. Free. | *Furetto* (the ferret): free. |
| saloon (`saloon`) | **la Paciosa**, berlina (`paciosa`) | Paciosa: placid, easy-going, as a soft six-cylinder family saloon is. Free. | *Seicilindri* (six cylinders spelled out): free as a word, but a current car is named in the same manner with another number. |
| bus (`bus`) | **il Bus** (`bus`, unchanged) | The plain word, as Italians say it. Nobody's name. | *Pulmino* as its trade word in descriptions. |
| sports saloon (not yet drivable) | **la Lepre**, berlina sport (`lepre`) | The hare. Free. | *Faina* (the marten): **not cleared**, a 1949 one-off carried it from its coachbuilder's name. |
| van (not yet drivable) | **la Berta**, furgone (`berta`) | A woman's name of the grandmothers' time, a seabird of these coasts, and the pile-driver's ram: a nickname for a patient carrier. Known use: a racing-car constructor who entered Grands Prix in the 1970s carries it as a surname; a delivery van and a racing car are far apart, and the name is chosen knowing it. | *il Van* (the plain word, beside il Bus). |
| cut-off-tail hatchback (planned) | **la Codamozza** (`codamozza`) | Coda mozza, docked tail, written as one word: our own turn on the coachbuilders' coda tronca. Free; a sports car carries the coachbuilders' term itself as one word, so that form is left to it. | Its own plan decides. |

Barchetta stays a small-letter trade word: a maker once sold a model under that word
alone, and coachbuilders still use it freely for the body style. Giardiniera and
campagnola, which were models' own names more than styles, are left aside.

## Where a car's name lives

**Shown names** (text only; no saved data touched):

- `crates/m7-app/src/cars/<car>.rs`: `label` (drawer, HUD, touch menu, O cycle, messages).
- `crates/m7-app/src/help.rs`: the help card's car lines, and its tests' strings.
- `cli.rs` (`--car` and `--setup` help text), `web.rs` notes, `web/index.html` link text.
- `crates/m7-mcp/src/main.rs`: tool descriptions and the lists of cars.
- `docs/manual.md` ("Choosing a car" and each car's chapter), `README.md`, CHANGELOG
  "Unreleased", `docs/design.md`, `docs/developing.md`; the help card's picture in
  `docs/img/`.
- Each car's `selftest.rs` lines that print its name.

**Typed and saved keys** (on players' machines; the old ones keep working):

- `CarDef::key`: `--car`, `?car=` on the web, `car.json`, recordings, the control
  channel and the MCP server's `car` values; best times and notes where they hold a
  car's key.
- `CarDef::setups_subdir`: the folder `setups/<key>/` (the roadster's setups stay in the
  folder itself). The bus keeps its key and its folder.
- A new `CarDef::old_keys` list. `CarKind::parse` accepts new and old keys. On start, a
  saved file holding an old key is read as the new one and written back with it, and an
  old setups folder is renamed to the new one when the new one is absent; with both
  present, both are read and nothing is moved.
- Tests: every old key parses to its car; a scratch `M7_HOME` holding a 0.3.0
  `car.json`, setups folders and best times starts with the same car, setups and times,
  and holds the new names afterwards; a second start changes nothing; the table's test
  that keys are unique covers old and new together.

## Stages

Each merges alone and could be released alone.

1. **The rule and the shown names.** The rule in `AGENTS.md`, `label` for the six cars,
   help card, manual, README, CHANGELOG, web link text, MCP descriptions, the help
   card's picture. Keys untouched.
2. **New keys accepted.** `old_keys`, `--car` and `?car=` take both, `--help` and the
   docs show the new ones. Saved files still hold the old keys.
3. **Saved data carried over.** `car.json`, setups folders, best times and recordings
   move to the new keys as above, with the tests on a 0.3.0 folder. The manual's "Where
   your files live" says what was renamed.
4. **Later cars.** The sports saloon, the van and the cut-off-tail hatchback take their
   names from this table when they become drivable; their parked kinds in `vehicles.rs`
   keep their rows.

## What stays as it is

- A player's saved setups, best times and car choice: all read, all kept, under the new
  names after stage 3.
- The roadster's physics trace (`m7-physics --test regression`) and every figure of every
  car: this change is words and keys.
- The code's own identifiers (`CarKind::CityCar`, `cars/city_car.rs`, the physics
  modules, test names) and the English descriptions in comments: the code says what a
  car is, the name says what it is called.
- `7m --selftest`: its output is saved before each stage and compared after. Lines that
  print a car's name or key change by that word and nothing else; the full list of
  changed lines is given to the owner with the stage for acceptance.
- Scene names, challenge keys and place names.
