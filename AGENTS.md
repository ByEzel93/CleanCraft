# Rules for working on CleanCraft

CleanCraft follows the conventions of the Craft apps (see CrawlCraft's `AGENTS.md`). What matters most here:

- Pure Rust. Layers: `crates/core` (rules, no I/O) → `crates/engine` (scanning, removal, commands) →
  `crates/ui-egui` (panels) → `apps/cleancraft` and `apps/cleancraft-cli`. `crates/buton3d` draws the design and knows
  nothing about cleaning; only `ui-egui` uses it.
- Panels change state only through `Session::dispatch`.
- What differs between macOS, Windows and Linux lies in `crates/engine/src/sys/`, in a module's own `mac.rs`, `windows.rs`,
  `linux.rs` or `none.rs`, and in `apps/cleancraft/src/{mac/,plain.rs}`. Everything else is shared and compiles on all three.
- Only `crates/engine/src/remove.rs` (with `remove/`) may remove files, and only to the Trash. Deleted for good are only what already lies
  in the Trash, simulator systems, purgeable space and local copies of cloud files; the question before has to say so.
  Pictures in the Photos app go to its own "Recently Deleted". Never test removal on a real home folder or library.
- Interface text goes through `tr()` with English as the key; Turkish is in `crates/ui-egui/assets/i18n/tr.tsv`.
- Fonts and window sizes come from `crates/ui-egui/src/theme.rs`, colours from `buton3d::Theme`. The design has one look, no light mode.
- A module that doesn't work yet is marked "soon" and offers nothing to press.

Checks: `cargo fmt-check`, `cargo lint`, `cargo test --workspace`. To see the window without taking focus:
`cleancraft --home <demo folder> --screenshot shot.png [--part 1-10] [--start-page | --list-page [card]] [--pointer x y] [--lang tr]`,
`--settings [1-7]` for a tab of the settings, or `--about` for the About window.

Way of working: open an issue, make the change on a branch, open a pull request that says `Closes #<issue>`, and merge it once
GitHub's checks (`.github/workflows/ci.yml`, on macOS, Windows and Linux) are green. They keep a picture of the window on
Windows and Linux. A release is never made there.

A release: raise the version in `Cargo.toml`, `crates/buton3d/Cargo.toml` and `Info.plist`, merge, then run `scripts/release.sh`
and give its files to `gh release create` with the tag `v<version>`. Installed copies look for that tag, for
`CleanCraft-<version>-macos-universal.dmg` and for our signature. The key is in `~/.cleancraft-release` (made by
`scripts/signing-key.sh`), never in the repository. Don't make a new one: installed copies only trust the one in
`crates/engine/assets/signer.txt`. Never sign a release with somebody's Apple certificate. GitHub may
name the version before for a minute after publishing.
