<p align="center"><img src="docs/images/icon.png" width="128" alt="MyDiskIsFull icon"></p>

<h1 align="center">MyDiskIsFull</h1>

A macOS app that watches your disk over time, **predicts when it will be full**, catches the
**runaway disk fillers** responsible, says *why* in one sentence, and tells you **how to stop it
from happening again**.

<p align="center"><img src="docs/images/overview.webp" width="900" alt="The Overview page: full in about 8 days, and what needs attention"></p>

Disk analyzers show you the current picture once you go and look. MyDiskIsFull watches all the
time and speaks up when something is filling the disk fast enough to matter:

> Full in about 19 days at the current rate (3.1 GB/day). 1.6 GB/day is one project's Rust build;
> clearing it frees 11 GB, and sharing one build folder across its worktrees stops it coming back.

> OneDrive is rewriting 3 GB of logs every 10 minutes while uploading nothing, usually a stuck
> sync. Restarting OneDrive fixes it.

> Time Machine hasn't completed a backup since Tuesday. 6 local snapshots now hold 31 GB, growing
> 8 GB/day; at this rate the disk is full on Saturday.

Free and open source, with no telemetry and no account.

> **Status: early development.** The watcher and its forecast (`mdif watch`,
> `mdif forecast`), growth per folder and runaway-filler incidents (`mdif owners`,
> `mdif incidents`), what to do about each cause (`mdif suggest`) and reversible tweaks that stop
> things coming back (`mdif tweaks`), the honest disk map (`mdif map`) and the disk-writer monitor
> (`mdif writers`) work today, in the app and on the command line. 0.1.0 is the first
> release; what's next is in the [plan](docs/PLAN.md).

## Why another disk tool

The project started from a real cleanup of a 494 GB Mac with 6 GB free. Most of what filled it
was invisible to snapshot tools:

- A stuck sync client wrote about 18 GB/hour of logs while its folder size stayed flat.
- A cache cleared on Monday was back to 4 GB by Tuesday.
- Agent-created git worktrees held 36 GB of build output.
- A Time Machine local snapshot kept 26 GB of deleted files allocated.
- `du` double-counted APFS clones, so even the "current picture" was wrong.

## Design constraints

- **A monitor must never become the thing it hunts.** Under 1 s of CPU per hour, under 1 MB/hour
  of its own writes, and history capped at 20 MB, all measured and shown in the app.
- **False positives are the whole product.** Growth is only an incident when a fitted trend holds
  (r² ≥ 0.85 over hours), it has grown by gigabytes, and it would fill the disk within the
  horizon. Builds, imports and backups that stop don't count.
- **Honest numbers.** It measures APFS *private size* (what deleting would actually free), counts
  every block shared by clones (modified ones too, by their physical extents) and every hard link
  once, folder by folder (a folder of 63 copies Chrome left behind is 137 GB to `du` and 3.0 GB
  here), and keeps cloud-only placeholders separate. The total reconciles with what APFS reports
  in use, and what it can't pin down is shown as uncertainty.
- **Never costs you network traffic.** Scanning turns off cloud-placeholder downloads for the
  process, so looking at an iCloud or OneDrive folder never downloads it.
- **Prove it before deleting.** Only regenerable data, or data with a verified copy, is offered
  for deletion. Personal files only ever go through a verified move to your cloud or an archive.

## Install

Download **MyDiskIsFull.dmg** from the
[latest release](https://github.com/lgibelli/mydiskisfull/releases/latest), open it and drag
MyDiskIsFull into Applications. It needs macOS 14 or later, on Apple silicon or Intel, and it's
signed and notarized. It updates itself with [Sparkle](https://sparkle-project.org): once a day
it reads the latest release's feed from GitHub (nothing is sent), and an update installs only if
it carries the project's signature. Settings turns the check off. Once a day it also downloads
the newest list of what's known about folders (what one is, why it grows, what helps) from
salamacchine.it, signed the same way; nothing about your Mac is sent, and Settings turns it off.
Where the list says nothing of a folder you can ask AI: it shows what would be sent (the folder's
name, never one of your own folders nor what's in it, its size and the macOS version) and sends
it only when you say so, from your Mac to OpenAI, on your own ChatGPT plan (Plus or Pro: "Continue
with ChatGPT" signs in). No server of MyDiskIsFull's is in between.

The command line is inside the app; to use it from a terminal:

```sh
sudo mkdir -p /usr/local/bin
sudo ln -sf /Applications/MyDiskIsFull.app/Contents/MacOS/mdif /usr/local/bin/mdif
```

or download `mdif-…-macos-universal.tar.gz` from the same release on its own.

## Build it

Requires macOS and Rust 1.88+; the app needs macOS 14 and Xcode's command line tools.

### The app

```sh
git clone https://github.com/lgibelli/mydiskisfull.git
cd mydiskisfull
app/build.sh                  # build/MyDiskIsFull.app: the app, with mdif inside
open build/MyDiskIsFull.app
app/build.sh --app-store      # the App Store edition, in build/AppStore (see below)
```

The first launch starts the watcher (a LaunchAgent inside the app running the same `mdif watch`
as below; one started with `mdif agent install` is stopped, and the history carries on), asks for
Full Disk Access and for notifications.

The app has a main window laid out like Apple's own: a sidebar of six pages, with how full the
disk is and whether the watcher is watching at its foot, and each page's title in the toolbar.

- **Overview**: the disk as one bar split by category, each named like a station on a railway
  map (click one to open it), and where the disk is heading in a sentence; anything that needs
  attention (a runaway filler, a tweak something undid, the watcher stopped), each with what to
  do; recommendations, biggest first, each with its button (a category's many small clean-ups
  as one row that opens it); and what the disk filled or freed in the last day and week.
  **Clean Up…** puts everything the app can clean itself in one checklist: what comes back by
  itself (caches, build output, Xcode's DerivedData, simulators nobody used for a month, Android
  system images no emulator uses, what Docker hasn't used in a week) is ticked, the rest says why
  it isn't (each other simulator, with when it was last used; an Android emulator unused for a
  month); Clean Up runs what's ticked in one go and says what each did beside it. Docker is started in the background for
  it, and quit again after.
- **Storage**: where your space goes, by category or folder by folder. By category: the same
  bar, then each category biggest first (apps, build output, developer tools, cloud copies, app
  data, caches, media, Mail and Messages, virtual machines, macOS, your files), opening to its
  biggest items with what may not be needed marked: apps not opened in months, files unchanged
  for a year, build output, caches. A fix shows with what it's about (its growth as bars, how
  much it frees, its button; Docker's lists what `docker system prune` would remove, item by
  item, and the images no container uses, and removes only what you tick). Under them, what
  comes back without deleting anything: purgeable
  space (macOS removes it when space is needed, Time Machine's local snapshots included), swap
  (removed when the Mac restarts), a macOS update waiting for the restart that installs it, and
  the Trash. Folder by folder: the disk map, as a sunburst, a treemap (tile size is space) or a
  list, coloured by folder or, like a stock-market heatmap, by how much each folder grew or
  shrank in the last day; click a folder to zoom in. It measures while you look at it (when it
  opens, if the last map is over 30 minutes old, and every hour while it stays open).
- **Old Files**: a table of what nothing has opened or changed for a long time (you pick how big,
  from 50 MB, and how long, from six months to five years): forgotten folders (apps not opened,
  folders unchanged) and your big files, sorted by size, place or when they were last used. What
  you select goes to the Trash or is kept.
- **History**: how full the disk is over time, in layers by kind (macOS, apps, build output,
  caches, the Trash, snapshots…), where the trend goes and how sure it is, and what grew and
  shrank the most over the span shown; the one-off arrivals (a download, a macOS update) are left
  out of the trend. Writes: what was written each day, and which apps wrote the most in the last
  day: writing doesn't fill the disk, but it wears an SSD out.
- **Time Machine**: where it backs up, how often, and the latest tries, finished or not (with an
  alert when backups keep failing, as the snapshot it started from then holds everything deleted
  since); the local snapshots, which one the next backup starts from, what they hold and why
  (they cover the whole disk, excluded folders too); what changed since the last backup, so what
  the next one sends; the build folders and downloaded packages still backed up (a build or an
  install makes them again: Rust's `target`, Xcode's `build`, `node_modules` in agents'
  worktrees, `.venv`, `Pods`) and the caches tools download into (what the tool tags or names a
  cache: bun's, Dart's), kept out with a button, or by themselves as new ones appear; and
  what Time Machine's settings leave out. Back Up Now, and a link to change how often.
- **Prevention**: clean-ups the watcher can do once a day, each off until you turn it on (old
  simulators, build folders and `node_modules` nothing has used for two weeks, old Rust build
  caches, caches apps stopped using, build folders and caches kept out of Time Machine), and the
  tweaks, which apply and undo with a switch after saying what they change and what you give up.

The menu bar has a plain menu: free space, the forecast and the last day
in a line each, what needs attention, then Open, Check for Updates, About, Settings and Quit. The
app is in the Dock too, unless you turn that off in Settings or with Hide from Dock in its Dock
menu. Notifications
come once per episode: a runaway filler, the disk full within two weeks, three days or a day, and
a tweak something undid.

Without Full Disk Access macOS keeps the watcher out of other apps' folders and your Desktop,
Documents and Downloads. It leaves them alone rather than ask, since a background process asking
would wait on a dialog nobody may be there to answer; they are simply not watched until you grant
it.

To keep that permission across rebuilds, sign the app with your own certificate: copy
`release.env.example` to `release.env` and set your team ID. Unsigned (adhoc) builds work, but
macOS forgets their permissions every time you rebuild. Making a release is in
[docs/RELEASING.md](docs/RELEASING.md).

### The command line

```sh
cargo build --release
./target/release/mdif status           # free space, the forecast and what needs attention
./target/release/mdif map              # where the space is, reconciled with APFS
./target/release/mdif map --root ~     # just your home folder
./target/release/mdif space            # where it goes by kind, with what you may not need
./target/release/mdif writers          # which processes are writing to disk right now

./target/release/mdif agent install    # start the watcher in the background (one sample / 5 min)
./target/release/mdif forecast         # when the disk will be full, once there's some history
./target/release/mdif owners           # which folders grew, and what came back after cleanups
./target/release/mdif incidents        # runaway fillers: folders that keep growing, churning writers
./target/release/mdif suggest          # what to do about each cause, so it stays fixed
./target/release/mdif tweaks           # settings that stop things coming back, applied and undone
./target/release/mdif clean <path>     # do a clean-up a suggestion offers, checked again first
./target/release/mdif keep add ~/VMs   # never suggest deleting, cleaning or moving it
./target/release/mdif tidy             # clean-ups the watcher does once a day, once turned on
./target/release/mdif timemachine      # what goes into the backups, what the snapshots hold
./target/release/mdif timemachine exclude <folder>   # keep a build folder or a cache out of the backups
./target/release/mdif docker           # what docker system prune would remove, item by item
./target/release/mdif knowledge about <folder>   # what it is, why it grows, what helps
./target/release/mdif knowledge missing          # big or growing folders nothing explains yet
./target/release/mdif knowledge ask <folder> --dry-run   # what asking AI about it would send
./target/release/mdif agent status
```

The forecast needs a few hours of history to say anything, and gets better over days. Illustrative
output after a few days:

```
Free now: 38.2 GB on /System/Volumes/Data  (Oct 18 16:05)

Filling at 3.1 GB a day (3-day trend from 790 samples, plausibly 2.4–3.9 GB a day).
Full in about 12 days, around Oct 30 (between Oct 28 and Nov 3).
Space that came back in one go, taken out of the trend (one-off): +21.4 GB on Oct 16 11:20.

Most written to disk in the last 24 hours:
     41 GB  OneDrive
    6.2 GB  rustc
    1.1 GB  Google Chrome Helper

Watcher cost: 5.0 ms CPU and 33 KB written per sample, and 300 ms for each update of the folders
(one every 30 min). At one sample every 5 min, that is 660 ms and 396 KB per hour (within budget:
1 s and 1 MB).
The first update after it started took 1900 ms: it caught up on what changed while the watcher
wasn't running.
```

Those numbers are from a busy development Mac with several builds running at once; a quiet Mac
costs a fraction of that.

Every half hour the watcher also works out which folders grew. It replays the FSEvents journal
since its last look, re-lists only the folders that changed (one level each, never the whole
disk), and asks the processes that wrote the most which files they have open, because a log that
is kept open while it grows never shows up in FSEvents. A folder that grew is listed again the
next time whether or not FSEvents mentions it, and a folder moved elsewhere (to the Trash, say)
is found again by its inode number and takes its size along. Growth is attributed to folders a person
recognises: an app's container or cache, a project and, separately, its build output or one of
its worktrees. When a folder keeps growing or a process keeps rewriting data, and every clause in
the [plan](docs/PLAN.md#2-runaway-fillers) holds, it becomes an incident:

```
[growth] since Oct 18 14:30 (still going)
  ~/Library/Logs/SomeApp grew 4.8 GB in 6 hours (19 GB a day, steadily, now 11 GB). At that
  rate the disk is full in 2 days.
[churn] since Oct 18 15:05 (still going)
  OneDrive wrote 3.1 GB in 60 minutes while the disk kept 1%: it is rewriting the same data
  (74 GB a day of SSD wear). A sync or log that is stuck is the usual cause; restarting it
  usually stops it.
```

The history lives in `~/Library/Application Support/MyDiskIsFull/history.sqlite3` and never
leaves the Mac.

### Fixes that last

Deleting something once is rarely the answer: caches refill, models download again, builds come
back. `mdif suggest` lists what is worth doing, from the watcher's history (incidents, folders
that grew, cleanups that refilled) and from a look at the disk, each with the fix that keeps it
from coming back (illustrative):

```
 1. Gradle's caches take 8.8 GB. Gradle keeps downloaded dependencies and Gradle distributions
    for 30 days after their last use, and every Gradle version has a cache of its own.
    Fix: Let Gradle clear caches unused for 14 days (`mdif tweaks apply gradle-caches`).
 2. Chrome's on-device AI model takes 4.3 GB. Chrome downloads it (about 4 GB) for its built-in
    AI features, and fetches it again if the folder is deleted.
    Fix: Stop Chrome downloading its on-device AI model (`mdif tweaks apply chrome-ai-model`).
 3. ~/Library/Caches/com.example.app was cleared of 6.1 GB 3 days ago and 4.2 GB came back
    since: clearing it by hand doesn't last.
    Leave it: A cache: the app or macOS rebuilds it after it's cleared, so clearing it doesn't
    last. Leave it, unless the app offers a size limit.
```

A tweak is a setting that stops something from filling the disk again: Apple Intelligence off,
Chrome's on-device AI model and its cache size (each a configuration profile holding that one
Chrome setting, which you install yourself in System Settings; the app shows what's in it, and
the file, first), how long Gradle, Homebrew and Claude Code keep what they no longer use, and emptying
the Trash after 30 days. `mdif tweaks apply <id> --dry-run` shows exactly what one changes and
what you give up. Applying one records every value it replaces, so `mdif tweaks revert <id>` puts
them back exactly, except a setting you changed since, which it leaves alone. `mdif tweaks` then
shows whether it worked: the setting still holds, the restart it needed happened, and its folders
shrank or grew slower than before. Commands such as `tmutil deletelocalsnapshots` are only ever
printed for you to run.

Worktrees that coding agents leave behind are found too: a git worktree whose work is merged
into the main branch (or squashed into it), with nothing uncommitted and nothing ignored that a
build doesn't make again, is suggested for removal with its size: a Remove Worktrees button in the app, or `mdif clean`
(both check again first; the branches stay). An agent's counts once nothing happened in it for
an hour, one you made by hand after a week.

What you want to keep, however big or old, goes on the keep list: `mdif keep add <path>` (`*`
matches within a name, as in `'~/Movies/Clip*'`), or Keep It on a suggestion in the
app. Nothing then suggests deleting, cleaning or moving it, nor a cleanup that would take it
with the folder it's in. If it grows fast you're still told, since that explains the forecast.

Example output from `mdif map` (abridged):

```
Disk disk3  494.4 GB  ·  454.9 GB used  ·  39.5 GB free
  volumes: Data 416.6 GB · System 13.7 GB · VM 11.8 GB · Preboot 11.0 GB · Recovery 1.5 GB
  local Time Machine snapshots: none

Data volume: 416.6 GB in use
  measured        415.6 GB   = 383.2 GB private + 32.5 GB shared with clones/snapshots (counted once)
  not measured      1.0 GB   root-only files, file-system metadata, snapshot-only blocks
  cloud-only      611.4 GB   listed in 34716 placeholders, not on this disk (not counted)
  purgeable        19.1 GB   macOS can delete these by itself when space runs low
```

The whole Data volume is scanned in about 30 s, without root, using `getattrlistbulk`. For
folders protected by macOS privacy controls, give your terminal Full Disk Access.

## Layout

| Crate | What it does |
|---|---|
| `crates/mdif-macos` | Thin, safe wrappers over macOS calls: `getattrlistbulk` (private size, clone IDs, hard links, dataless/sparse/purgeable flags), `F_LOG2PHYS_EXT` (physical extents), FSEvents, `proc_pid_rusage`, `statfs`, `setiopolicy_np`, `sysctl` (boot time, swap) |
| `crates/mdif-windows` | The same for Windows, on `windows-sys` (volumes, locks, file identity, processes, the user's folders); the rest is written as `docs/WINDOWS.md` says. `mdif_core::os` picks one of the two |
| `crates/mdif-core` | Scanner, APFS volumes and snapshots, the reconciled disk map, the watcher, its history store, the forecast, growth per folder, incidents, suggestions and tweaks (reversible settings and configuration profiles) |
| `crates/mdif-cli` | The `mdif` command |
| `app/` | The app (SwiftUI): a main window and a glance in the menu bar. It reads everything from the `mdif` in its bundle (`--json`), and `app/check-contract.sh` checks that it can |
| `app-windows/` | The Windows app (Tauri): the Mac's pages but Time Machine's, a per-user installer, and the watcher started at sign-in. Like the Mac app it measures nothing itself: it runs the `mdif.exe` it installs |

## The Mac App Store

The full version can't be there. App Store apps run in the App Sandbox, which blocks reading
other processes' I/O counters (which apps write the most, write churn) and changing other apps'
settings (the tweaks). Releases are Developer ID signed and notarized, and update themselves.

MyDiskIsFull Lite is the App Store edition. `app/build.sh --app-store` builds it into
`build/AppStore`: the same app in the App Sandbox, without the tweaks, the clean-ups and the
per-app writes (their code isn't compiled in, and a note where they would be links the full
version; Prevention, Time Machine and Writes are left out). The
sandbox changes three more things:

- **The watcher runs while the app does.** It's a child of the app rather than a LaunchAgent,
  and it stops when the app quits. The app opens at login if you let it.
- **It sees the disk once you choose it.** Instead of Full Disk Access, it asks you to pick the
  startup disk in an Open dialog, and keeps that as a bookmark. Until then it watches free space
  only.
- **Its history is its own**, in its container, apart from the full version's.

`app/app-store.sh` signs it for the store, packages it and has App Store Connect validate it;
with `--upload` it sends it there (see [docs/RELEASING.md](docs/RELEASING.md)).

## Windows

`app-windows/` is the Windows edition: the same watcher, forecast and explanations on NTFS, with
Overview, Storage, Old Files, History, Prevention, Clean Up and Ask AI, in a window installed per
user (nothing needs an administrator), for x64 and ARM64. CI builds both installers, and installs,
updates and uninstalls each on a GitHub runner (Windows Server for x64, Windows 11 for ARM64); the
workspace's tests also pass on a Windows 11 PC. It updates itself as the Mac app does: once a day
it reads the latest release's `latest.json` from GitHub (nothing else is sent), and Settings →
Updates offers Install and Restart; each update is signed, and one that isn't is refused.

Each release since 0.1.6 has both installers. They aren't signed for Windows yet, so SmartScreen
stops the installer with "Windows protected your PC": click **More info**, then **Run anyway**. Before that, the download can be
checked against `SHA256SUMS-windows.txt` on the release, and against this repository's build
with `gh attestation verify MyDiskIsFull_<version>_x64-setup.exe --repo lgibelli/mydiskisfull`.

```sh
app-windows/build.sh                           # x64, on Windows or cross-built from a Mac
app-windows/build.sh aarch64-pc-windows-msvc   # ARM64
```

What each needs is in [docs/RELEASING.md](docs/RELEASING.md). Not on Windows yet: a Backups page
(Time Machine's is a Mac's; one for Windows' backups may come later), Docker's clean-ups, and what each program writes (the write-churn
alert, History's Writes: Windows counts a pipe's traffic as a process's writes).
[docs/WINDOWS.md](docs/WINDOWS.md) maps each part to Windows and says what's still open.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Ideas and bug reports are welcome in the issues,
especially "my disk filled up and nothing explained why" stories. What a folder is, why it grows
and what helps is a list, [folders.json](crates/mdif-core/knowledge/folders.json): a folder you
know well is a welcome pull request, and it reaches installed copies without a release.

## License

GNU Affero General Public License, version 3 or later ([LICENSE](LICENSE)).
