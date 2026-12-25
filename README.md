<div align="center">

# CleanCraft

**See what takes up space on your Mac, and clear it safely.** Open source, written from scratch in Rust.

[Features](#features) · [Command line](#command-line) · [Build from source](#build-from-source) · [Mechanics](MECHANICS.md)

</div>

<img src="docs/images/smart-care.png" alt="The Smart Care page: a large glass button, the sidebar and the round Scan button">
<img src="docs/images/cleanup-results.png" alt="The Cleanup page after a scan: six cards, one for each kind of file, with their sizes">

<img src="docs/images/protection.png" alt="The Protection page: what each browser remembers, with the number of entries and their size">
<img src="docs/images/cloud.png" alt="The Cloud page: the cloud drives of this Mac to choose from">
<img src="docs/images/similar-photos.png" alt="The My Clutter page: similar photos in groups, the one that stays above the others">
<img src="docs/images/disk-map.png" alt="The Disk Map: the folders of the home folder in a list and as bubbles">
<img src="docs/images/applications.png" alt="The Applications page after a scan: cards for apps, updates, leftovers and installers">
<img src="docs/images/performance.png" alt="The Performance page: maintenance tasks to choose from, and the kinds of things that start by themselves">

> **Early alpha.** Cleanup, Protection, Performance, Applications, My Clutter, the Disk Map and Cloud work, and Smart Care runs the safe part of them. Mail cleanup and browser care are in place but say "Soon"; see [MECHANICS.md](MECHANICS.md#modules).

## Features

- **One card for each kind.** Caches and logs, Xcode and developer leftovers, what AI tools leave behind, mail attachments, installers. Open a card to choose item by item.
- **No doubles.** Smart Care finds what you downloaded twice, and My Clutter looks through all your files. Every byte is compared, and one of each always stays.
- **Large, old and alike.** My Clutter lists files over 50 MB, downloads nobody touched for a month, and photos that look the same, with small pictures to choose by. It selects none of these for you.
- **The whole disk at a glance.** The Disk Map draws every folder as a bubble, as large as the room it takes. Open one to look inside, pick what you no longer need, and review it before it goes. What macOS and your apps need can't be picked.
- **Apps with everything they own.** Applications moves an app to the Trash together with its own files, shows which ones you haven't opened for six months, and finds what removed apps left. Newer versions are listed too; the app or the App Store installs them.
- **What starts by itself.** Performance lists the apps that open at login and the helpers in the background, with the memory they take, and stops those you choose. Small maintenance tasks are there too; when one needs the password, macOS asks for it, not CleanCraft.
- **Known malware, by Apple's own rules.** Protection compares programs with the malware rules that macOS brings along, so nothing is downloaded and nothing is sent. It also shows what your browsers remember, which apps may see your screen and files, and which of macOS's protections are off. Nothing but malware is selected for you.
- **Room in your cloud.** Cloud lists the large files in iCloud Drive, Google Drive, Dropbox and every other cloud that has a folder on your Mac, without signing in. Files that are also on your Mac can be left to the cloud, which frees the space here.
- **Fast.** Folders are read many files at a time with macOS's bulk call, on all cores.
- **Careful.** A scan only looks. Items go to the Trash. Whatever a running app has open is left alone, checked again right before cleaning, and anything you may want is marked "Check first".
- **Private.** No account, and nothing is reported anywhere. Two scans go online: Applications asks your apps' own update addresses and the App Store for newer versions, and Cloud has macOS ask your own cloud what is in folders you never opened on this Mac.

## Command line

```sh
cleancraft-cli scan          # list what can be cleaned
cleancraft-cli clutter       # list large files, copies, similar pictures and old downloads
cleancraft-cli apps          # apps with their files, and what removed apps left; `--updates` also looks for new versions
cleancraft-cli protect       # malware, browser data, app permissions; `--deep` looks in every folder
cleancraft-cli cloud         # large files in your cloud drives; `--ask` also looks into folders never opened here
cleancraft-cli startup       # maintenance tasks, login items and background items
cleancraft-cli map           # what takes up the space, folder by folder; `map /` for the whole disk
cleancraft-cli clean         # say what would move to the Trash
cleancraft-cli clean --yes   # move it
cleancraft-cli size ~/Movies
```

## Build from source

You need a Mac and [Rust](https://www.rust-lang.org/tools/install).

```sh
cargo run --release -p cleancraft
```

| Layer | Crate | Job |
|---|---|---|
| L0 | `core` | Cleanup rules and categories. No I/O. |
| L1 | `engine` | The disk walker, removal and the commands |
| L2 | `buton3d` | The look: glass buttons, icons, backdrops and page layouts, all drawn in code |
| L3 | `ui-egui` | Page texts, translations, and the link between pages and engine |
| Apps | `cleancraft`, `cleancraft-cli` | The window and the command line |

## License

MIT or Apache-2.0, at your option. CleanCraft is independent and not affiliated with MacPaw. Where the look comes from is written in [MECHANICS.md](MECHANICS.md#the-look).
