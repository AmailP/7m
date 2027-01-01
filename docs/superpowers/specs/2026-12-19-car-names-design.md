# Car names: Italian names of our own

Each car gets a name with character: a nickname of ours in the Italian manner, with the
trade's own word for its body beside it. The name is the car's everywhere: what the game
shows, what is typed and saved, and what the code calls it.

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

Each was searched on the web on 19 December 2026 and found to be nobody's car.

| Car (key today) | Name (new key) | Trade word | Where it comes from |
|---|---|---|---|
| roadster (`roadster`) | **la Scheggia** (`scheggia`) | barchetta | A scheggia is a splinter, and "andare come una scheggia" is to go like a shot. Barchetta, little boat, is the coachbuilders' word for an open two-seater with no roof to speak of. |
| hatchback 4x4 (`hatchback-4x4`) | **il Camoscio** (`camoscio`) | 4x4 | The chamois, sure-footed on the mountain. |
| city car (`city-car`) | **la Piera** (`piera`) | utilitaria | A woman's name of the grandmothers' time, as families named the little car that was one of them; a pair with la Berta. Utilitaria is the period's class word. |
| cup hatchback (`cup-hatchback`) | **la Peperina** (`peperina`) | coppa | A peperina is a peppery, lively one; coppa is the common word for a cup race. |
| saloon (`saloon`) | **la Paciosa** (`paciosa`) | berlina | Placid, easy-going, as a soft six-cylinder family saloon is. |
| minibus (`bus`) | **la Berta** (`berta`) | pulmino | A woman's name of the grandmothers' time, a seabird of these coasts, and the pile-driver's ram: a nickname for a patient carrier. Hers since 29 December 2026; until then she was il Bus. |
| open 4x4 | **la Gipippa** (`gipippa`) | 4x4 | A playful made-up word. Named by the owner on 28 December 2026. |
| sports saloon | **la Lepre** (`lepre`) | berlina sport | The hare. |
| van (not yet drivable) | **il Bus** (`bus`) | furgone | The plain word, as Italians say it. Until 29 December 2026 it was la Berta. |
| cut-off-tail hatchback | **la Codamozza** (`codamozza`) | utilitaria | Coda mozza, docked tail, written as one word: our own turn on the coachbuilders' coda tronca. |
| sloping-hatch small hatchback (once "shoebox") | **la Scatoletta** (`scatoletta`) | utilitaria | A scatoletta is a little box or tin. |
| 2+2 coupé | **il Soffione** (`soffione`) | coupé | The dandelion's clock, a steam vent, a big puff of breath: for the turbocharger. |
| short wide hatchback | **la Tozza** (`tozza`) | berlinetta | Tozza is stocky: short and broad. Searched on 29 December 2026. |
| wide-arched hatchback with four driven wheels | **la Grintosa** (`grintosa`) | berlina 4x4 | Grintosa has grit: she digs in and pushes. Searched on 29 December 2026. |
| wedge saloon | **la Zeppa** (`zeppa`) | berlina sport | A zeppa is a wedge. Named by the owner on 23 December 2026. |
| short wedge coupé | **la Visiera** (`visiera`) | berlinetta | A helmet's visor: her windscreen wraps round the cabin like one. Searched on 29 December 2026. |
| smallest two-door saloon | **la Briciola** (`briciola`) | utilitaria sport | The crumb. Searched on 29 December 2026. |
| long square estate | **la Cassapanca** (`cassapanca`) | familiare | The chest that is also a bench: long, square, and everything goes inside. Searched on 29 December 2026. |

## Where a car's name lives

**Shown names** (text only):

- `crates/m7-app/src/cars/<car>.rs`: `label` (drawer, HUD, touch menu, O cycle, messages).
- `crates/m7-app/src/help.rs`: the help card's car lines, and its tests' strings.
- `cli.rs` (`--car` and `--setup` help text), `web.rs` notes, `web/index.html` link text.
- `crates/m7-mcp/src/main.rs`: tool descriptions and the lists of cars.
- `docs/manual.md` ("Choosing a car" and each car's chapter), `README.md`, CHANGELOG
  "Unreleased", `docs/design.md`, `docs/developing.md`; the help card's picture in
  `docs/img/`.
- Each car's `selftest.rs` lines that print its name.

**Keys** (what is typed and saved):

- `CarDef::key`: `--car`, `?car=` on the web, `car.json`, recordings, the control
  channel, the MCP server's `car` values, and best times and notes where they hold a
  car's key.
- `CarDef::setups_subdir`: the folder `setups/<key>/`, with the built-in setups under it
  (the roadster's setups stay in the folder itself). The minibus's old folder, `bus`, is still read (`earlier_keys` in her `car.ron`).
- Each option's key in `car.json` that carries the car's name (`city_car_paint`).
- The new keys replace the old ones outright. The manual's "Where your files live" and
  the CHANGELOG give the new names, so a player can rename a setups folder by hand.

**Code identifiers** (the same word as the table's key, in each language's case):

- `m7-app`: `CarKind` variants and their place in `ALL` and `TABLE`, `cars/<key>.rs`
  and `cars/<key>/` (selftest, cabin), the two older cabins' files, each car's
  `VehicleKind` and its builder in `vehicles.rs`, functions and constants that carry a
  car's name, test names.
- `m7-physics`: `cars/<key>.rs`, `CarParams::<key>()`, `tests/<key>.rs`.
- `m7-mcp` and `web`: the cars' names in code and links.
- `AGENTS.md` ("Adding a car" names the example files), `docs/architecture.md` and
  `docs/developing.md` where they name files, modules or types.
- Comments keep saying in English what each car is (a small rear-engined two-door of the
  1960s); the identifier says what it is called.

## Stages

Each merges alone and could be released alone.

1. **The rule and the shown names.** The rule in `AGENTS.md`, `label` for the six cars,
   help card, manual, README, CHANGELOG, web link text, MCP descriptions, the help
   card's picture.
2. **Keys.** `key`, `setups_subdir`, the built-in setups' folders, option keys, `--car`
   and `?car=`, the MCP server's values, docs and `--help`.
3. **Code identifiers.** One car per commit, a rename with no change of behaviour: the
   mesh hash tests and the self-test print the same after each.
4. **Later cars.** The sports saloon, the van and the cut-off-tail hatchback are parked
   kinds so far, and carry their names already: stages 2 and 3 gave them their keys
   (`--show-vehicle lepre`, `assets/models/parked/berta.glb`) and their `VehicleKind`
   variants (`Lepre`, `Berta`, `Codamozza`). A car made of one takes the same word for
   its `CarKind` and its files.

## What stays as it is

- The roadster's physics trace (`m7-physics --test regression`) and every figure of every
  car: this change is words, keys and identifiers.
- Every mesh: the hash tests' rows keep their hashes under the new names.
- `7m --selftest`: its output is saved before each stage and compared after. Lines that
  print a car's name or key change by that word and nothing else; the list of changed
  lines goes with the stage.
- Scene names, challenge keys and place names.
