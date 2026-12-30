---
name: mod-new
description: Creates a Minecraft mod with the `mod` CLI from start to finish, from `mod init` to a configured GitHub repository under payangar-studio. Use when the user asks to create, start or set up a new mod, with its name, one or more Minecraft versions and one or more loaders.
argument-hint: "<mod name>" <minecraft versions, comma-separated> <loaders, comma-separated>
---

# Creating a mod

Arguments: `$ARGUMENTS` (for instance `"Ruby Ores" 26.3 fabric,neoforge`).

This skill chains the commands of the `mod` CLI that create a mod: the
repository with its socle, one branch per Minecraft version, the build, the
GitHub repository, then its configuration. Every command runs without a
terminal, so it asks nothing: every value goes to `mod` as a flag.

Rules for the whole run:

- Before each step, tell the user in one or two sentences what it does and why.
- When a command fails, stop. Relay its error as written: it says what
  happened and what to do. Never work around it (no other flag, no file edited
  by hand, no step skipped), and never rerun a step with `--force` unless the
  user asks for it.
- Each command runs in a fresh shell: start the commands that work in the mod
  with `cd <dir> && `, and keep no value in a shell variable.
- On Windows, `./gradlew` is `.\gradlew.bat`.

## 1. Check the tools, before writing anything

1. `mod --version` prints the installed version. It must be 0.4.0 or later, the
   first release with every command and flag this skill uses. When `mod` is
   missing or older, stop and give the install command:

   ```sh
   cargo install --git https://github.com/payangar-studio/mc-cli --locked mc-mod
   ```

   or the release archives described at
   https://github.com/payangar-studio/mc-cli#install.
2. `gh auth status` must show an account signed in to github.com: the
   repository is created with `gh`, and `mod setup` uses its token. Otherwise,
   stop and ask the user to run `gh auth login` in their own terminal.

## 2. Gather every value, before running anything

From the arguments: the mod name, the Minecraft versions and the loaders
(`fabric`, `neoforge`, or both). Ask for whatever is missing, then for the
values the arguments do not give, in one message:

| Value | Flag | What to propose |
|---|---|---|
| Mod id | `--id` | Derived from the name: lowercase, every run of other characters turned into `_`, trimmed (`Ruby Ores` gives `ruby_ores`). Show it; 2 to 64 characters, a lowercase letter first. |
| Side | `--side` | `client`, `server`, `both-required` or `both-optional`. |
| License | `--license` | An SPDX id, such as `MIT`. |
| Java package | `--package` | `<package>.<id without _>`, `package` being under `[identity]` in the machine configuration: `config.toml` in the `minecraft` folder of the user's configuration directory (`~/.config/minecraft/config.toml` on Linux, `%APPDATA%\minecraft\config.toml` on Windows). Show the result; without that setting, ask for the package. |
| Repository and directory name | | Derived from the name: lowercase, words joined by `-` (`ruby-ores`). The directory is created in the current one and must not exist yet. |
| Vault URL | `--vault-url` | Asked of the user. They can also copy it from an existing mod of the studio, if there is one: `gh variable get INFISICAL_URL --repo payangar-studio/<mod>`. |
| Id of the CI's vault identity | `--identity-id` | Same, with `gh variable get INFISICAL_IDENTITY_ID --repo payangar-studio/<mod>`. |

Sort the Minecraft versions from newest to oldest. The newest is the one
`mod init` creates; each other one is ported from it.

Show the full list of values and wait for the user's go before step 3.

## 3. Create the mod on the newest version

`mod init` creates the repository: the socle, the Gradle build, the
entrypoints, the `design` branch, and the branch named after the version. It
commits nothing.

```sh
mod init <dir> --id <id> --name "<name>" --package <package> --side <side> --loaders <loaders> --license <license> --mc-version <newest>
```

Then build, which also proves the socle works on this machine, and commit:

```sh
cd <dir> && ./gradlew build
cd <dir> && git add -A && git commit -m "Create the mod"
```

## 4. Port to each other version

For each other version, from newest to oldest: `mod port` creates the branch
of that version from the newest one, with the versions the socle pins for it
and the shared library written for it. It refuses uncommitted changes, which is
why each branch is committed before the next port.

`mod port` leaves the mod's own files alone. With Fabric, the example client
gametest and its reference render depend on the version: take them from a mod
created on that version with the same values, in a temporary folder `<tmp>`.

```sh
cd <dir> && git switch <newest> && mod port <version>
mod init <tmp>/<version> --id <id> --name "<name>" --package <package> --side <side> --loaders <loaders> --license <license> --mc-version <version>
cp -r <tmp>/<version>/fabric/src/gametest <dir>/fabric/src/
cd <dir> && ./gradlew build
cd <dir> && git add -A && git commit -m "Port to Minecraft <version>"
```

A build that breaks after a port is code to fix for that version: stop, and
tell the user to fix it on that branch with the socle's `mod-port` skill, in
the mod's repository. Skip this step when there is a single version.

## 5. Create the GitHub repository and push

Ask the user to confirm the creation of `payangar-studio/<repository>`, and
whether it is public or private. Say what private costs on GitHub Free: no
ruleset protecting the release tags, and no design page, since a Pages site is
public whatever its repository.

```sh
cd <dir> && gh repo create payangar-studio/<repository> --<public|private> --source . --remote origin
```

Push the newest version first: an empty repository makes the first branch
pushed its default branch. Then each other version, then `design`.

```sh
cd <dir> && git push -u origin <newest>
cd <dir> && git push -u origin <version>
cd <dir> && git push -u origin design
```

## 6. Configure the repository

`mod setup` protects the release tags, sets the vault variables, writes
`CODEOWNERS`, makes the newest version the default branch and publishes the
design page with GitHub Pages. Run it on the newest version:

```sh
cd <dir> && git switch <newest> && mod setup --vault-url <vault url> --identity-id <identity id>
```

Relay its report. When it wrote `.github/CODEOWNERS`, commit it on the newest
version and on each other one, then push them:

```sh
cd <dir> && git add .github/CODEOWNERS && git commit -m "Add CODEOWNERS" && git push
cd <dir> && git switch <version> && git checkout <newest> -- .github/CODEOWNERS && git commit -m "Add CODEOWNERS" && git push
```

## 7. What comes next

Give the user the repository URL and, when the repository is public, the
design page `https://payangar-studio.github.io/<repository>/design/`. Then
point to the next step, which happens in the mod's repository: open a Claude
Code session in `<dir>`, where the socle's skills take over, starting with
`mod-feature-design` to design the first feature.
