---
name: release
description: Releases mc-cli, from the version bump to the published GitHub Release. Use when the user asks to release, cut or publish a new version of mc-cli, optionally naming it (`/release 0.13.0`).
---

# Release mc-cli

Asking for a release covers every step below, merge and tag included: run them to the end without asking again. Stop and report only when a step fails or there is nothing to release.

1. **Version.** Fetch `origin/main` and its tags, and list the commits since the latest `v*` tag. None: stop. Take the version the user named; otherwise, while the major is 0, raise the minor when a commit is a `feat` or breaking, the patch otherwise. Say the version and the commits it ships.
2. **Bump**, on a branch from `origin/main`: replace the previous version wherever it names this project (`git grep -F <previous>`: workspace version, `mc` plugin, README, socle workflow templates, reusable workflows), leaving dependency versions alone; then `cargo update --workspace`.
3. **Check** that the workflows and the plugin pin the new version: `cargo test -p mc-mod --test publish --test plugin` and `cargo test -p modpack --test publish_workflow`.
4. **Pull request** `chore: release <version>`, saying what the release brings. Squash-merge it once its CI is green.
5. **Tag.** Wait for the CI of the merge commit on `main` to be green, then tag that commit `v<version>` and push the tag. A tag push runs no CI, and the socle templates of the release call the workflows at this tag.
6. **Verify** that the `Release` workflow succeeded and that the release is published (not a draft), with a `.tar.gz` and a `.zip` of each binary and their `.sha256`. Report its URL.
