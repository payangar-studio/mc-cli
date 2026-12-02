---
name: mod-human-validation
description: Hand the mod over to a person who plays it to validate a change, in a dev client joined to a dev server, with the scene set up beforehand. Use when a box of the pull request's checklist needs a person's judgment in game (how it feels, looks or sounds, a flow no test can judge), when the user wants to try or check the mod in game ("let me test it", "je veux tester", "lance-moi le jeu", "validation humaine"), or before marking ready a pull request whose change a person must see. Not a replacement for the automated proof that AGENTS.md asks for.
---

# Human validation

A person plays the change and judges it. The agent prepares everything else:
the build, the server, the scene. The person only plays, looks, and gives a
verdict.

## 1. Before handing over

- The build and the tests of the change pass: a person's time is not spent on
  what a test can catch.
- Write down what the person must check: a few observable points, each with
  what to do and what to expect ("hit a zombie with the sword: it is knocked
  back two blocks"). This list is what you hand over in step 4.

## 2. Start the game

```sh
mod run --human [--profile <name>] [--with <mod>]... [--loader <loader>] [--no-op]
```

- It starts a dev server, makes the player an operator, then starts the
  client, which joins the server. It blocks until the person closes the game,
  then stops the server: run it in the background.
- Wait for the line `` `op <name>` on the dev server: `` in its output
  (`` `deop <name>` `` with `--no-op`). The name in that line is the
  player's: use it in the commands of step 3. A warning that the command
  could not run instead means the operator status is not the one asked:
  send that command with `mod rcon` once the server answers.
- The player is an operator by default. Pass `--no-op` only when the check
  needs a player without the operator status (permissions, what a regular
  player may or may not do).
- `--profile <name>` adds a test profile's mods, resource packs and options.
- The run lives in `runs/.human/`, emptied at each start: the world is new
  each time, and the logs stay until the next human run.

The client starts with the person's preferences: `client.toml` (the
project's, versioned), over the `[client]` table of the machine configuration
(the person's own, `<user config dir>/minecraft/config.toml`). They set the
player name, `memory`, `width`, `height` and game options (`[options]`). A
preference only this person wants goes in the machine configuration; change
`client.toml` only when asked, since it applies to everyone working on the
mod.

## 3. Set up the scene

Send the server commands that put the person right where the check starts,
rather than asking them to type the commands:

```sh
mod rcon <command>
```

- Wait until the player is in: `mod rcon list` names them.
- Typical commands: `gamemode`, `give`, `tp`, `time set`, `weather`,
  `summon`, `effect`, `gamerule`. The answer of each is printed: read it, a
  typo answers with an error, not a failure.

## 4. Hand over

Tell the person the game is ready and give them the list of step 1, in order.
Ask them to say what they saw for each point, and to close the game once
done.

## 5. Gather the verdict

- A point is validated only on the person's explicit word. Check its box in
  the pull request then, never before.
- A point that fails: ask what they saw, read `runs/.human/logs/latest.log` and
  `runs/.human/server/logs/latest.log`, find the cause. Fix it as AGENTS.md
  says (a test that fails before the fix when the bug can be tested), then
  validate again from step 1.
- Once the game is closed, check that `mod run --human` exited. If it is
  still running after a minute, stop it.
