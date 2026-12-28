# What CleanCraft does, and where the ideas came from

CleanCraft is an independent app. To learn which jobs a Mac maintenance app is expected to do, we studied
CleanMyMac 5.8.0 (the official, notarized package, SHA-256 `30917b69…e0e54d`): its framework list, type names,
linked system frameworks and entitlements, read with REA `inspect-macho` and `nm` on 2026-12-24. On that day and the
next its cleanup and clutter modules were read as pseudo-code with REA and Ghidra, to learn what they look for and what
they select without asking; see [Cleanup rules](#cleanup-rules), [My Clutter](#my-clutter), [Disk Map](#disk-map), [Applications](#applications), [Performance](#performance), [Protection](#protection) and [Cloud](#cloud). None of its code, picture files or malware data is used
here, and neither is the list of exceptions it downloads. The look is a different matter:

## The look

The pages, icons and buttons in `crates/buton3d` come from the project owner's own design. The notes that
came with it say that its measurements, colours, timings and the order of its pages were read from
CleanMyMac 5, from pictures of the running program and from its code. The shapes and icons were then drawn again in
Rust; no picture or file was copied. The result still looks close to CleanMyMac, which matters before a public
release: the layout, colours and page names should first be made more CleanCraft's own.

Changes made while moving the design into the app:

- The round button hangs over the middle of the window's lower edge, in a clear window of its own that is attached to
  the main one, as in the design. macOS traces a shadow and a thin line around everything drawn in a window; the
  button's window has neither. Pictures taken with `--screenshot` show one window, so there the button hangs into a
  clear 40-point band.
- Pages without a working module show a "Soon" button. The design fills them with sample data.
- The backdrop moves at 30 frames a second while the window is in front and stops when it is not.
- A row can show a small picture in place of its icon, and rows that belong together stay together. My Clutter needs
  both: nobody can choose between two photos by their names.
- Smart Care's cards, the results of the other pages and the manager follow CleanMyMac's order and measures. On results
  the sidebar shrinks to its icons. Large and small cards say what was found; one with nothing selected only offers
  "Review". Up to five cards stand in two rows, more in three. The light of the backdrop belongs to the large picture and
  goes out behind the cards. The manager is a white sheet beside the icons, with areas, kinds and rows. It is the only light place.
  The icons of the kinds are drawn by `buton3d::object` in the page's own colours. Rows show the icon of the app a cache
  or log belongs to, and its name instead of `com.maker.app`. macOS draws those icons (`crates/engine/src/icons.rs`), a
  few with each frame. AI tools keep their files in hidden folders that no app goes by, so `icons.rs` knows them by name;
  one whose app isn't installed wears the Terminal's icon. Their card, and that of altered apps, shows up to three such
  icons in place of drawn ones.
- Every page has its own scan. Smart Care's fills no other page, as in CleanMyMac. What both show follows the same rules,
  so the amounts agree: the Cleanup page writes all it found in large letters and the selected part below, Smart Care's
  card only the selected part, as in CleanMyMac.
- Smart Care scans one card after the other, as CleanMyMac does. The card at work grows, shows its object, what is looked
  at, and its title; the finished ones say what they found, the others wait. Each part has the whole Mac to itself, so
  this takes no longer than all at once. Quick parts stay large for 0.7 seconds. The same happens while it works.
- When apps are open whose files are about to go, the question before a cleanup lists them, with "Quit" for each and for
  all, as in CleanMyMac. CleanCraft only asks them to quit and never forces one: there may be unsaved work.
  Apps that are only in the menu bar are listed when they are to be updated or removed themselves.
- For an update only the app itself has to be closed. What it keeps running in the background goes on with the old
  version until it starts anew, as with the updaters that apps bring along. An app that was quit from the question opens
  again after its update, behind the others, also when the update failed.
- An app whose signature names nobody is never updated by CleanCraft, because nobody could tell that the new version is
  from the same maker. An app that somebody changed on this Mac is like that too. It isn't hidden: it is listed with those
  that update themselves, and a note beside it says why, as with apps that this account may not replace. Labels of Finder that a maker left on the files of
  a new version are taken off before the check: no signature covers them, and the strict check refuses them.
- A card of Smart Care counts what was really done. What didn't work is said beside it, also when nothing did.
- The menus beside the Apple logo are our own (`apps/cleancraft/src/bar.rs`, words in `crates/ui-egui/src/menu.rs`): in the
  language of the page, with the settings, "Check for Updates…" and a key for every page. Turkish uses the words of
  Apple's own apps. They are gone while the screen is wiped, so that a cloth on the keys can't quit CleanCraft.
- "About CleanCraft" and "Check for Updates…" open the same small window. It is white like the ones of macOS, and the icon
  is its only colour. It says what is known about a newer version and can install it; the settings say the same.
- A folder in the manager opens in place, so a part of it can be picked. Closing it puts it back as one row, unless a part
  is gone already.
- "Select" offers the oldest, newest, smallest and largest of each set of copies or similar pictures: that one stays, the
  rest is picked. "Get Info" opens Finder's window.
- Without Full Disk Access the results say themselves that folders stayed unseen, with a button to System Settings.

## Modules

| # | Module | Jobs seen in this kind of app | Needs from macOS | State |
|---|---|---|---|---|
| 1 | Cleanup | caches, logs, developer and AI leftovers, installer images, mail attachments, old device backups, damaged settings, orphaned launch agents | Full Disk Access for some folders | working |
| 2 | Disk map | folder sizes as a tree, removing what was picked in it | the module 1 walker | working; system folders are only shown |
| 3 | Apps | uninstall with leftovers, updates | App Management; code signatures, Spotlight | working |
| 4 | My files | large and old files, duplicates, similar pictures, old downloads | `sips`, Spotlight, PhotoKit | working, the pictures in the Photos app included |
| 5 | Startup | login and background items, maintenance tasks | an administrator's password for some tasks | working; items that apps start from inside themselves are only listed |
| 6 | Safety | malware scan, browser traces, app permissions, recent items, protections that are off | Full Disk Access for some lists | working; new files are compared as they arrive, but nothing is stopped from opening, macOS does that itself |
| 7 | Cloud drives | large files in cloud drives, copies that also take room on the Mac | the cloud's app, or iCloud | working; clouds without an app on this Mac are not reached |
| 8 | Menu bar | processor, memory, disk and what it says about its own health, battery, network, connected devices and disks, a test of the connection's speed | IOKit, `system_profiler`, `networkQuality` | working; the speed test runs only when somebody asks for it |
| 9 | Smart Care | runs the others in one go | modules 1 and 3 to 6 | runs Cleanup, clears extra copies in Downloads and old settings of removed apps, and offers app updates and the weekly maintenance |
| 10 | Mail and browser tools | newsletters, old mail, open tabs | mail accounts, browser access | page only |

Left out: a chat assistant, accounts and licence keys.

## Cleanup rules

`crates/core/src/rules.rs` is the whole list and `crates/engine/src/judge.rs` holds the checks. Both were written for
CleanCraft, and every folder was looked up on a real Mac first. CleanMyMac 5.8.0 was the measure for what belongs in
such a list. This is what reading it showed (nothing was run, so these are conclusions from its code), and what
CleanCraft does:

| Kind | CleanMyMac | CleanCraft |
|---|---|---|
| App caches | `Library/Caches`, sandboxed apps, the per-person cache in `/var/folders`; all selected | the same places, selected too; not those of Apple that hold more than copies (iCloud, HomeKit, cards, sign-ins). While an app runs, what it has open and the folder itself stay |
| Electron apps | the `Cache` folder of each installed one | all caches of any Chromium data folder in Application Support |
| Logs | files with one link only | the same places in the home folder |
| Settings files | selected when macOS can't read them | shown, "Check first"; our reader and `plutil` must both fail |
| iPhone backups | selects all but the newest of each device, and folders without a device name | shows only those with a newer, finished one, "Check first" |
| Xcode | selects DerivedData except the two shared caches, and simulators without a system | the same DerivedData; the simulators are "Check first". The systems they run are listed, never selected, and deleted for good with `simctl runtime delete` as in CleanMyMac; while a simulator is open they are locked. The compiler's module cache in the per-person cache is selected |
| Developer tools | Homebrew, npm, pip, Go and others | the same selected ones; Bun, Cargo's sources, Gradle's old versions, VS Code's downloads, the extensions it wrote off itself (`.obsolete`), old Homebrew versions, what `npx`, Maven, NuGet, Conda, Selenium and others fetched, and the saved memory of Android's emulators are listed too, never selected |
| Homes of deleted users | disk images in `/Users/Deleted Users`, never selected | the same |
| AI tools | caches, logs and old versions; left out of Smart Care | the same, listed everywhere and selected nowhere, but `~/.gemini/tmp` and Claude's statistics are not touched: they hold chats and history |
| Local models | never selected | never selected |
| Old versions of apps | – | engines a browser keeps after an update, going by its own `Current` link, and JetBrains settings with a newer version of the same tool beside them; never selected. An idea from Mole |
| Unfinished downloads | – | what browsers and download tools left half done (`.crdownload`, `.part` and others) and nobody touched for a week; never selected. An idea from Mole |
| Mail attachments | selected when never changed after they were saved | the same |
| Installers | `.dmg` and packages in Downloads and on the Desktop | the same, never selected; mounted images count as in use |
| Copies in Downloads | see [Extra copies](#extra-copies) | only whole things lying directly in Downloads go; the equal one may lie in a folder there |
| Trash | selects all of it, on this Mac, on connected disks and in cloud folders, and deletes it for good | the same for this Mac and connected disks; the question before says how much is gone for good. What is in use stays |
| Removal | deletes at once | moves to the Trash |

Not taken over:

- Document versions and other people's leftover home folders need administrator rights, and CleanCraft has no privileged
  helper. System caches and logs are selected as in CleanMyMac, so macOS asks for the password before they
  go. It asks once for a whole run: the tasks that need it join the files that do.
- The Trash of a cloud: emptying it takes the files from all devices, and frees next to nothing on this Mac.
- The Trash of network disks. The list of disks comes from what macOS already knows (`getfsstat`), so one that is gone
  can't hold up a scan.
- From Mole: old Rust toolchains (a project may ask for exactly that one), Docker's data and Cursor's snapshots (they can't
  be fetched again), and packing the databases of Safari and Messages (they hold what people wrote and visited).
- A film of the wallpaper is only listed when macOS's own settings name another one. Often they just say "default", and
  then nobody can tell.
- Media that WeChat, QQ, Youku and Telegram keep: it could not be checked on a real installation.

## Extra copies

Smart Care's card for My Clutter; the page itself looks further. CleanMyMac looks through all of Downloads for files of at least 100 KB, compares a
hash of their content and selects every equal one but the first. It keeps the one with the lower copy number, then the
newer one, and skips source code, libraries and folders such as `node_modules`. A trial of that rule, rebuilt from the
skips found in its code, on a real Downloads folder with unpacked projects in it came to about 118 files in 14 folders
and none in Downloads itself. Most were help pages, but also the `ca-bundle.crt` of two web sites and the database files
of installers: each project needs its own. (The list of exceptions it downloads may take out some of these.)

`crates/engine/src/twins.rs` therefore only ever removes what lies directly in Downloads. A file there is extra too when a
folder in Downloads holds the same one; that one always stays, and so do equal files that both lie in folders.

- A file is a copy when every byte is equal. No hash stands in for that. Copies come selected.
- A folder is a copy only as a whole, with the same names and the same content at every depth. Folders are "Check first".
- What stays: the one in use, else the lowest copy number ("a.pdf" before "a (1).pdf"), else the newest.
- Copies are cleaned last and compared once more right before the move. If the other one is gone or was changed by then,
  the copy stays.

A copy made in Finder shares its room with the original until one of them is changed. Clearing it frees nothing, so it
is not listed, here or in My Clutter.

CleanMyMac can also show files over 50 MB on this card, behind a switch that is probably set from its servers. Here they
are only on the page.

## My Clutter

The page looks through the home folder, Downloads or Pictures. `crates/core/src/clutter.rs` holds the limits and lists,
`crates/engine/src/clutter.rs` the search, `twins.rs` and `photos.rs` the comparing. What reading CleanMyMac showed (again
nothing was run), and what CleanCraft does:

| Kind | CleanMyMac | CleanCraft |
|---|---|---|
| Large files | from 52.4 MB; "old" goes by the date of last reading | from 50 MB on the disk; shows the last sign of use |
| Copies | from 100 KB; selects all but one, wherever they are | from 100 KB, byte by byte; selects only copies lying loose in Downloads |
| Similar pictures | a private picture hash of macOS, at most 15 bits apart; selects all but the best | its own comparison, see below; selects nothing |
| Best picture | sharpness, dynamic range and size, weighed within the group | most points, then an iPhone's original before a converted one, then the longest file |
| Builds in projects | – | what `npm`, `cargo`, Gradle and others built and can build again (`crates/core/src/projects.rs`). The project's own file must lie beside it, git must keep nothing in it, and an open project is locked; never selected. The idea is from [Mole](https://github.com/tw93/mole), the rules are our own |
| Git worktrees | – | second working copies that people and AI tools made with `git worktree` and forgot (`crates/engine/src/worktrees.rs`), in the list of project builds. They are found through their repository, wherever they lie. Listed only when nobody touched one for a week, nothing in it is changed or new, its last commit is on a branch, and nothing is half done or locked; never selected. An idea from Mole |
| Screenshots | – | pictures and films of the screen from 100 KB on, by the note macOS leaves at them or by the names that macOS and other tools give them; those in the Photos app too. "Smart" picks those older than 30 days; never selected by themselves |
| Downloads | the download lists of Safari, Chrome and Slack; those of Slack are selected after 30 days | what lies in Downloads and shows no sign of use for 30 days; selects nothing. Browser histories are not read |

Decisions behind this:

- **Last sign of use.** macOS notes when a file is read only once after each change, and Spotlight, previews and backups
  count as readers. On the test Mac 530 of 1,056 old downloads looked freshly read. The date is therefore not used.
  What counts is the latest of made, changed, put in its folder, and opened from Finder (Spotlight's note). Programs
  that open a file by themselves leave no such note, so the page never says that a file was not opened.
- **Projects.** A folder with a `package.json`, `.git`, `index.php`, a database's files, a Windows program and so on is a
  project; so are the folders where Music, TV, GarageBand and CapCut keep their files. Equal and similar files in there
  are never offered. They still count as the one that stays: a picture in Downloads that a web site also has is an
  extra copy. Large files in projects are listed, because a forgotten log can be the biggest file of all.
- **Worktrees.** Git itself is asked, with settings that keep it from writing or from running what a repository set up. It is
  asked once more right before the move. Files that git was told to overlook, like `.env`, are named in the row, because
  they are nowhere else. The branch and its commits stay in the repository, and putting the folder back makes it work again.
- **Screenshots** that are a copy or look like another picture stay in those lists. One in a folder that was downloaded
  belongs to that folder.
- **Not looked at:** hidden files, `~/Library`, apps and the libraries of other apps, `node_modules`, folders marked with
  `CACHEDIR.TAG`, virtual environments, other disks, and files that are only in the cloud.
- **Each file is listed once.** A folder in Downloads is listed as a whole unless a copy or a similar picture in it is
  listed by itself.
- **Similar pictures.** `sips` makes a 96-point upright version of each picture in a temporary folder that is deleted
  afterwards. Two are similar when their brightness steps, a 24 by 24 field image and their colours all agree. Photos may
  also be moved by up to a twentieth, as the hand does between two shots; screenshots may not. Each is compared with the
  one that stays, so a chain of small changes can't join different pictures. The limits were set with 374 real pictures:
  different screenshots of one page reached a match of 0.92, the same thing began at 0.95. A picture from before and one
  from after a retouch still count as similar, which is why nothing is selected.
- **Pictures in the Photos app** (`crates/engine/src/album.rs`) are compared with each other and with the files, as in
  CleanMyMac. macOS asks the person during the first scan. Only the small previews on this Mac are read: nothing is
  downloaded from iCloud, and hidden pictures and the rest of a burst are left out. A picture with a heart is never
  offered. Of equally good ones the one in Photos stays. "Those Photos has too" selects only files. They are looked at
  when the home folder or Pictures is searched, and only by the app: the command line has no name macOS could ask for.
- **The one that stays** is shown above the others and can't be ticked. It is checked again right before the move.

A scan does not note its own reading of files, except that `sips` leaves the date of reading on pictures.

## Disk Map

`crates/core/src/map.rs` says what may be picked and `crates/engine/src/map.rs` measures. What reading CleanMyMac's Space
Lens showed (nothing was run), and what CleanCraft does:

| | CleanMyMac | CleanCraft |
|---|---|---|
| Not measured | `/Volumes`, `/private/var/vm`, `/home`, `/net`, mounted disks | the same |
| Size | the room taken on the disk | the same; what several files share counts once |
| Stays | what macOS protects, what its own two lists of rules protect, what is only in the cloud | everything outside the home folder; in it the main folders, keys and settings, photo, music and film libraries, most of `~/Library`; also what is locked, only in the cloud, or could not be looked at |
| A picked folder with something in it that stays | is taken apart, the rest goes | can't be picked as a whole; what is in it can |
| Everything else on the disk | removed with a helper that has administrator rights | only shown |
| Removal | not settled: the module contains both moving to the Trash and deleting | moves to the Trash |

Decisions behind this:

- **Clones.** On APFS, copies can share their room. Browsers keep such copies of themselves in `/private/var/folders`:
  on the test Mac these add up to 1.9 TB on a disk of 1 TB. macOS gives clones a common number, so the walker counts
  them once. This holds for all pages. Files that share only a part of their room still count in full.
- **`~/Library`** can be opened, but only this may go: what apps and tools keep in Application Support, Caches and Logs,
  device backups one by one, what is in the folders of Developer, and the Android and pnpm folders. Nothing with
  Apple's name on it may go, and neither may the simulators, which belong to Xcode.
- **Other disks** can be chosen as a folder. Everything on them may go, except hidden things, Time Machine's backups and
  whole disks that hold a macOS.
- **Small things.** Everything under 1 MB is added up as "Smaller items", or the map of a full disk would hold millions
  of entries. If a folder holds little in all, the limit sinks with it. Small things can't be picked one by one, but
  they go with their folder.
- **Hidden space** on the map of the main disk is what macOS counts as used and the walk did not find: snapshots, swap
  files, and folders that only administrators can look into.
- **What grew** (`crates/engine/src/growth.rs`). CleanMyMac has nothing like it. After each finished map the sizes of the larger
  things are remembered in `~/Library/Application Support/CleanCraft/sizes`, two looks for each place, at least a day apart.
  The next map says what takes at least 100 MB more than then. Of a folder and what is in it only one is named: the
  innermost that explains 70% of the growth.
- **Before the move** each thing must still be the one that was measured, and nothing in it may be open.

## Applications

The rules are in `crates/core/src/apps.rs`, the scan in `crates/engine/src/apps.rs` and the updates in
`crates/engine/src/updates.rs`. Again, what is said about CleanMyMac is concluded from its code:

| | CleanMyMac | CleanCraft |
|---|---|---|
| Files of an app | names that contain its bundle id, then names with all words of the app's name, then what a downloaded list says | the same bundle id or a part of it, the groups in its signature, its whole name; a short list of folders named after a maker, such as `Google/Chrome` |
| Two apps that claim one file | the code signature decides | nobody gets it, and two apps with one id keep all their files |
| Unused | not opened for six months | the same; without a date from Spotlight, the last time the app wrote a file counts. Open apps and those without a window are never unused |
| Left behind | bundle ids in `Preferences` and `Containers` without an app | the same; settings alone don't count while the maker still has an app here, because updaters write some too |
| Selected | not settled | apps never; what is left only when it is settings and caches, untouched for 30 days, from a maker with no other app here |
| Updates | Sparkle, the App Store and a service of its own; installs many itself | Sparkle, electron-builder and the App Store; opens the app or the App Store, which do the rest |

- **One row, one app.** The row's size counts the app and its files, and resting the pointer on it lists them. The app
  goes first; if it can't, its files stay too. What an earlier app left is moved piece by piece.
- **What stays.** Files in `/Library` that belong to an app need an administrator, so they are only listed. Apps that an
  administrator installed can't be picked; Finder asks for the password. Of Apple's own apps only the app itself goes.
- **Homebrew.** It notes each app it installed in `Caskroom`. As long as the note is there, the next upgrade brings a
  removed app back. So the note goes with the app, and the note of an app that is gone is listed as left behind. It
  stays when only the app's files go, when the cask has another app, and when one of its commands is linked in `bin`.
- **App Management.** macOS asks once whether CleanCraft may remove other apps. If it was refused, the bell leads to
  the setting.
- **Going online.** A scan of this page does, and one of Smart Care, unless it leaves the apps out in the settings. The
  command line only does with `--updates`. In Smart Care the card with updates isn't ticked: new versions can be large,
  and their apps may be open. Each app's own update address is asked with `curl`, over https and without cookies. Apple
  is asked about all apps from the App Store in one question, which holds their bundle ids and the country of the App
  Store.
- **CleanCraft itself.** Once a day it asks GitHub's `releases/latest` which version is the newest, and again when
  somebody clicks "Look Now". A new version is only loaded after a click, from the release's own address. It takes the
  place of the running app only if it is signed with our own certificate (`crates/engine/assets/signer.txt`), has our
  bundle id, is the version that was offered, and is newer than the one in place. Both apps trade places in one step and
  the old one goes to the Trash; then CleanCraft ends and the new one opens, but not while a scan or a cleanup runs.
  Copies that weren't signed with that certificate ask nobody and are never replaced.
- **Which version counts.** The newest one that runs on this macOS and is not a beta.

Not taken over: matching by words of a name (`Notes` would find the notes of every app), the downloaded list, resetting
an app, and browser and system extensions.

## Performance

The rules are in `crates/core/src/startup.rs`, the work in `crates/engine/src/startup.rs`, and the list of apps that open
at login in `crates/engine/src/lists.rs`. What is said about CleanMyMac is concluded from its code:

| | CleanMyMac | CleanCraft |
|---|---|---|
| Web addresses (DNS) | empties the cache, also in Smart Care | the same: selected in Smart Care every time, on the Performance page after a day |
| Mail | packs the index of Mail | the same with macOS's `sqlite3`, only from 20 MB on and while Mail is closed |
| Search index, home folder's rights | part of the weekly set | there, but never ticked: they are for when something is wrong. A new index takes hours, and macOS forgets when apps were last opened |
| Memory | only on Intel Macs | there, and suggested only while memory is short: macOS fills free memory on purpose |
| Periodic scripts | only before macOS 14 | left out: macOS no longer has them |
| Purgeable space | asks macOS to give it up, also in Smart Care | the same, through the same documented function (`CSDiskSpaceStartRecovery`), but in the mode that leaves out whatever macOS would have to ask about. macOS picks what goes, and nothing of it passes through the Trash; the question before says so |
| Time Machine snapshots | thins them | left out: they are backups and can't be put back |
| Login items | takes them off the list | the same |
| Background items | removes the file, with a helper that runs as administrator for those of the whole Mac | moves the file to the Trash; for what starts for everyone macOS asks for the password. What starts from inside an app is listed, with a button to System Settings |
| Open disk images | – | lists installers that are still open and ejects them, never by force; the file stays. An idea from Mole |
| Previews of files, the "Open With" menu | – | throws away Finder's small pictures (`qlmanage -r`), and reads the installed apps in again (`lsregister`). Neither needs a password, and neither is ever ticked: they are for when something is wrong. Ideas from Mole |
| Busy apps | – | open apps that take half a processor core or a tenth of the memory (`crates/engine/src/busy.rs`). They are asked to quit as with ⌘Q, never forced |
| Local servers | – | development servers and databases of this person that wait at a port (`crates/core/src/servers.rs`, `crates/engine/src/servers.rs`), with the port, the project, for how long, and whether their terminal is closed. An idea from Mole |
| Selected | none of the login and background items | the same; no busy app and no server either |

- **Not taken over from Mole:** checking the startup disk. Mole itself switched it off, because `diskutil verifyVolume` can
  freeze a Mac whose disk has faults; Disk Utility does it with a warning. Thinning Time Machine's snapshots and resetting
  the network aren't here either.
- **Local servers.** They are found by what listens, not by a list of ports. Left out is what macOS keeps running, what runs
  from inside an app, and what lies in hidden folders or the library. One is asked to end with SIGTERM, as at a shutdown,
  so a database can write down what it holds; it is never forced. Before that it must still be the same process.
- **The password.** CleanCraft installs no helper. When a task needs an administrator, one script runs all of them and
  macOS asks once, in its own window; the password never reaches CleanCraft. Whoever cancels gets the other tasks done.
- **What stopping means.** The app itself stays. A login item is only taken off macOS's list. The file of a background item
  goes to the Trash and what it started is ended, so putting the file back and logging in again undoes it.
- **Names.** An item is called after the app it runs, or after the only installed app of its maker, or by its own label.
  Agents whose program is gone are on the Cleanup page.
- **What is remembered.** When a task ran, in `~/Library/Application Support/CleanCraft/maintenance.tsv`.

## Protection

What it knows is in `crates/core/src/protection.rs`. The work is in `crates/engine/src/`: `threats.rs`, `browsers.rs`,
`rights.rs`, `lists.rs` and `protection.rs`. What is said about CleanMyMac is concluded from its code and its texts:

| | CleanMyMac | CleanCraft |
|---|---|---|
| Malware rules | its own (Moonlock), downloaded | the ones macOS brings and updates itself: `XProtect.yara`, run by [boreal](https://crates.io/crates/boreal), a YARA engine in Rust |
| Where it looks | three levels, from the likely places to everything | three as well: what runs or starts by itself, also Downloads, the Desktop and all apps, or every folder |
| Mail attachments, connected disks | options | options; attachments are on, disks are off |
| Files from clouds | can be left out | can be left out |
| Archives and disk images | options; images are mounted | options, both on; images are mounted for a moment, without a window |
| Browser data | deletes entries from the browsers' databases | moves whole files to the Trash, only while the browser is closed |
| Saved passwords, autofill | can be deleted | never touched, and neither are bookmarks and cards |
| App permissions | reads macOS's list, resets with `tccutil` | the same |
| Altered apps | calls some of them "Cracked Software" | every app in the app folders that carries its maker's papers under somebody else's signature |
| Recent items | each entry, or all | the same, and the history of downloads that macOS keeps in `QuarantineEventsV2` and shows nowhere |
| Wi-Fi networks | lists them, removing needs System Settings | left out |
| Protections of macOS that are off | – | firewall, FileVault, Gatekeeper, System Integrity Protection, security updates |

- **What is compared.** Programs, scripts, installers and AppleScripts up to 100 MB: in Downloads, on the Desktop, in the
  folders for launch agents and plug-ins, the programs of installed apps, and whatever runs now or starts by itself,
  wherever it lies. Of the temporary folder only the top two levels. Rules like these find *known* malware. No hit means
  that none of Apple's rules fits, not that a Mac can't have a problem.
- **Rules left out.** `XPScripts.yr` lies next to the other rules, but describes how scripts behave rather than what
  is malware; harmless scripts would match.
- **Quick the second time.** Files that were found harmless are remembered in
  `~/Library/Application Support/CleanCraft/harmless.txt` as fingerprints of their number on the disk, length and time of
  the last change, without names. New rules start the list anew.
- **Altered apps** (`altered.rs`). Whoever patches a program breaks its maker's signature and has to sign it again. An app
  is listed when it still has what only a maker's signature brings (Apple's stapled note, a receipt of the App Store or
  a provisioning profile) while Apple knows nothing of who signed it now. No list of names is needed. On the test Mac
  this found two, one of which CleanMyMac didn't name. That says who touched the app, not that it is harmful: nothing is
  selected, they aren't counted as threats, and Smart Care only says how many there are. A cracked copy without any of these papers, or a program changed without a new signature, isn't noticed.
- **Removing a threat.** The app it belongs to goes as a whole. First macOS is told not to start it any more and what
  runs of it is ended; the files that start it go to the Trash with it. What only an administrator can remove goes
  with the password macOS asks for. Known malware is the only thing on the page that is selected.
- **Browser data.** One line for each browser and kind, over all its profiles. Firefox keeps its history in one file with
  the bookmarks, so it isn't offered.
- **Permissions.** From macOS 27 on, the list for the camera, the microphone and folders can no longer be read, so the page
  says that it is only in System Settings. Apple's own apps are left out. `tccutil` only knows apps that are installed;
  others are shown, but can't be ticked. Whether taking a right back worked is read from the list again.
- **What is remembered.** How many files each search compared, and the names of removed threats, in
  `~/Library/Application Support/CleanCraft/protection.tsv`.

## Settings and notifications

The settings have a window of their own with the seven tabs of CleanMyMac's. What the tabs hold is in
`crates/ui-egui/src/settings.rs`, how they look in `crates/buton3d/src/pages/settings.rs`; the outlines on the tabs are
drawn in code (`outline.rs`). Only the Protection tab could be laid next to a picture of the original. The others follow
its texts and measures.

| | CleanMyMac | CleanCraft |
|---|---|---|
| Ignore list | by module, with + and − | the same; a folder added under "Other" counts for every kind of file |
| Free space, size of the Trash | a word below or above a size that can be chosen | the same |
| Connected disks | a word when one is connected or nearly full | the same; the first is off until somebody wants it, and disks of Time Machine may be full |
| Devices running empty, apps that take much memory | a word | the same: below 15%, above a third of the memory |
| Apps that keep the processor busy | – | a word when an app that isn't in front takes a whole core or more at two looks, ten minutes apart |
| Settings of macOS | – | Touch ID for `sudo` in the terminal, and no `.DS_Store` files on network and USB disks (`crates/engine/src/tweaks.rs`). Ideas from Mole |
| Apps that hang | a word, with a button to end them | left out: macOS tells only its own programs which apps hang |
| Junk on a disk that is ejected | can be deleted without a question | left out: nothing is removed here before somebody looked at it |
| Analytics, updates, assistant | tabs or options | none |

- **When it speaks** (`crates/core/src/alerts.rs`, `crates/engine/src/sentry.rs`). Only while the menu is in the menu bar.
  A warning about the same thing comes once a day at most; a full Trash, a full connected disk and the reminder once a week.
- **The first line of the menu** says what slows the Mac down, the gravest reason only: a failing disk, heat, short memory and
  the app that takes the most, less than a twentieth of the disk free, one app that keeps most of the processor busy, or
  Low Power Mode. An idea from Mole, which gives points instead; a number doesn't say what to do.
- **The daily look.** Once a day two threads take a quick look for threats, only while the Mac is plugged in.
- **Touch ID for `sudo`** adds one line to `/etc/pam.d/sudo_local`, Apple's own place for that, and keeps every other line.
  It is offered only when this Mac knows a finger and no other tool looks after the file. The password always works too.
- **The Dock.** The icon can leave it while the window is closed. It comes back with the window.

## Cloud

The rules are in `crates/core/src/drives.rs`, the work in `crates/engine/src/drives.rs`. What is said about CleanMyMac is
concluded from the code of its cloud module and its texts. The part that scans could not be turned into pseudo-code;
about that only names and texts are known:

| | CleanMyMac | CleanCraft |
|---|---|---|
| Clouds | iCloud, Google Drive, OneDrive, Dropbox | every cloud that macOS shows as a folder |
| Signing in | on the service's web page, or through its app | never: macOS answers the same questions about all of them |
| Large files | from 50 MB on | the same |
| Removing | deletes the file, not by way of the Trash | the file goes to the cloud's own Trash; a cloud without one is only shown |
| "Unsync" | asks macOS to drop the local copy, if the cloud's app is open | the same call, but only if macOS says that the cloud has the file as it is here, and nobody chose to keep it on this Mac |
| Selected | – | only copies nobody used for 30 days, and no shared ones |

- **Two cards.** Large files that are only in the cloud take no room on this Mac; removing one frees room in the cloud and
  removes it from all devices. Copies from 1 MB on take room here, and leaving them to the cloud frees it. A file is on one
  of the cards only. What nobody uploaded yet is on neither.
- **Leaving a copy to the cloud** is the one thing `remove.rs` does that doesn't end in the Trash. The file stays where
  it is and macOS fetches it again when somebody opens it, which needs the internet. Afterwards CleanCraft checks that
  the copy is really gone, and says so if macOS kept it.
- **Folders nobody opened yet.** macOS knows only the names of folders that were never opened on this Mac. The page's scan
  asks for their lists, as Finder does when it opens them: up to eight at a time and for 45 seconds at most. macOS
  remembers the answers, so the next scan goes on from there. No file is downloaded. Smart Care doesn't look at clouds.
- **iCloud.** Besides iCloud Drive the scan looks at what apps show there, and at the Desktop and Documents if they are in
  iCloud. What apps keep in iCloud for themselves is left out.
- **What is remembered.** How much room was made in which service, in
  `~/Library/Application Support/CleanCraft/cloud.tsv`. It isn't added to the cleaned space of this Mac.

## What counts as in use

`crates/engine/src/machine.rs` asks before every scan, and again right before a cleanup:

- `lsof`: which files are open and which programs run. An item is in use when anything inside it is open. If the list
  can't be read, everything counts as in use. What only Spotlight or `lsd` reads isn't: they look into every new file or app for a moment. A cache or log that is only read may still go, unless it is a program: who
  reads a file keeps it, even when it is moved. What an app may write to stays.
- `hdiutil info`: which disk images are mounted.
- The names, bundle ids and makers of open apps. Chrome's cache is in a folder called `Google`.
- The `SingletonLock` a Chromium app leaves in its data folder while it runs.
- `simctl`: which simulators have lost their system, and which systems there are.

## Removing things

1. A scan changes nothing. Removing is a separate step that asks first.
2. Items go to the Trash. Deleted for good are only what already lies in the Trash, the systems of Xcode's simulators,
   which macOS keeps where nothing can be moved, and the local copy of a file that a [cloud](#cloud) surely has. The
   question before says how much that is. In the command line, `clean` leaves the Trash alone without `--empty-trash`.
   What lies in the Trash isn't counted again as cleaned space: that was done when it was moved there.
   Pictures in the Photos app are deleted by that app, all in one go: macOS asks the person once more, and they lie
   under "Recently Deleted" for 30 days. With iCloud Photos they disappear from the other devices too.
3. An item must lie inside its rule's folder, reached without a symlink.
4. Right before the move its device and inode must still match the scan.
5. Threats are stopped, not spared, when they run. Apart from them, files in use and anything a person may want are never selected by themselves. Caches and logs of running apps are, but what an app may write to stays. On the Disk Map
   nothing is.
6. Something that was opened after the scan stays where it is.
7. Of equal things one always stays, and so does the picture that similar ones were compared with.

**Undoing a cleanup.** The page after a cleanup and My Activity have a button that puts everything back that still lies in
the Trash (`crates/engine/src/undo.rs`, `remove.rs`). CleanMyMac has none. The last 20 cleanups are remembered in
`~/Library/Application Support/CleanCraft/undo.plist`, with where each thing was and its number on the disk. A thing goes
back only if it is still the same one and nothing new is in its place: nothing is ever replaced. What needed the password on
the way out needs it on the way back. Malware doesn't come back, and what was deleted for good can't. The space on My Activity
is corrected.

"Time Saved" on My Activity is an estimate, as in CleanMyMac: five minutes for each kind of file in each cleanup.

After a cleanup, its date, categories and sizes (no file names) are added to
`~/Library/Application Support/CleanCraft/history.tsv`. My Activity reads its numbers from there.
