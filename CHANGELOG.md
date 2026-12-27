# Changelog

All notable changes to this project are documented here. The format is based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/).

## Unreleased

### Fixed
- A folder of Telegram, Signal, Spotify, Slack, Teams or another app MyDiskIsFull knows, when it
  grew, was suggested with only "`mdif writers` shows which processes write the most". The
  suggestion now says what the folder holds and where in the app to make it smaller, as Where the
  space goes already did.
- WhatsApp's chats and media on the Mac got the advice for its chat backups, which are in iCloud
  Drive. They have their own now, and it says to save first what you want to keep.
- A folder you emptied could stay in the suggestions for up to a week, as having grown by what it
  no longer holds: the watcher doesn't see what's deleted from a folder it hasn't listed since it
  started. Growth is never more than the folder holds now, and one emptied goes from the list.

## [0.1.10] - 2026-12-26

### Fixed
- Empty Caches… ticked and counted caches of apps that were open, then left them: "Empty 3
  (4.2 GB)" could empty nothing. It now checks first: one in use says what to quit, with a button
  that quits it, and isn't counted.
- Emptying or deleting something that a local Time Machine snapshot still holds frees nothing until
  the snapshot goes, and nothing said so. The Empty Caches sheet says it before, and any clean-up
  after, with how much and where to delete the snapshots.
- A clean-up that did only part of what was asked was titled "Done", with a green tick. It's
  "Partly done" now, with what wasn't and why.

### Changed
- `mdif clean --dry-run` refuses what's in use, as the clean-up itself would, and `--json` gives
  what snapshots hold (`held`, `snapshots`), as `mdif clean --json` does.

## [0.1.9] - 2026-12-26

### Fixed
- A cache you emptied, or anything else the app cleaned up, stayed listed with its button and its
  old size, as if nothing had been done, until the suggestions were worked out again (half a minute
  or more) and, when the disk was being measured again in the background, until that ended (minutes
  on a big disk). It had been cleaned: now it goes from the list within a second or two, and its
  button says it's being cleaned until then. What you keep or stop keeping, and Tidy Now, show as
  soon.
- On Windows, a clean-up done while the disk was being measured could stay listed until the next
  measurement.

## [0.1.8] - 2026-11-25

### Added
- When the daily tidy-up keeps folders out of Time Machine by itself, a notification says which
  ones (up to three by name), and opens the Time Machine page, where one is backed up again.

### Fixed
- Where a variable set in `.zshrc` or `.bash_profile` says a tool keeps its files elsewhere
  (`GRADLE_USER_HOME`, `ANDROID_HOME` or `ANDROID_SDK_ROOT`, `ANDROID_AVD_HOME`, `XDG_CONFIG_HOME`
  for Homebrew's `brew.env`), the app and the watcher looked, and wrote, where the tool never
  reads: started by macOS, not from a shell, they don't see it. They now ask your login shell
  once, as an interactive one, with nothing to read and at most 5 seconds to answer;
  `MDIF_RESOLVING_ENVIRONMENT=1` is set, so a startup file can skip slow work. (The watcher asks
  only with Full Disk Access: a startup file may open a folder that asks for permission.)
- Deleting build output with a git repository somewhere inside it (a dependency checked out
  in `node_modules`, a clone a script made in `dist`) lost what was only in it. It's deleted only
  when the repository holds nothing its remotes don't: no commit of its own, no change, stash or
  file git doesn't know, and a remote to fetch it from again. Otherwise it's left, and says why.
- A `dist`, `Pods` or `build` folder git keeps files in (CocoaPods' `Pods` committed, a
  library's `dist`) was labelled build output in what the disk is made of. It's part of the
  project.
- `mdif map` on a Mac showed "not measured" below zero when it counted more than the disk uses
  (clones whose shared blocks couldn't be told apart, files that grew while it ran). It says how
  much was counted twice, as on Windows.
- What each folder grows: a folder moved or renamed counted as freed where it was and as new
  where it went when its new place was listed first, or when where it went couldn't be asked (as
  when nothing may show a privacy prompt). It's found by its number at its new place now. A
  folder moved out of another that was deleted after no longer took the deleted one's size
  along, and files moved into a folder seen for the first time count there (a Mac records when
  each was put there; a moved file keeps when it was made).
- After FSEvents dropped events, the folders it asked to have listed again were listed in one
  period, up to 20,000 of them, whatever it cost. A rescan now stops when the period's share is
  spent and goes on in the next, counting what was made since it began.

## [0.1.7] - 2026-11-25

### Fixed
- `mdif tweaks` lines up each tweak's title past its id however long the id is: on Windows,
  `recycle-bin-auto-empty` ran into its title.

## [0.1.6] - 2026-11-25

### Added
- A Windows edition, for x64 and ARM64 PCs, not yet signed (Windows' SmartScreen asks before the
  first run: More info, then Run anyway; the README says how to check a download). It watches
  the disk and forecasts when it fills, shows what it's made of, Old Files, a clean-up, Automatic
  Clean-ups, Prevention and Ask AI, from the tray, and updates itself, signed, from GitHub. Not
  in it yet: a Backups page, Docker's clean-ups and what each program writes.
- `mdif space --cached`: the last measurement, however old, without measuring the disk again (it
  fails when there is none yet).

### Changed
- A file of a megabyte or more right in a folder whose folders are each followed (the home
  folder, Movies, Documents, `~/Library/Caches`) is followed as itself: the one that keeps growing
  is named, not the whole folder. Where there are more than 1,024 of them, the biggest are.

### Fixed
- Clean Up kept what you ticked and unticked only until the disk was measured again: a measure
  that finished while it was open put the ticks back, and Clean Up then ran what you had unticked.
  A clean-up that was only partly done now counts as not done at the foot.
- Clean Up ticked tool caches whose tool doesn't download them again by itself: Playwright's and
  Puppeteer's browsers, LM Studio's, Hugging Face's, llama.cpp's, PyTorch's and Whisper's models,
  Cypress. They're listed with what emptying one costs, unticked, and the daily tidy-up leaves
  them. Emptying a tool's cache keeps what in it isn't cache (Hugging Face's sign-in and
  `accelerate` settings, the JetBrains IDEs' local history of your edits), and waits until its
  vendor's apps are closed.
- A `build`, `dist` or `target` folder, or `~/.gradle`, right in the home folder is never build
  output: a `package.json` left there by `npm install` made it a ticked, permanent delete.
- Build output that holds a git repository of its own (a deploy clone in `dist`) is left alone,
  and an npm project's `build` or `dist` folder counts as build output only when its git ignores
  it and tracks nothing in it (electron-builder keeps the app's icon and entitlements there).
- A worktree counted as finished when its ignored files only had the same names as main's, or
  when it held another worktree still in use: removing it lost what was in them. Every ignored
  file must now match main's, and a worktree with another inside it is never finished.
- Worktree checks leave alone a repository whose own git config runs filters or merge drivers
  (they would run code nobody asked for), as git itself reads it: after a byte-order mark, with
  two sections on a line, or set for one worktree. One that includes another file is left alone
  without opening it (it may be in a folder that asks for permission). A partial clone is left
  alone too, git never fetches, and a worktree with submodules is never finished (git refuses to
  remove one).
- Emptying the Trash honours what you keep: a kept file in it stays, and so does the Trash.
- A folder git tracks counted as untracked build output when its name's case, or a folder's above
  it, differed from git's (`Build` on disk, `build` in git), and could be deleted.
- Ask AI sends no folder whose name has your account's in it.
- Docker's clean-ups (Remove Old Leftovers and the daily tidy) followed the shell's Docker
  context, which could be a remote engine: they now always reach this Mac's Docker Desktop, and
  leave networks alone (Remove Old Leftovers no longer removes those of stopped projects).
- `mdif clean` of a link given with a trailing slash (`link/`) emptied what the link points to.
- `mdif keep add ../target` kept nothing, and `mdif clean src/../target` got past what you keep:
  `..` is resolved now. A keep list saved with a byte-order mark is read.
- Measuring went into volumes mounted inside a folder, and deleting the folder would have gone
  into them too. A mount point is skipped, and a folder with a volume mounted in it isn't
  deleted.
- Code folders whose names differ only in case (`Projects`, `projects`) were looked at twice:
  the daily tidy's dry run listed each folder twice, and each finished worktree was suggested
  twice.
- After the watcher stopped, the app kept saying the disk would be full within a day, around a
  date already past.
- One afternoon of builds could pass the forecast's check that a trend holds without any one
  day, and raise an alert.
- Clean-up suggestions planned from the background could open a folder that asks for permission
  (another app's, a cloud folder's).
- Ask AI's requests, and updating the folder list, read `~/.curlrc`, which could send the reply
  to a file or switch off certificate checks.
- A period the history couldn't save (the disk full) now shows as a gap.
- A folder named like build output outside a project in a code folder (`~/Research/build`) got
  a ticked Delete Build Output: only a project's is deleted now.
- The forecast said "Not filling up" for days after a clean-up done in several steps outside the
  app. Steps one after another count as one.
- The backups tidy-up kept your own folders out of Time Machine when they were named like a
  cache. Only a tool's folders (a dot-folder in the home folder, or one with a cache's
  `CACHEDIR.TAG`) are kept out now, never one that holds something you keep.
- A folder kept out of Time Machine, then renamed or moved to keep it (a `dist` renamed
  `release-1.0`), took its exclusion along, vanished from the Time Machine page and couldn't be
  let back in. MyDiskIsFull notes what it keeps out: the page still lists such a folder where it
  is now, with Back Up, and `mdif timemachine include` lets it back in.
- The simulators tidy-up erased every unavailable simulator; only those whose runtime is gone
  are now, and none when simctl lists none.
- Switching pages stopped a measurement under way (Storage, Time Machine): it finishes now.
- The app's automatic runs could make macOS ask for access to Desktop, Documents, Downloads or
  another app's data; they skip what would ask, as the watcher does. So do the watcher's daily
  tidy-ups when they run git, which now gives up after 30 seconds and never fetches what a
  partial clone lacks.
- Signing out of ChatGPT could be stopped before the sign-in was forgotten here, and the app
  said "Signed out" anyway. It's forgotten first, and the app says what mdif answered. A
  sign-in OpenAI no longer recognises is forgotten too, so signing in again works instead of
  failing the same way each time.
- Measuring the whole disk again overwrote what a clean-up had just freed in Storage's
  breakdown, and a breakdown patched only in part showed the difference as System data. A
  clean-up's patch is kept until a measurement covers it, and a partial one is measured again
  in the background.
- The growth incident's "at least 8 points" rule could never fail; it now needs three samples
  that grew. Two downloads in a day no longer raise it.
- The growth incident and the History chart read free space without what macOS can purge,
  while the forecast counted it: all three count it now.
- "Keeps rewriting the disk" could be said of something that kept what it wrote, when a
  clean-up in the same hour gave the space back: what the disk kept is the free space it lost,
  sample to sample, now.
- A file growing out of control directly in a folder like `~/Library` never counted as that
  folder's growth.
- A watcher started with `mdif agent install` that had stopped looked healthy, and Settings
  said "Not watching" while it ran.
- Restart picked a same-named helper of another app.
- What a clean-up frees was counted in allocated bytes, so a folder of hard links or clones
  "freed" gigabytes it didn't.
- A tweak set to a value at least as good as its own (a shorter Claude Code transcript
  retention, a smaller Homebrew cleanup age) counted as undone, and Turn On would have set the
  tweak's looser value.
- One heavy day could raise a "filling faster" warning when it fell across two of the 24-hour
  blocks the forecast leaves out one at a time to check itself: it's left out whole now.
- Overview and Storage worked out which suggestion goes with which item for every row each time
  they were drawn; once for each measurement now.
- Time Machine said backups "keep failing" when they were only overdue, or while one was
  running; and a backup disk that hadn't backed up for days was hidden by another that had.
  Each disk is judged by its own backups now, and the warning names it when there are several.
- Time Machine's page said "isn't set up" when its settings couldn't be read without Full Disk
  Access; it says so instead.
- A zoomed folder map kept showing the old measurement after measuring again, and zooming into
  "Code - Insiders" could stop at "Code".
- After moving to a new Mac, or once macOS had purged its file-change journal, the watcher
  could resume from an event that wasn't there and miss what grew.
- A "cloud folder left behind" (with Move to Trash) could be a live one whose name has
  brackets: "OneDrive-Org (UK)". Only a name with the date macOS gives it counts now.
- A folder an app's handler suggests moving to the Trash, or emptying, still had the button with
  something you keep inside it.
- Deleting build output didn't check that nothing runs from it (a tool started from
  `target/release`).
- Moving what's in /Users/Shared to the Trash asks Finder, which a signed build couldn't do
  without the Apple Events entitlement.
- Clean Up could clean what was already being cleaned from its own button.
- A Keep It that failed was only logged: it's said now. A notice that went right no longer
  replaces one that went wrong before it was read.
- History showed a spinner for ever when the watcher's history couldn't be read.
- The pointer could stay a hand after the Storage bar it was over went away.
- Measuring for a macOS update's leftovers, and `mdif timemachine`, could download cloud
  placeholders. No walk does now.
- A worktree with a session still open in it (a shell, an agent waiting for an answer) counted
  as finished once it had been quiet for a while, and so did one with changes git was told not
  to look at (skip-worktree, assume-unchanged). Neither is now.
- An Android system image was offered for deleting, ticked, when where the emulators are
  couldn't be seen (`ANDROID_AVD_HOME` set only in your shell) or one of them was on a disk that
  wasn't connected. Then which images are used isn't known, and they stay.
- Removing Docker's leftovers quit a Docker Desktop you had just started yourself, left one it
  started running when it didn't answer in time, and Start Docker then Cancel left it running.
  The texts now say a stopped container's files go with it (what isn't in a volume).
- Clean Up's ticked rows say when what they clean is deleted rather than moved to the Trash.
- `mdif knowledge sign-in` printed the sign-in address with your ID token and email in it: it
  prints it without them.
- Folders typed in another case (`/users/me/documents`) slipped past the checks that keep
  MyDiskIsFull out of protected folders, and Ask AI could have sent such a path with your
  account's name in it.
- Renewing the ChatGPT sign-in on a full disk spent the refresh token without keeping the new
  one, which ended the sign-in. It now makes room first, and keeps the old one when it can't.
- A tweak's undo rewrote a JSON settings file laid out its own way (four spaces, tabs, one line)
  in two-space layout, and applying one to a settings file linked to a dotfiles file that wasn't
  made yet replaced the link with a file.
- A tweak whose app would clear out something on your keep list could still be applied from the
  command line or the Prevention page: it's refused, with what you keep.
- Restarting a helper that keeps rewriting the disk ended every process of that name (one per
  tab for WebKit's page helper): it ends the one writing.
- A deletion that stopped part-way after freeing space wasn't counted as a clean-up, so the
  forecast took the drop for the disk filling less.
- A file or folder whose details macOS couldn't read during a scan counted as empty: it counts
  as unreadable.
- A folder you let back into Time Machine was kept out again once its tool deleted and made it
  again (`cargo clean`), and letting one in said done while System Settings' own list still
  kept it out.
- A full Time Machine look that ended after you kept a folder out or let one in showed it as
  before, and the look asked for after the change was dropped.
- Storage and Time Machine looked for apps in Downloads and other protected folders while
  drawing the window, where a permission prompt held it up.
- A name typed composed in the keep list (`~/Vidéos`) didn't keep the folder Finder wrote
  decomposed, and Docker's leftovers were removed though you kept Docker's folder.
- Keeping one agent worktree hid the suggestion to remove the others of its project, and the
  macOS update leftovers suggestion listed folders you keep in /Users/Shared.
- Growth in Google's caches folder suggested capping Chrome's cache when it was Android
  Studio's.
- A trend from a few hours of history gave a date years away ("164 months"); like the
  simulation, it gives none past 60 days, and says there's room for a long time.
- A tidy that started and ended in the second of a sample wasn't matched to the space it freed,
  and a night unsampled at the usual pace counted as a one-off arrival.
- `mdif status` and the app showed incidents a stopped watcher had left open, however old, and
  finished incidents and clean-ups were never pruned from the history.
- Growth in photo libraries other than the first, and in VMware, Parallels, UTM and VirtualBox
  bundles, wasn't on the allowlist.
- Time Machine's reference snapshot wasn't marked in the hours around a change of summer time,
  and after Delete Snapshots the page still listed them.
- A tweak's switch could start a second apply or undo while the first asked its question, and a
  tidy that was on but couldn't run here couldn't be turned off.
- Ask AI gave up after two minutes while an answer may take three, and showed commands the
  AI wasn't meant to give (`defaults write`, `brew cleanup`, `tmutil`) under What helps.
- The list of what's known about folders downloaded again every day when the copy online
  wasn't newer, downloaded over a phone's hotspot or in Low Data Mode, and after a failed
  try waited a day: it waits for another connection and tries again in an hour.
- A tweak whose profile you removed in System Settings read "waiting for approval" for good;
  after a week, it reads as off. A tweak applied again after part of it was undone read as
  applied while the other part stayed undone.
- A measurement started before a clean-up could bring back the suggestion it cleaned, a
  suggestion placed on a folder you keep vanished from Overview, and an undone tweak's
  notification was taken back as soon as it was posted when it had been undone before.
- Apply Again from a notification ran with no window, where what it asks and how it went
  weren't seen, and Keep It left the row's button on Storage until the next measurement.
- Empty Trash's question quoted the Trash's size when last measured as if it were all that
  goes, and rows without a folder (system data, macOS's volumes) could be drawn as one.
- The watcher lost a sample's writes and folder growth when its history couldn't be written
  (the disk full); they're recorded with the next sample.
- Two watchers could keep one history (the app's and `mdif agent`'s, or one in Terminal),
  counting every write and growth twice: one started while another runs waits for it to stop.
- `mdif agent`'s log was never rotated, and the app's only when its watcher started: both are
  rotated past a megabyte as they run.
- The watcher's cost per hour left out the updates it runs early when space comes back, and
  writes per day split the day the clocks change on in two.
- After a clean-up, the folders above what it cleaned kept their old age, so one could stay
  "unused" for what had gone; and `mdif space` showing a kept measurement wrote it into the
  history again at the time it was taken, with the clean-ups since already in it.
- History said "Not enough history yet" while its chart was still loading or couldn't be read,
  showed the alert line's key when the line was off the chart, and dated a point on hover
  by weekday only.
- Settings showed a blank choice for an alert threshold set with `mdif alerts` to a value not
  in its list, and the App Store edition's page was called About & Updates with no updates.
- Welcome showed notifications as allowed when they'd been turned down in the dialog; the menu
  bar menu could be ten minutes behind when opened; About's CPU figure stayed what it was
  when the window opened.
- Map: an automatic map that failed was tried again every minute, the whole disk each time;
  in the App Store edition a map of a folder no longer chosen was shown as current; the
  startup disk was always called Macintosh HD; and the caption left out what may be counted
  twice and what's in use outside any folder shown.
- Development: an interrupted Sparkle download broke every later build; a failed fetch of the
  online folder list let `app/knowledge.sh` publish a version that wasn't higher; a release
  could be built with a beta Xcode; CI didn't run on release branches. The contract check
  now also decodes a clean-up done, a folder kept out of Time Machine, a backup started and a
  sign-out, from fixtures held to what `mdif` prints.

## [0.1.5] - 2026-11-10

### Added
- Clean Up… (Overview's toolbar and Recommendations, the menu bar menu, ⇧⌘K): everything the app
  can clean itself in one list, each with a checkbox. Ticked to start with: what comes back by
  itself and nothing used lately (caches, build output, DerivedData, simulators nobody used for
  a month, what Docker hasn't used in a week); the rest (the Trash, a simulator runtime, what
  goes to the Trash) says why beside it and is yours to tick. Clean Up N runs what's ticked one
  after the other, each checked again first, and says what each did on its row and what the
  disk has more free at the foot: no alert before or after. A cache whose app is open is skipped,
  with a Quit button beside it. A folder inside one that's ticked isn't a row of its own, and
  less than 100 MB isn't worth one. Not in Lite.
- Docker's old leftovers, without starting Docker yourself: Remove Old Leftovers (in Clean Up,
  and `mdif clean docker:old`) starts Docker Desktop in the background if it isn't running,
  removes stopped containers that ended a week ago or more, untagged images, unused networks
  and build cache unused for a week, and quits Docker again if it started it; volumes and tagged
  images stay. Docker's Review… offers Start Docker instead of saying it isn't running, and quits
  it again when you close it (`mdif docker --start|--stop`). A daily tidy, Old Docker leftovers,
  does the same while Docker is running; it never starts it.
- Xcode's leftovers: Empty DerivedData and Empty Device Support (while Xcode is closed); a
  simulator runtime's Delete, with when it was last used (or downloaded and never used); and
  the simulators no one used for a month erased (their apps and data go, the simulator stays),
  those whose runtime is gone deleted. Never a booted one. All through `mdif clean`, with
  `simctl` from the selected Xcode. In Clean Up each simulator is a row of its own, with when
  it was last used: those nobody used for a month are ticked, the rest are yours to tick.
- Android's emulators: a system image no emulator uses (`~/Library/Android/sdk/system-images`)
  is deleted, ticked in Clean Up, since Android Studio downloads it again when one needs it; an
  emulator nothing started for a month is offered for deletion, not ticked (its apps, data and
  settings go). Which image each emulator uses is read from its own settings; an image one uses
  is refused, and so is an emulator while it runs. `mdif clean <image or .avd folder>`.
- A Time Machine page: where it backs up, how often and the latest tries, finished or not; the
  local snapshots, which one the next backup starts from and why they hold space (they cover the
  whole disk, excluded folders too); what changed since the last backup; the build folders and
  downloaded packages that are still backed up though a build or an install makes them again,
  one row per project (a repository with its worktrees), and the caches tools download into
  (bun's, Dart's), one row per tool, with Keep Out and Keep All Out; and
  what Time Machine's settings leave out. Back Up Now, and a
  link to change how often. Overview says when backups keep failing. Not in Lite.
- `mdif timemachine` (`--quick` without the folders), `mdif timemachine exclude|include <folder>`
  (only folders a build, an install or their tool makes again, never what you keep; a project's
  or a tool's folder for all of its own) and `mdif timemachine back-up`.
- A tool's cache is what its tool says is one: a folder it tagged with a `CACHEDIR.TAG` (the
  standard tar, borg and restic leave out, and Time Machine doesn't) or named a cache (`cache`,
  `.pub-cache`, `~/.cache`), in the tools' folders in your home folder, not in projects or `.git`;
  in a tool's git checkout, only what git ignores. 10 MB or more.
- A tidy-up, off until you turn it on, that keeps new build folders and caches out of Time
  Machine every 6 hours, agents' worktrees too. What you let back in with Back Up stays in.
- Docker's clean-up, instead of a command to copy: Review… lists what `docker system prune`
  would remove (stopped containers, untagged images, unused networks, build cache), item by item
  with sizes, and the images no container uses, which only `-a` removes; you tick what goes.
  It's removed one by one by id, without forcing, after asking Docker again, so only what you
  saw goes and Docker refuses what's in use by then; volumes are never offered. The disk image
  gives the space back a few seconds later, and what was freed is counted then. `mdif docker`
  lists the same, `mdif clean docker:<kind>:<id>` removes one. Not in Lite, which shows the
  command.
- What's known about folders is a list now (`crates/mdif-core/knowledge/folders.json`), not
  code: what one is called, what's in it, why it grows and what helps, by its place or by its
  app (`com.apple.mediaanalysisd`: Photo analysis, which analyses each new photo and may go
  through the library again after a macOS update). Storage's (i) and Time Machine's "Since the
  Last Backup" rows show it, with the name instead of the folder's id. Once a day the full
  edition downloads a newer list from salamacchine.it, taken only when it's signed with the
  updates' key and newer than its own; it's text only, so what's deleted stays in the code.
  Nothing about your Mac is sent; Settings turns it off. `mdif knowledge` (`update`, `about
  <folder>`, `check <file>`).
- `mdif knowledge missing`: this Mac's big or growing folders that nothing in particular is said
  about, by names that say nothing about you (an app's id, a tool's folder, a place outside the
  home folder; never your own folders, nor a cloud account's or a mailbox's contents). Storage's
  (i) says "Nothing's known about it yet". The list's second version explains 27 more, among
  them Safari's and Chrome's data, Xcode's DerivedData, the Dart analysis server's cache, Claude
  Code's transcripts, `/usr/local`, `/private/var/db` and Playwright's browsers.
- Ask AI: where nothing's known about a folder, Storage's (i) and Time Machine's rows offer "Ask
  AI…". It first shows exactly what would be sent (the folder's name as above, its size and the
  macOS version: nothing inside it, nothing about you) and sends it only when you say so, from
  your Mac to OpenAI, on your own ChatGPT plan (Plus or Pro): "Continue with ChatGPT" signs in,
  in the browser, and no server of MyDiskIsFull's is in between. The answer is kept on your Mac
  and shown as written by AI and not checked. Settings turns it off, and shows whom you're
  signed in as, with Sign Out. `mdif knowledge ask <folder>` (`--dry-run` sends nothing), `mdif
  knowledge sign-in`, `sign-out` and `account`. Not in Lite.

### Changed
- What a clean-up, a tweak, Tidy Now or Time Machine did is said at the foot of the main
  window, not in an alert to dismiss: what went as asked goes by itself, what wasn't done
  stays until you close it, with why. Only the question before what can't be undone is an
  alert.
- The main window is laid out like Apple's own apps, in five pages instead of seven: Overview,
  Storage, Old Files, History and Prevention (⌘1 to ⌘5). Each page's title is in the toolbar,
  the pages are grouped lists and tables, and the sidebar only holds the pages, with the disk
  and the watcher at its foot.
- Space and Disk Map are now Storage, by category or folder by folder. Disk Usage and Disk Wear
  are now History, as Space Used and Writes. Cruft is now Old Files, a sortable table where
  several files can go to the Trash at once.
- Overview shows the disk's bar with each category's name and size, and recommendations biggest
  first. Many small clean-ups in a category (caches, build folders) are one row that opens it,
  and a folder inside one already listed isn't listed again.
- Suggestions have short titles: "Docker's disk image", not the first line of a sentence cut in
  half.
- A forecast with no steady pace says "Could be full in about 13 days" and how likely that is,
  instead of "Full in 13 days" over a rate that was going down.
- Each category on Storage says what of it comes back by itself (purgeable, swap, a macOS
  update), so it adds up with the bar.
- "Not measured" under Other is now "System data", and says what's in it: up to how much Time
  Machine's local snapshots hold, with a button to delete them (a Terminal command in Lite), and
  how many folders macOS keeps to itself. Its (i) explains both.

### Fixed
- A suggestion about a folder that cleans one thing in it (a merged worktree among a repo's)
  showed on a neighbour inside the same folder, with that neighbour's size.
- A worktree whose blocks are all a clone's or a local snapshot's no longer says removing it
  "frees at least 0 B".
- Folders whose names have dots in them (`group.com.apple.VoiceMemos.shared`) had no icon.
- A folder named like a Markdown link showed as a link in the app's texts; it's plain text now.
- The main window read free space every 5 seconds for as long as it was open, even minimised or
  covered, and reloaded the whole history and redrew its page each time: a window left open cost
  several percent of a core all day. Now it reads every 5 seconds while you're looking (for two
  minutes after it comes forward or free space moves), else once a minute, and not while nobody
  can see it; the charts reload with each new sample, every 5 minutes.
- What the app measures by itself, with the last measurement on screen meanwhile, runs at
  background priority, on the efficiency cores and after whatever else the Mac is doing: the
  whole disk again when its breakdown is over 6 hours old (which showed nothing until done: it
  shows the old one now), the suggestions when a window comes forward, the folder map. A
  window coming forward while the suggestions were being measured had them measured twice. The
  folder map measures again every hour only while its window is on screen. Measure Again and
  ⌘R still run at full speed.
- Old Files said "Opened 56 years ago" for an app that was never opened; it says "Never opened".
- Lite: the welcome window's "Open at login" starts off, so Lite opens at login only once you
  turn it on (App Review refused 0.1.2 for a switch that started on).

## [0.1.4] - 2026-10-27

### Fixed
- The forecast no longer reads space taken in one go as a daily rate. A big download or a macOS
  update getting ready made it say "full in about 22 hours" when the disk was filling by a few
  GB a day. Such arrivals are left out as one-offs unless they keep happening, and the headline
  says what was left out. What macOS frees by itself when it's needed (purgeable space, local
  snapshots included) now counts as room before the disk is full.
- A big file written into a new folder was recorded at the size it had when the watcher first
  saw it: a 28.5 GB download showed as 10.7 GB, because macOS reported no file events for it. A
  folder that grew is now measured again the next time, events or not.
- Moving a folder to the Trash wasn't seen at all. The folder is now followed: its size goes to
  the Trash and comes off once the Trash is emptied. When free space jumps by a gigabyte or more,
  folders are measured after 10 minutes instead of 30.
- Copies of files that share their blocks are counted once in each folder, not only for the disk
  as a whole. Chrome leaves a copy of itself in a temporary folder each time it's killed instead
  of quit: 63 of them were 137 GB to `du`, 26 GB in Space, and really take 3.0 GB, which is what
  Space shows now. `mdif map` has a column for it ("ONCE").
- The local snapshots suggestion carries the size macOS counts as purgeable and is ranked by it,
  so 69 GB of snapshots comes first instead of seventh with no size.
- Only Time Machine's local snapshots are counted: macOS update snapshots made "5 local
  snapshots" out of 2.

### Added
- A macOS update waiting for the restart that installs it is shown with what that restart frees,
  beside purgeable space and swap, striped in the Space bar.
- Trends shows what grew and what shrank the most over the span the chart shows (24 hours,
  3 days or 2 weeks), and the Overview card covers the last 3 days instead of 24 hours.

### Changed
- Move to Trash on Minecraft's game folder (`~/Library/Application`) says it's the folder named
  "Application", not "Application Support": its path alone reads as cut short. A clean-up shows
  as busy only once you've confirmed it.

## [0.1.3] - 2026-10-23

### Added
- Delete Snapshots: when the disk is nearly full and local Time Machine snapshots keep the space
  of deleted files, the suggestion deletes them after you confirm, instead of only giving a
  command for Terminal. Backups on your backup disk aren't touched. `mdif clean` takes a snapshot
  by its name and checks it's gone afterwards. Lite still gives the command.
- A copy button beside each path on Cruft (and Space) copies the whole path, for Terminal or
  Go to Folder.

### Fixed
- Move to Trash on a forgotten folder (Minecraft's game folder, a cloud folder nothing syncs any
  more) always failed with "isn't a file": the check made right before took every folder for a
  file.
- When nothing was cleaned, the alert no longer says the disk has more free space: that was
  something else changing the disk meanwhile.

## [0.1.2] - 2026-10-22

### Added
- A release branch builds MyDiskIsFull Lite too, from the same commit, signs it for the Mac App
  Store and uploads it to App Store Connect, where it shows in TestFlight.

### Changed
- What was "comes back by itself" is named as macOS names it, each on its own line: Purgeable
  (macOS removes it when space is needed) and Swap (removed when the Mac restarts). `mdif space`
  prints them as "Of what's used: …".
- Lite says the full version is completely free, with no ads, and links to its page instead
  of the site's home page. About says no ads in both.
- Lite leaves out Disk Wear and Prevent: the App Sandbox rules out everything they do, so they
  only pointed at the full version. Its pages are ⌘1 to ⌘5.

### Fixed
- Refresh and Settings are at the toolbar's trailing edge on macOS 26 and later; 0.1.1 left
  them next to the sidebar (the window hides its title, and without it nothing pushed them over).
- With a local Time Machine snapshot on the disk, everything the scan couldn't see was counted
  as freed by itself (25 GB on a Mac with a 6 GB snapshot): most of it is macOS's own files and
  metadata, which stay, and what the snapshot holds is in purgeable already. It's counted once.
- 0.1.1 as downloaded or updated had the old kind of icon, which macOS 26 and later show small
  in a grey frame: GitHub Actions built it on macOS 15, where actool couldn't compile the
  icon. Releases are built on macOS 26 now, and stop if the icon isn't compiled.

## [0.1.1] - 2026-10-21

### Added
- MyDiskIsFull Lite, the App Store edition, runs in the App Sandbox. Its watcher runs while
  the app does (and the app opens at login if you let it); it sees the disk once you pick it in
  an Open dialog, until then watching free space only; and it keeps its own history.
  `app/app-store.sh` signs it for the Mac App Store, packages and validates it, and uploads it.
- `mdif watch --attached` exits when its standard input closes, so a watcher started by an app
  goes when the app does.
- Finished worktrees: `mdif suggest` and the app find git worktrees whose work is merged into
  the main branch (or squashed into it), with nothing uncommitted and nothing ignored that a
  build doesn't make again, and give their size and the `git worktree remove` command. An
  agent's counts once nothing happened in it for an hour, one made by hand after a week. Git
  only reads: nothing is written into the repository.
- One-click clean-ups: Remove Worktrees for finished worktrees (`git worktree remove`, after you
  confirm; their branches stay) and Move to Trash for Chrome's AI model once its policy is in
  and Chrome has quit. `mdif clean <path>…` does the same from the command line (`--dry-run`
  shows what it would do). Each path is checked again first; anything you keep, or that mdif
  doesn't suggest, is refused. Not in the App Store edition, which may only read the disk.
- The keep list: `mdif keep add <path>` (patterns with `*` and `?`), Keep It on a suggestion in
  the app, and Settings → Kept. Nothing suggests deleting, cleaning or moving what you keep, nor
  a cleanup that would take it with its folder. An incident about a kept folder still shows, with
  "you keep it" as its fix.
- The Overview shows where the space goes: one bar for the disk split by kind (apps, build
  output, developer tools, cloud copies, app data, caches, media, Mail and Messages, virtual
  machines, macOS, your files), each kind biggest first and opening to its biggest items, with
  what may not be needed marked (apps not opened in months, files unchanged for a year, build
  output, caches) and what comes back by itself. A fix shows with what it's about; the rest
  follow under More Fixes. `mdif space` measures it (a whole-disk scan, cached). The Fixes page
  is now Prevent, with the tweaks.
- Fixes show, not tell: a folder that keeps growing has bars of its size at the end of each of
  the last days and now, instead of a sentence; each clean-up says about how much it frees,
  and how old its files are on average (by size, from their modification dates).
- Delete Build Output: a Rust `target` folder, Flutter's `build`, and other build output
  that keeps growing can be deleted from the app (what `cargo clean` does), after you confirm
  and after `mdif clean` checks it again; never something you keep.
- Probably forgotten, at the top of where the space goes: the biggest of what's untouched for a
  year or more, from every kind, each saying what it is. Items say which folder holds most of
  them ("Mostly Outlook › Outlook 15 Profiles: the old Outlook's copy of your mail"), app
  containers go by the app's name ("Microsoft Office (shared)", "Voice Memos").
- What apps keep (`mdif_core::handlers`): Signal's attachments, Messages' attachments, Mail's
  mailboxes, iPhone backups, the old Outlook's mailbox, Teams' web cache, Telegram's media,
  Spotify's cache, Slack, Spotlight's processing, Android emulators and the Photos library are
  recognised in an item, each with what it is, how to make it smaller in the app or in macOS,
  and a button to open the place. It shows with the item when you click its kind on the Space
  bar (App data, Mail and Messages), past the first few if need be; Apps points to App data,
  where what apps keep is. A folder you keep gets no advice to make it smaller.
- Delete node_modules, for a project whose lockfile says what `npm install` puts back; the
  button says it downloads what isn't in npm's cache.
- Empty Trash: the Trash shows apart from what comes back by itself (it doesn't), measured
  fresh each time, with a button in the sidebar that empties it after you confirm.
- Teams' and Slack's web caches get Empty Caches: only what downloads again, while the app is
  closed; messages and sign-in stay.
- Leftovers from macOS updates: the `Relocated Items` folders in `/Users/Shared` (one per update)
  go to the Trash through Finder, which asks for the password once for all of them.
- Cloud storage: iCloud Drive, OneDrive, Google Drive, Dropbox and Box each say how to keep
  fewer files on this Mac and open the app or iCloud settings; a folder left behind when an
  account was removed or reset is flagged.
- Disk Wear, a page of its own: what apps wrote in the last day, against the disk's size, and
  the biggest writers (it was a card on Trends).
- The disk's state moved to the sidebar, on every page: the ring, the forecast in a sentence,
  what's used, the trend, what comes back by itself (with an (i) on why deleting doesn't always
  free space at once) and the Trash. The sidebar can't be hidden.
- Refresh (⌘R and the toolbar) measures everything again; while the window is open free space
  follows what you delete every few seconds, and the breakdown says when the disk changed since
  it was measured.
- Empty Caches asks which, with a checkbox for each. A kind lists up to 20 items (Show More)
  and an Everything Else row, so its rows add up.
- The App Store edition shows what it can't do as locked, with why the App Sandbox rules it out
  and the free full version, and the same clean-up as a command to paste into Terminal.
- Empty Cache: an app's or a tool's cache folder (`~/Library/Caches/<app>`, an app container's
  caches, an Electron app's `Cache`, `~/.cache/<tool>`) is emptied from the Overview, the folder
  itself kept, and Caches has one button for all of them. Not while the app is open (`mdif
  clean` says to quit it first), and never macOS's own caches or one several apps share.
- A helper process that keeps rewriting the disk is named by its app ("Safari keeps rewriting
  the disk", for WebKit's networking process), with Restart Safari's Networking: it ends the
  helper, and Safari starts a fresh one and keeps its windows. `mdif clean <the app>` does it
  only while that helper of that app is the one churning.
- Keep tidy: clean-ups the watcher does once a day, each off until you turn it on (switches
  under Prevent, `mdif tidy on <id>`): simulator runtimes not used in 60 days and the simulators
  left without one (`simctl`), a project's build output (Rust's `target`, Flutter's and Gradle's
  `build`, Swift's `.build`…) that nothing has built into or run from for 14 days, a project's
  `node_modules` nothing has installed into or run from for 14 days (put back from the lockfile),
  a Rust build's
  incremental caches no build has touched for 30 days,
  and app and tool caches of 50 MB or more that nothing has written to or read for 30 days, emptied
  while their app is closed. Every folder goes through `mdif clean`'s checks, never anything you
  keep; what each did last is shown with its switch, and what it deleted is in the watcher's
  log. `mdif tidy run --dry-run` shows what they would do now. Not in the App Store edition.
- The app stays in the Dock like any app; Settings → Show in the Dock takes it out, and then
  it's there only while one of its windows is open.
- MyDiskIsFull Lite has a LITE badge on its icon, in the menu bar, in the sidebar and in the
  menu bar, so the two editions can be told apart when both are installed.
- Cruft: your big files that nothing has opened or changed for a long time, biggest first, on a
  page of their own where you pick how big (50 MB to 10 GB) and how long (6 months to 5 years),
  each with Show in Finder, Keep It and Move to Trash (Put Back returns it). Only files in your
  own folders: not in `~/Library` or `~/Applications`, hidden folders, developer tools' folders,
  packages (apps, Photos and Final Cut libraries, virtual machines) or build output and
  dependencies, and no part of a program (a library, a `.jar`). `mdif space --json` lists them
  in `old_files` (unused for 90 days or more), from the same whole-disk scan, which now reads
  access times too; `mdif clean <file>` checks again that it's still such a file before it goes.
- The Overview is a hub: what needs attention, then the top three from each page (what frees the
  most on Space, the biggest forgotten folders and files on Cruft, what grew, what wrote the
  most, what keeps the disk from filling that isn't on yet), each with its button and See All.
  Where the space goes moved to a Space page of its own (⌘2), with More Fixes; Probably
  Forgotten moved to Cruft, as Forgotten Folders, filtered by the size and age chosen there.
- Trends is now Disk Usage, and shows how full the disk is, in % used, day by day, in layers by
  kind (macOS, snapshots and system data, apps, developer tools, build output, caches, the Trash…)
  from the whole-disk measurements, which go into the history (`strata`; `mdif forecast --series
  --json` gives them); between two the split is estimated, before the first it's faded. Disk Wear
  stacks each day's bar by the biggest writers. Disk Wear has a chart of
  what was written each day, the last 30, against the disk's size, with the day's biggest writers
  under the pointer. `mdif forecast --series --json` gives `writes_daily`: each local day's total
  and its three biggest writers.
- Minecraft's game folder says what it holds (the game, its downloads, the saved worlds by name)
  and whether Minecraft is still installed, and gets Move to Trash, which names the worlds and
  says to copy `saves` first to keep them.
- The Space page's bar is labelled like a railway map: each part has a station on the bar and a
  line in its colour to its name and size, above and below in turn, bending at 45° where labels
  move apart. Clicking a part or its name opens that kind right under the bar (its items, with
  their buttons), the other parts dimmed; clicking it again, or ✕, closes it. The kinds aren't
  listed under it any more: one at a time, the one clicked.
- The sidebar groups the pages: Overview, then Monitor (Disk Usage, Disk Wear, Disk Map) and Clean
  (Space, Cruft, Prevent); ⌘1 to ⌘7 follow it. Refresh and Settings are at the window toolbar's
  trailing edge.
- Settings is a sheet of the main window instead of a window of its own (⌘,, the toolbar's gear,
  the menu bar's Settings…): the first page lists the sections in groups (Watching and
  Notifications; What You Keep and Disk Access), with the app's own row for About & Updates on
  top, a search, and a line under each saying how it's set; a row opens its page, ‹ comes back.
  What's worth a notification and the keep list are on their pages, not in further sheets.
- The menu bar has a plain menu instead of a panel: free space, the forecast and the last day as
  text, what needs attention, Open, Check for Updates, About, Settings and Quit. The Dock icon's
  menu has Hide from Dock.
- After a clean-up the breakdown follows at once: `mdif clean` and `mdif tidy` measure again
  only the folders they changed and patch the cached scan (and its totals), instead of the app
  scanning the whole disk again.
- A cloud folder left behind (`~/Library/CloudStorage/<account> (<date>)`) gets Move to Trash,
  after you confirm; a live account's folder is never touched.
- Notification thresholds you can set (`mdif alerts`, and Settings → Notifications in the app):
  how little free space is an alert (automatic by default: 10 GB or 2% of the disk, or 1 to
  200 GB), how far ahead the forecast warns (full within 14, 3 or 1 days: fewer, later
  warnings), how much a folder must grow to be a runaway (1 GB; 100 MB to 100 GB) and a process
  must write in an hour to be wearing the disk (1 GB; 100 MB to 50 GB), and whether each kind
  notifies. What's detected still shows when its kind doesn't notify. The clauses that keep
  false alarms out (a steady fit, still growing, its share of the folder; writing steadily what
  the disk doesn't keep; a forecast that holds with any day left out) stay as they are. Kept in
  the history; the watcher reads them before each look at the folders, so a change applies
  without a restart. `mdif alerts set <key> <value>`, `mdif alerts reset`; `mdif status
  --json` has them under `alerts`, and its `floor` is the one in effect.

### Fixed
- Cleaning up no longer reads as the disk emptying. After an afternoon of clean-ups (some in
  the app, some in Finder), the forecast read free space growing 23 GB a day: three clean-ups
  in four weeks counted as a pattern, and stayed in. Now steps count as a pattern only when what
  they free fills up again in between (half of it at least), as a cache that's cleared does; a
  burst of cleaning stays a one-off, and on that history the forecast reads 14 GB a day filling.
  A clean-up done through MyDiskIsFull (`mdif clean`, a tidy-up) is also recorded (the last 200,
  for 30 days), and the forecast leaves out every change it falls in, whatever its size, even
  below the step threshold or spread over several samples, and never counts it as a pattern. The
  last hour's pace also leaves out the steps its own 5-minute samples show, so a few deletions
  don't read as the disk emptying fast on a disk whose hours swing by gigabytes.
- A folder that grew and was deleted since is no longer suggested.
- A tweak's switch could stay off after it was applied: a measurement already under way read
  the old state and put it back. The switch now shows the change at once, and a measurement
  asked for meanwhile runs once the one under way is done.
- The app could stop reading the watcher's history: waiting for an `mdif` that had already
  exited could hang for good (`Process.waitUntilExit()` from a task), and every refresh after it
  waited too. The app then said the watcher hadn't sampled for hours, and Start Watching didn't
  help, while the watcher was sampling all along.
- The disk map works where `diskutil` leaves sizes out (in the App Sandbox): the container's
  come from `statfs`, each volume's from the volume itself.

### Changed
- The icon is made in layers, as Icon Composer makes them: macOS 26 and later shape and light it
  like their own instead of showing it small in a grey frame, and earlier versions get it as
  before. `app/build.sh` compiles it with Xcode's actool (Xcode 26 or later), or falls back to
  the flat icon.
- Before a tweak asks you to install a configuration profile, the app says what a profile is
  and shows everything this one holds (one Chrome setting, for your user only) and what it
  doesn't (no certificates, accounts, VPN or remote management), what System Settings and
  Chrome will say, how to undo it, and the file itself. The profile's description in System
  Settings says the same, and `mdif tweaks apply --dry-run` prints it. A tweak waiting for its
  profile has a "Review and Install…" button.
- Profiles are installed in General → Device Management from macOS 15; the app and `mdif` name
  that pane there, and Privacy & Security → Profiles on macOS 14.
- The forecast is a distribution. With a day of history or more, a thousand futures are drawn
  from the last two weeks by blocks of the day (so builds by day and idle nights keep their
  rhythm), recent days counting more, each future with its own mix of days so the range also
  says how sure the rate is. "Full in" is the median of those futures and its range the 10th to
  90th percentile, instead of a straight line at one trend's rate with a range of slopes that
  wasn't a prediction. New in `mdif status --json` and `mdif forecast --json`:
  `forecast.method` ("simulation" or "trend"), `forecast.full_by` (the chance of being full
  within 1, 3 and 14 days), `forecast.paces` (the last hour, 24 hours and 7 days, in bytes a
  day) and `forecast.trend` (the Theil–Sen trend, which is the forecast with less than a day).
  On synthetic histories its 24-hour forecasts are better than the trend's (mean absolute error
  4.2 vs 4.4 GB, and 77% inside the 10–90 range instead of 56%). The app says how likely it
  is ("43% likely within 3 days") and Trends shows what the disk did in the last hour, 24 hours
  and 7 days, as plain amounts, cleanups left out.
- Forecast notifications need the disk more likely than not full in time, with a day and a half
  of history, and still so with any one day of it left out: one heavy day (an afternoon of
  builds, a big download) no longer raises one.
- A cleanup that comes back three times in four weeks (a weekly one) is part of the forecast;
  before, only three within two weeks counted. Gaps in the samples are spread over their hours
  when they're up to two days long (a sleeping Mac consumes nothing) and unknown when longer.

### Security
- `mdif clean` and the app's buttons refuse a folder or file reached through a link on the way
  (`~/devel/link/target` with `link` pointing elsewhere), as they already refused a link itself.

## [0.1.0] - 2026-10-20

The first release.

### Added
- Releases: a universal (Apple silicon and Intel) disk image, signed with a Developer ID,
  notarized and stapled, and the command line on its own. `app/release.sh` makes them and
  checks each step (hardened runtime, the tickets, Gatekeeper on the image as downloaded);
  `app/release.sh --upload` puts them on a draft GitHub release. The release workflow does the
  same from a `release/x.y.z` branch and attests the provenance of what it built.
- Updates with Sparkle: once a day the app reads the appcast attached to the latest GitHub
  release, and installs an update only if it carries the project's Ed25519 signature and is
  signed by the same team. "Check for Updates…" in the menu, a switch in Settings, a line in
  About. A reminder notification when an update waits behind other windows. After an update
  the app restarts the watcher, which would otherwise keep running the old `mdif`. The App
  Store edition has none of it: the App Store updates its own apps.
- `mdif map`: whole-disk map reconciled with what APFS reports in use. Uses APFS private size,
  counts clone families once, keeps cloud-only placeholders separate, and reports purgeable space,
  local Time Machine snapshots and unreadable folders.
- `mdif writers`: which of your processes write to disk, now and since they started.
- A scanner built on `getattrlistbulk` that never follows symlinks, never leaves the volume, never
  enters cloud-only folders, and disables cloud-placeholder downloads for its process.
- The plan: [docs/PLAN.md](docs/PLAN.md).
- `mdif watch`: samples free space and per-process disk writes every 5 minutes into a local
  SQLite history, decimated to 5-minute, hourly and daily points so a year stays under a few MB.
- `mdif forecast`: when the disk will be full, from a Theil–Sen trend over 14 days, 3 days and
  6 hours, with a plausible range. One-off cleanups are taken out of the trend, recurring ones
  (a sawtooth) are kept, and a recent speed-up is reported separately. Also the heaviest writers
  of the last 24 hours and what the watcher itself cost.
- `mdif agent install | uninstall | status`: the watcher as a low-priority LaunchAgent.
- The watcher measures its own CPU time and writes: samples and folder updates apart (an hour is
  12 of one and 2 of the other at the defaults), and the first folder update after a start, which
  catches up on everything changed while it wasn't running, on its own. On a busy development
  Mac that came to about 0.65 s and 0.4 MB an hour, against a budget of 1 s and 1 MB.
- An end-to-end test with real processes on a scratch APFS image (a filler, a churner, a
  read-only decoy and a one-off cleanup), and a CI job that checks the watcher's budget.
- Growth per folder (`mdif owners`). Every 30 minutes the watcher replays the FSEvents journal
  from where it left off (so time it wasn't running is covered too), re-lists only the folders
  that changed, and adds the folders of files that heavy writers keep open (FSEvents doesn't
  report a file while it is written, only when it's closed). Folders are grouped into owners:
  app containers, caches and support folders, projects with their build output and worktrees
  separate, top-level home folders. Busy folders with thousands of entries are re-listed less
  often so the watcher stays in budget. Cleanups are remembered with what came back since.
- Incidents (`mdif incidents`): a folder that keeps growing (steady fit, ≥ 1 GB and ≥ 5% of
  its size, still growing, would fill the disk within 7 days, not allowlisted) or a process
  that keeps rewriting data (≥ 1 GB in an hour, steadily, while the disk kept < 10%), each in
  one sentence. Episodes open once and close when the clauses stop holding; the agent logs new
  ones and `mdif forecast` shows open ones first, with the folders that grew most.

- Suggestions (`mdif suggest`): what to do about each cause so it stays fixed, from the
  watcher's history (open incidents, folders that grew, cleanups that refilled) and from a look
  at the disk (what a tweak would stop, and when space is tight: local Time Machine snapshots,
  swap, Docker's disk image). Incidents now end with their fix, in `mdif incidents`,
  `mdif forecast` and the agent's log. Commands are printed for you to run, with paths
  shell-quoted; a process name never goes into a command.
- Tweaks (`mdif tweaks`, `mdif tweaks apply <id> [--dry-run]`, `mdif tweaks revert <id>`):
  Apple Intelligence off, Chrome's on-device AI model off and its cache capped (as configuration
  profiles you approve in System Settings), Gradle and Homebrew keeping unused downloads for less
  long, Claude Code keeping transcripts for 14 days, and the Trash emptied after 30 days. Applying
  records what each one replaces, reverting puts it back (but keeps what you changed since), and
  `mdif tweaks` shows whether it worked: the setting still holds, the restart happened, and its
  folders shrank or grew slower than before.
- `mdif writers` names the disk image `diskimages-helper` is writing to, since those bytes are
  its clients' writes.
- Churn by `cfprefsd` is said for what it is, an app saving its settings over and over, and its
  fix names the app whose large preferences file was just rewritten.

- The app (`app/`, SwiftUI, built with `app/build.sh`). A main window with a sidebar and four
  pages, ⌘1 to ⌘4: Overview (a capacity ring and the forecast in a sentence, led by whatever
  would fill the disk soonest; what needs attention, each with its fix; the last days; the
  biggest fixes), Trends (free space with the forecast and its plausible range, the alert floor,
  cleanups, readings under the pointer; what grew and wrote most), Disk Map (a storage bar, then
  a sunburst, a treemap or a list, coloured by folder or, like a market heatmap, by each
  folder's growth in the last day; click to zoom in) and Fixes (suggestions, and the tweaks as
  switches that apply or undo after saying what they change and what you give up). The map
  keeps itself current while it's open: measured again on opening if the last map is over 30
  minutes old and every hour while it stays open, at background priority, the previous map
  showing meanwhile. Never in the background, though: one whole-disk map takes about 200 s of
  CPU, 200 times the watcher's budget for an hour. In the menu bar, a glance: free space, the
  forecast, the last three days and what needs attention, with the way into the window. The app
  joins the Dock only while a window is open, and stays in the menu bar when it starts at login.
  Settings, a first-launch welcome and an About panel with the watcher's measured cost.
  Notifications for a new incident, the forecast crossing 14, 3 and 1 days or free space under
  10 GB, and a tweak something undid, once per episode. The watcher runs from the bundle as an
  SMAppService LaunchAgent (its own label, `…mydiskisfull.watcher`) and takes over from
  `mdif agent install`.
- `app/build.sh --app-store`: an App Store edition of the app, without the tweaks and the
  per-app writes (the App Sandbox rules them out; their code isn't compiled in). Where they
  would be, it says why and links the free, open-source full version. Not sandboxed yet.
- `mdif status`: free space, the forecast, an alert level, open incidents, tweaks something undid
  and whether the watcher has Full Disk Access. With `--json` it is what the app reads; it only
  reads the history, so it takes milliseconds.
- `mdif forecast --json --series` (the free-space history), `--json` for `mdif tweaks apply` and
  `mdif tweaks revert`, and `mdif watch --log` (errors to `~/Library/Logs/MyDiskIsFull`).
- The watcher records whether it has Full Disk Access at every sample, and what each folder
  update listed (folders, entries, CPU, the biggest folders), which `mdif forecast` shows.
- `mdif status` judges a tweak it applied by the settings its record names, not by where they
  would be looked for now, so the app (without the shell's `GRADLE_USER_HOME` or
  `XDG_CONFIG_HOME`) doesn't take it for undone.
- `app/check-contract.sh`: decodes the real output of every command the app uses with the app's
  own models, in CI.

### Fixed
- The watcher was over its budget on a busy Mac: its folder updates came to about 2 s of CPU an
  hour, two thirds of it re-listing five folders (two builds' `deps`, Chrome's and Slack's disk
  caches, a log folder). A folder whose size hardly changes between listings (under a fifth of
  the slowest growth an incident can have, 16 MB a period) now waits twice, then four times as
  long to be listed again (8 hours at most for the biggest), and an update lists at most 20,000
  entries of folders it has seen before, the most overdue first. On the same journal that is
  0.5–0.8 s an hour, 0.4 s at most. What a folder grew while it waited still counts in full.
- The watcher could stop for as long as a privacy prompt stayed unanswered: without Full Disk
  Access, opening Documents, Desktop, Downloads, iCloud Drive, cloud storage, another app's
  container or another volume shows a dialog, and the open waits for it (18 minutes on the
  development Mac). The watcher and `mdif status` now leave those folders alone until they have
  Full Disk Access.
- `mdif forecast --json` printed prose when there was no history yet.
- `mdif agent install` refuses to start a second watcher next to the app's, and `mdif agent
  status` shows either.
- Modified clones were counted twice: once one copy changes it gets its own clone ID while still
  sharing most blocks. Files that may share blocks are now measured by their physical extents
  (`F_LOG2PHYS_EXT`), so shared blocks count once; files whose layout can't be read are reported
  as an explicit uncertainty instead.
- Hard links were counted once per name. A hard-linked file now counts once, and its space is only
  reclaimable when all its links are inside the scanned folder ("linked out" otherwise).
- Small sparse files were under-counted: APFS reserves their whole length while their private
  size covers only what was written. They are counted at their allocated size.
- The forecast weighted the last day 12× more than older days because recent history is kept at
  5-minute resolution and older history hourly, so compaction alone could change it (1.1 →
  10 GB/day in one case). Each window is now resampled evenly in time before fitting.
- Watching a path that isn't valid UTF-8 with FSEvents aborted the process; it is now an error.

### Security
- File, folder and process names are printed with control characters and bidi overrides escaped
  (`\u{1b}`), so a crafted file name in a scanned folder can't inject terminal escape sequences.

[0.1.10]: https://github.com/lgibelli/mydiskisfull/releases/tag/v0.1.10
[0.1.9]: https://github.com/lgibelli/mydiskisfull/releases/tag/v0.1.9
[0.1.8]: https://github.com/lgibelli/mydiskisfull/releases/tag/v0.1.8
[0.1.7]: https://github.com/lgibelli/mydiskisfull/releases/tag/v0.1.7
[0.1.6]: https://github.com/lgibelli/mydiskisfull/releases/tag/v0.1.6
[0.1.5]: https://github.com/lgibelli/mydiskisfull/releases/tag/v0.1.5
[0.1.4]: https://github.com/lgibelli/mydiskisfull/releases/tag/v0.1.4
[0.1.3]: https://github.com/lgibelli/mydiskisfull/releases/tag/v0.1.3
[0.1.2]: https://github.com/lgibelli/mydiskisfull/releases/tag/v0.1.2
[0.1.1]: https://github.com/lgibelli/mydiskisfull/releases/tag/v0.1.1
[0.1.0]: https://github.com/lgibelli/mydiskisfull/releases/tag/v0.1.0
