# Rules for demos

A demo is a game that an agent opens for a player, to show a change and hear what they think
of it. The player drives; the agent follows along and talks to them inside the game.

## 1. Before: a quiet machine

- Open the game when the player asks for it, from a build that has the change.
- Nothing else heavy runs while the game is open: pause your builds, tests, renders and bakes
  and let them go on when it closes. Start no new ones meanwhile.
- Keep the player's own settings apart: `M7_HOME` is a folder of the demo's own. Copy the
  player's controls into it (`controls.json`, and the folders `controls/` and `wheels/` where
  they exist), so that their pad or wheel drives as they know it.
- Look at the places the demo goes to beforehand, and drive or render them once.
- Write the list of things to check: for each one what to do, what should happen, and the
  question you want answered. Few and concrete: "brake hard on the straight: does she stay
  straight?".

## 2. Opening the game

```sh
M7_HOME=<the demo's folder> ./target/release/7m --control-lan --try-card <card.txt> --car <car> --at <place>
```

A place on the real roads needs `--scene world` as well; without it the game opens on the lot.

- `--control-lan` opens the channel you follow and talk through (your MCP client on the same
  computer) and the tuning page for the player's phone or tablet.
- The instructions are on the game's screen, not only in the chat. `--try-card FILE` shows a
  card at the start: a subtitle and up to 8 lines, with what to look at and which keys.
- Check that the game came up and that the card and the first message were shown, and only
  then say that it is open.

## 3. During: one thing at a time

For each thing to check:

1. **Move the car** to where it is tried, when it is not there: `reset_car`, with `to_start`
   for the start.
2. **Say it before** with `show_toast`: what to do and what to look for. A line holds 120
   characters. It stays on the screen until the thing is done: a line lasts 30 seconds at
   most (`seconds`), so show it again as it goes out. `show_try_card` shows a new card with
   several lines, which stays until the player closes it.
3. **Watch** with `car_status` and `drive_summary` whether the player is doing it. Wait for
   them, and do not move the car in the middle of a drive without saying so first.
4. **Say it after** with `show_toast`: that it was seen, and what comes next.
5. **Ask for the feedback at once**, while the drive is fresh. The player presses **I**,
   clicks the spot, types, and leaves with Enter and Esc: only then is the note written and
   the game goes on, so say the keys on the screen. `wait_for_note` hands you the note. It
   waits 50 seconds at most and holds up the other tools meanwhile: call it with a short
   wait, again and again. Look at the note's picture and answer it on the screen in one line.

When the player changes the car or goes somewhere else, follow them: show what is to be
checked there, or leave the rest for later.

## 4. After: free roam

- When everything was tried and the feedback is in, say so on the screen and let the player
  drive on as they like, with no more instructions and no more moving of the car. The game
  stays open until they close it. Go on reading their notes.
- Then report in the chat: what was tried, what the player said of each thing, what the
  figures showed, and what was not tried. A thing nobody tried is not approved.

## Still to be developed

- **Prompts in the game**: a question with answers to pick, shown just after the player tried
  the thing. Until then the answer comes as a note (I) or in the chat.
- **Moving the car to any place** from the control channel. Today it goes back to the start or
  is reset where it stands; another place is chosen when the game is opened (`--at`), or by the
  player.
