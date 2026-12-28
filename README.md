<div align="center">

<img src="docs/images/banner.png" alt="CleanCraft: see what takes up space on your Mac, and clear it safely. Open source, written from scratch in Rust. An engraved raccoon on violet, beside labels like 2.4 GB Library/Caches and 870 MB node_modules.">

<br>

[![Download](https://img.shields.io/github/v/release/ByEzel93/CleanCraft?label=download&color=b92bd6)](https://github.com/ByEzel93/CleanCraft/releases/latest)
[![Platform: macOS](https://img.shields.io/badge/platform-macOS-lightgrey?logo=apple)](#install)
[![Rust 1.95+](https://img.shields.io/badge/rust-1.95%2B-orange?logo=rust)](https://www.rust-lang.org)
[![Licence: MIT OR Apache-2.0](https://img.shields.io/badge/licence-MIT%20OR%20Apache--2.0-blue)](#license)
[![Status: early alpha](https://img.shields.io/badge/status-early%20alpha-8a4af0)](#project-status)

[Features](#features) · [Install](#install) · [Command line](#command-line) · [Build from source](#build-from-source) · [Mechanics](MECHANICS.md) · [Contributing](#contributing)

</div>

CleanCraft shows what takes up space on your Mac and clears what you don't need: caches and logs, what developer and AI tools leave behind, forgotten downloads, double files, and apps with everything they own. It also looks for malware, runs small maintenance tasks and keeps an eye on your Mac from the menu bar. It is a native app, free and open source.

<img src="docs/images/smart-care.png" alt="The Smart Care page: a large glass button, the sidebar and the round Scan button">

## Why CleanCraft

- **Careful.** A scan only looks. What you clean goes to the Trash, and one click puts a whole cleanup back. Only what already lies in the Trash, and a few things macOS can't move there, are deleted for good, and the question before says how much that is. Pictures from the Photos app go to its own Recently Deleted album.
- **Native and fast.** Written in Rust from scratch. Folders are read many files at a time with macOS's bulk call, on all cores.
- **Free, without limits.** No licence key, no trial, no account. The code is MIT or Apache-2.0.
- **Private.** Nothing about you or your files is reported anywhere. Only four things go online, and they are listed [below](#what-goes-online).

## Features

<table>
<tr>
<td width="25%" valign="top"><img src="docs/images/icons/clean.svg" width="44" alt=""><br><b>Clean up</b><br>Caches, logs, Xcode and package manager leftovers, AI tools, mail attachments, installers and the Trash.</td>
<td width="25%" valign="top"><img src="docs/images/icons/protect.svg" width="44" alt=""><br><b>Find malware</b><br>By the rules macOS brings along, so nothing is downloaded. Apps that somebody altered, browser traces and app permissions too.</td>
<td width="25%" valign="top"><img src="docs/images/icons/speed.svg" width="44" alt=""><br><b>Keep it quick</b><br>Maintenance tasks, login and background items, apps that keep your Mac busy, forgotten local servers and the ports they hold, and disk images that nobody closed.</td>
<td width="25%" valign="top"><img src="docs/images/icons/apps.svg" width="44" alt=""><br><b>Remove apps whole</b><br>An app goes with its files. See unused apps, what removed ones left, and new versions.</td>
</tr>
<tr>
<td width="25%" valign="top"><img src="docs/images/icons/clutter.svg" width="44" alt=""><br><b>Cut the clutter</b><br>Large and old files, old screenshots, similar pictures (in the Photos app too), and copies compared byte by byte. One of each stays.</td>
<td width="25%" valign="top"><img src="docs/images/icons/projects.svg" width="44" alt=""><br><b>Slim your projects</b><br>What npm, Cargo, Gradle and others can build again, and git worktrees that you or an AI tool forgot. Never what git keeps, or an open project.</td>
<td width="25%" valign="top"><img src="docs/images/icons/map.svg" width="44" alt=""><br><b>See the whole disk</b><br>Every folder is a bubble as large as the room it takes. See what grew since the last time. What macOS needs can't be picked.</td>
<td width="25%" valign="top"><img src="docs/images/icons/cloud.svg" width="44" alt=""><br><b>Make room in the cloud</b><br>iCloud Drive, Google Drive, Dropbox and others, without signing in. Leave copies to the cloud.</td>
</tr>
<tr>
<td width="25%" valign="top"><img src="docs/images/icons/browser.svg" width="44" alt=""><br><b>Tidy your tabs</b><br>Find old and double tabs in Safari, Chrome, Edge, Arc and others, and close them in one go.</td>
<td width="25%" valign="top"><img src="docs/images/icons/glance.svg" width="44" alt=""><br><b>Watch from the menu bar</b><br>What slows your Mac down, in one line. Processor, memory, disk, network and device batteries, and a speed test when you ask for it.</td>
<td width="25%" valign="top"><img src="docs/images/icons/terminal.svg" width="44" alt=""><br><b>Use the command line</b><br>Every scan also runs in the terminal, with the same rules as the app.</td>
<td width="25%" valign="top"><img src="docs/images/icons/private.svg" width="44" alt=""><br><b>Stay in charge</b><br>Open any folder in the list, pick item by item, and hide what you never want to see again.</td>
</tr>
</table>

<table>
<tr>
<td width="50%"><img src="docs/images/cleanup-results.png" alt="The Cleanup page after a scan: a card for each kind of file, with their sizes"></td>
<td width="50%"><img src="docs/images/manager.png" alt="The Cleanup Manager: kinds of junk on the left, and the caches of each app to choose from"></td>
</tr>
<tr>
<td align="center">One card for each kind of junk</td>
<td align="center">Every item, to choose one by one</td>
</tr>
<tr>
<td width="50%"><img src="docs/images/my-clutter.png" alt="The My Clutter page after a scan: cards for large files, downloads, screenshots, builds in projects and duplicates"></td>
<td width="50%"><img src="docs/images/disk-map.png" alt="The Disk Map: the folders of the home folder in a list and as bubbles, with their icons, and how full the disk is"></td>
</tr>
<tr>
<td align="center">Large files, screenshots, copies and builds</td>
<td align="center">The disk as a map, and what grew since last time</td>
</tr>
</table>

<details>
<summary><b>More pictures</b></summary>

<br>

<table>
<tr>
<td width="50%"><img src="docs/images/applications.png" alt="The Applications page after a scan: cards for apps, updates, leftovers and installers"></td>
<td width="50%"><img src="docs/images/performance.png" alt="The Performance page: the weekly maintenance, ready to run"></td>
</tr>
<tr>
<td align="center">Applications</td>
<td align="center">Performance</td>
</tr>
<tr>
<td width="50%"><img src="docs/images/protection.png" alt="The Protection page after a scan that found nothing: Your Mac is safe"></td>
<td width="50%"><img src="docs/images/cloud.png" alt="The Cloud page: the cloud drives of this Mac to choose from"></td>
</tr>
<tr>
<td align="center">Protection</td>
<td align="center">Cloud</td>
</tr>
</table>

</details>

<details>
<summary><b>How CleanCraft keeps your files safe</b></summary>

<br>

- Whatever an app has open is left alone, and that is checked again right before cleaning.
- Something that changed or was replaced after the scan stays where it is.
- Anything you may want is marked "Check first" and isn't selected for you.
- An extra copy goes only if the other one is still there and still the same.
- When something needs the password, macOS asks for it, not CleanCraft.

[MECHANICS.md](MECHANICS.md) describes every rule.

</details>

### What goes online

- **Applications** and Smart Care ask your apps' own update addresses and the App Store for newer versions. A new version is loaded only when you choose to update.
- **Cloud** has macOS ask your own cloud what is in folders you never opened on this Mac.
- **The speed test** in the menu bar runs macOS's own test, and only when you start it.
- **New versions of CleanCraft.** Once a day it asks GitHub which one is the newest. You can turn that off in the settings.

## Install

1. Get the disk image from the [latest release](https://github.com/ByEzel93/CleanCraft/releases/latest). It runs on Macs with Apple silicon and with Intel, from macOS 14 on.
2. Open it and drag CleanCraft onto Applications.
3. Open CleanCraft. Apple hasn't checked the app (that needs a paid developer account), so macOS blocks it the first time. Go to **System Settings › Privacy & Security**, scroll down and choose **Open Anyway**. You do this once.

From version 0.0.3 on CleanCraft updates itself: a dot on the bell says that a new version is there, and one click installs it. Nothing is installed without that click. Versions 0.0.1 and 0.0.2 can't do this yet, so please replace them by hand.

For the best results also turn CleanCraft on under **Privacy & Security › Full Disk Access**: macOS hides the Trash, Mail and some other folders without it.

The release also has the command-line tool as a zip, and `SHA256SUMS.txt` to check what you downloaded.

## Command line

```sh
cleancraft-cli scan          # list what can be cleaned
cleancraft-cli clutter       # large files, copies, similar pictures, screenshots, old downloads, builds in projects and git worktrees
cleancraft-cli apps          # apps with their files, and what removed ones left; --updates also looks for new versions
cleancraft-cli protect       # malware, browser data, app permissions; --deep looks in every folder
cleancraft-cli startup       # maintenance tasks, login items, background items, open disk images and local servers
cleancraft-cli cloud         # large files in your cloud drives; --ask also looks into folders never opened here
cleancraft-cli map ~/Movies  # what takes up the space, folder by folder; `map /` for the whole disk
```

These only look. Cleaning is a step of its own:

```sh
cleancraft-cli clean                      # say what would move to the Trash
cleancraft-cli clean --yes                # move it
cleancraft-cli clean --empty-trash --yes  # and delete for good what already lies in the Trash
cleancraft-cli put-back                   # say what the last cleanup would get back; --yes does it
```

`scan`, `clutter`, `apps` and `history` also write JSON for other programs with `--json`. `cleancraft-cli --help` lists
everything.

## Build from source

You need a Mac and [Rust](https://www.rust-lang.org/tools/install); the version the project uses is installed for you.

```sh
git clone https://github.com/ByEzel93/CleanCraft
cd CleanCraft
cargo build --release -p cleancraft
scripts/macos-bundle.sh release
open target/release/CleanCraft.app
```

`cargo run --release -p cleancraft` starts it without the bundle; notifications, starting at login and browser care need the app.

<details>
<summary><b>Full Disk Access, and keeping it after a new build</b></summary>

<br>

macOS hides some folders, the Trash and Mail among them, until you turn CleanCraft on under System Settings › Privacy & Security › Full Disk Access. Without it the results say how many folders stayed unseen.

macOS remembers this for the signature of the app. If Xcode made you a free "Apple Development" certificate (Xcode › Settings › Apple Accounts, any Apple ID will do), `macos-bundle.sh` signs with it, and the right stays after each new build. Without a certificate you have to turn it on again.

</details>

<details>
<summary><b>How the code is laid out</b></summary>

<br>

| Layer | Crate | Job |
|---|---|---|
| L0 | `core` | Cleanup rules and categories. No I/O. |
| L1 | `engine` | The disk walker, the scans, removal and the commands. |
| L2 | `buton3d` | The look: glass buttons, icons, backdrops and page layouts, all drawn in code. Knows nothing about cleaning. |
| L3 | `ui-egui` | Page texts, translations (English is the key), and the link between pages and engine. |
| Apps | `cleancraft`, `cleancraft-cli` | The window with the menu bar item, and the command line. |

</details>

The rules are our own, written from documented locations and from studying how CleanMyMac behaves, its installed files included. That program's code, assets, wording and malware data are not copied; [MECHANICS.md](MECHANICS.md) lists what was learned and where CleanCraft does something else. CleanCraft follows the conventions of the [Crafting Apps](https://github.com/storytold/photocraft#the-crafting-apps), as an independent community project: please report problems [here](https://github.com/ByEzel93/CleanCraft/issues), not to the ArtCraft team.

## Project status

CleanCraft is in early alpha. Every page in the sidebar works. Cleaning up a mailbox is still being built and says "Soon". The app speaks English and Turkish. Start with something small, and look at what is selected before you clean.

## Contributing

Bug reports, ideas and pull requests are welcome. Start with [AGENTS.md](AGENTS.md); [MECHANICS.md](MECHANICS.md) covers the rules and where they came from. These checks have to pass:

```sh
cargo fmt-check
cargo lint
cargo test --workspace
```

## License

CleanCraft is dual-licensed under the [MIT License](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option (`SPDX-License-Identifier: MIT OR Apache-2.0`). Unless you explicitly state otherwise, any contribution you intentionally submit for inclusion in CleanCraft, as defined in the Apache-2.0 licence, is dual licensed as above, without any additional terms or conditions.

The bundled Roboto fonts keep their own licence (Apache-2.0); see [ATTRIBUTION.md](ATTRIBUTION.md), which lists every asset and where it came from.

<sub>CleanMyMac is a trademark of MacPaw. CleanCraft is an independent, open-source project and is not affiliated with, sponsored by or endorsed by MacPaw; the name is used only to say what CleanCraft is an alternative to.</sub>
