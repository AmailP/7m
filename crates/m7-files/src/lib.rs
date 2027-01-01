//! The small files of the game and where they are: the player's folders (`paths`), a text file by
//! its path, on the disk or in the browser's storage (`store`), a JSON data file read with its
//! faults told by their place (`data_file`), and the local time for a file's name (`clock`). It
//! stands below the controls and the simulation, which save and read by it.

pub mod clock;
pub mod data_file;
pub mod paths;
pub mod store;
