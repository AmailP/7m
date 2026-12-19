# Car names: Italian names of our own

Each car gets a name with character: a nickname or model name of ours in the Italian
manner, with the trade's own word for its body beside it. The names are shown in the game
and the docs, and they become what is typed and saved, with everything a player has saved
carried over.

This list is a careful first pass by web search, made by someone who is not a lawyer. It
finds names in use; it does not search the trademark registers of Italy, the EU or
elsewhere. The choice of each name is the owner's.

## The naming rule (for `AGENTS.md`, "Ground rules")

> **Each car has a name of ours and a trade word.** The name is coined the way Italian
> cars got theirs: a place or a wind from the game's own scenes, an animal or a
> diminutive as people's nicknames were made, a letter or a number spelled out. The trade
> word is the coachbuilders' and the trade's common one for what the car is (spider,
> berlina, utilitaria, coppa, furgone, pulmino, coda tronca, 4x4). A new name is searched
> on the web as a car, a maker and a nickname, past and present, in Italy and abroad, and
> is used when the search finds it free; the search and its date go in the car's design
> note. A scene's own name stays the scene's. Docs introduce a car once as "the
> Scricciolo, the city car" and then use the name; the game shows the name alone.

## The names

Checked on 19 December 2026 by one web search per name ("as a car model, maker, nickname
or motorcycle"). "Free" means the search found none. The links are in the hand-over
report, with the real cars' names that the rule keeps out of this file.

| Car (key today) | Pick | Where it comes from | Other candidates |
|---|---|---|---|
| roadster (`roadster`) | **Pelèr spider** (`peler`) | The Pelèr is the north wind of Lake Garda's mornings, light and quick; cars were named after winds for decades. Free. | *Cavalletta* (grasshopper: light, wings over the wheels): **not cleared**, a 1976 show car carried it. *Settemme* (7m spelled out): **not cleared**, a current model's name and a past maker's name sit inside it. |
| hatchback 4x4 (`hatchback-4x4`) | **Camoscio 4x4** (`camoscio`) | The chamois, sure-footed on the mountain: an animal nickname as people gave them. Free. | *Madonie 4x4* (the mountains above the coast road): free as a car, but the name is tied to a road race's circuit. *Stambecco* (ibex): **not cleared**, a vehicle in another driving game. |
| city car (`city-car`) | **Scricciolo utilitaria** (`scricciolo`) | The wren, and the word Italians use fondly for anything tiny: a nickname of the kind small cars earned. Utilitaria is the period's class word. Free. | *Lampara* (the fishing boats' lamp; the coast road starts at Lampare): free. *Tusina*: left, Tusa is the scene's name. |
| cup hatchback (`cup-hatchback`) | **Sarca coppa** (`sarca`) | The Sarca is the river that runs through the Busa into the lake; coppa is the common word for a cup race. Free. | *Brione coppa* (the hill between Riva and Torbole): free. |
| saloon (`saloon`) | **Pollina berlina** (`pollina`) | Pollina is the hill village above the coast road; family saloons of its period were named after towns. Free as a car (a car dealer in Sicily trades under the family name). | *Gibilmanna berlina*: not searched. *Seicilindri* (six cylinders spelled out): not searched. *Cefalù*: left, it is the scene's name. |
| bus (`bus`) | **Torbole pulmino** (`torbole`) | Torbole is the windsurfers' village at the head of the lake, where such buses still park; pulmino is the everyday word for a small bus. Free. | *Halaesa pulmino* (the ancient town above Tusa): free. |
| sports saloon (not yet drivable) | **Ponale berlina sport** (`ponale`) | The Ponale road, cut into the cliff above the lake. Free. | *Vinessa* (a Garda wind from the east): free. |
| van (not yet drivable) | **Nago furgone** (`nago`) | The village on the saddle above Torbole; furgone is the trade's word. Free. | *Brione furgone*: free. |
| cut-off-tail hatchback (planned) | **Tenno coda tronca** (`tenno`) | The village and lake above Riva; coda tronca is the coachbuilders' term for a cut-off tail. Free. | *Lampara*, *Vinessa*. Its own plan decides. |

Trade words left aside because a maker also used them as a model's own name: barchetta,
giardiniera, campagnola. Winds that cars already carry are left to those cars.

The roadster's key keeps a plain-letter form (`peler`); the shown name carries the accent
where the game's font has the glyph (checked in stage 1, "Peler" otherwise).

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
  folder itself).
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
