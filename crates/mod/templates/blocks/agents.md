## Mod socle

This repository is a Minecraft mod managed with `mc-cli` (`mod` binary). Each Minecraft version has its own branch, named after it; the default branch is the newest.

### What is where

- `mod.toml`: the mod's identity and contract (id, package, side, loaders, license, dependencies). The build fills the loader metadata and the publication from it: declare a dependency there, once.
- `page/`: the project page on the platforms; `page/page.toml` holds the platform ids.
- `changelogs/`: the release notes, one file per version, written by hand.
- client.toml at the root, optional: the client preferences of `mod run --human` (player name, memory, window, game options), shared by everyone working on the mod; each person's own go in the `[client]` table of their machine configuration.
- art/textures/, once a texture is drawn: the sources of the textures, drawn or reworked by a person, one `.kra` per texture, versioned; their PNGs are exported into the mod's assets.
- `common/`, `fabric/`, `neoforge/`: the mod's code, one subproject per loader plus the shared code; a single-loader mod has only its loader's subproject.
- Mixin configurations: in the resources of the subproject holding their mixins, named `<id>.mixins.json` (every loader), `<id>.fabric.mixins.json` or `<id>.neoforge.mixins.json` (one loader), `<id>.client.mixins.json` (Fabric client resources). The build declares only these names.
- The socle, rewritten by `mod update`: `.mod/`, `build-logic/`, the Gradle wrapper and `settings.gradle.kts`, the socle's skills and agents, its workflows (`mod-` prefix) and this block.

### Use the CLI

| To | Run |
|---|---|
| Bring the socle of this repository to the CLI's version | `mod update` |
| Port the mod to another Minecraft version, on a new branch; then follow the `mod-port` skill | `mod port <version>` |
| Configure the GitHub repository once the version branch is pushed: ruleset of the release tags, vault variables, CODEOWNERS, default branch, design page | `mod setup [--no-github]` |
| Create a new mod repository, elsewhere | `mod init [dir]` |
| Have a person play the mod to validate it, on a dev server they join as an operator; follow the `mod-human-validation` skill | `mod run --human [--profile <name>] [--no-op]` |
| Send a command to that dev server, such as setting up a scene | `mod rcon <command>` |
| Draft a texture on a new layer in the person's editor, then read it back with their changes; follow the `mod-texture` skill | `mod texture draft <texture> <file>`, `mod texture view <texture>` |
| Hand a texture to another agent, in its own Orca tab, and go on with other work; follow the `mod-texture` skill | `mod texture generate <texture> "<request>" --worker` |
| Have a person draw a texture, prepared in their editor; follow the `mod-texture` skill | `mod texture open <texture> [--base <vanilla>]... [--reference <vanilla>]...` |
| Write a texture's PNG into the mod's assets | `mod texture export [<texture>]` |

Every command runs without a terminal: a missing value is an error that names the argument to pass. Never pass `--force` without the user's go: it overwrites what they changed.

### Tests

| Layer | Run locally |
|---|---|
| Build and unit tests | `./gradlew build` |
| Side matrix: a dedicated server and a client with different mod sets, logs in `runs/sides/`; CI does not run it, so run it before a release and after changing `side`, the network or the loaders | `mod test [--loader <loader>] [--case <case>]` |

### What counts as proof

- A bug fix: a test that fails before the fix and passes after it.
- A feature: a test that exercises it in the game, not only its compilation.
- A screen: a screenshot test.
- Done means these pass locally and CI is green on the pushed branch.

### Every Minecraft version

- The versions to maintain are the remote branches named after a Minecraft version that hold `.mod/`: list them after a `git fetch`, never from memory.
- A feature goes to all of them.
- A bug fix goes to every version that has the bug: check each one, and say in the pull request which are concerned and why the others are not.
- Build it on one version first, then carry it to the others.
- The work is done only once every version concerned has it.

### Building an issue

- Before coding, open a draft pull request that closes the issue (`Closes #N`). Its description is the checklist of the steps and the proof, written from the issue and the design.
- A box that needs a person's judgment in game is checked only on their word, through the `mod-human-validation` skill.
- Check each box once done; strike a box dropped on purpose and say why. Mark the pull request ready only once every box is checked or struck.

### Sides

- The side is set once, as `side` in `mod.toml`: `client`, `server`, `both-required` or `both-optional`. The loader metadata, the platform sides, the config scopes and the test matrix follow from it; change it there only.
- Client code (rendering, screens, key bindings, anything under `net.minecraft.client`) lives in the client source set and is reached only from the client entrypoint: a dedicated server has none of these classes.
- A client-only mod has client settings only.
- Fabric refuses no client that lacks a mod required on both sides: a `both-required` mod checks the other side itself.
- NeoForge disconnects a client that lacks a required network channel: a `both-optional` mod declares its channels optional.

### Never

- Edit a file of the socle: `build-logic/` (including the loader metadata templates of `build-logic/templates/`), the `vendor` packages, `.mod/`, the socle's skills, agents and workflows. `mod update` rewrites them and refuses to overwrite a hand edit.
- Push a `v*` tag without the user's go: a tag publishes the mod.
- Print, ask for or store a secret. Publication runs in CI only, with the vault's tokens.

### Agent instructions

- Follow the `editing-agents-md` skill before changing any AGENTS.md or CLAUDE.md; CI runs its check.
- After a finding that could recur beyond the current work (a review, a validation, a human report), ask what in the harness would have prevented it: a check first; otherwise a rule in the closest AGENTS.md; otherwise nothing.
- When a change removes the cause behind such a rule (a check now covers it, the code changed), update or remove the rule.
