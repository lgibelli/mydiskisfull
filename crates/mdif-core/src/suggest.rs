//! Suggestions: for each thing that fills the disk, what keeps it from
//! coming back.
//!
//! Every cause the watcher can point at maps to a fix: a runaway folder or
//! process, a folder that grew, a cleanup that refilled, or something on the
//! disk now (an AI model, old snapshots, swap). The fix is a tweak when a
//! setting can stop it, otherwise the command to run or the steps to take
//! in the app, or the advice to leave it alone when it rebuilds itself.
//! Deleting something once is never the whole answer.
//!
//! Commands are printed for the user to run, never run here. Paths in them
//! are shell-quoted, since a folder name can contain anything.
//!
//! Nothing here suggests deleting, cleaning or moving what you keep
//! ([`Keep`]), nor a command that would delete it with the folder it is in.

use std::path::{Component, Path, PathBuf};

use anyhow::Result;
use serde::Serialize;

use crate::clean::{self, Action};
use crate::forecast::{self, DAY, HOUR, Params};
use crate::incidents::{Incident, Kind};
use crate::keep::Keep;
use crate::owners::{self, ARTIFACTS};
use crate::store::Store;
use crate::tweaks::{self, After, CATALOGUE, CHROME_MODEL, Status};
use crate::units::bytes;
use crate::worktrees::{self, Finished};
use crate::{apfs, handlers, scan};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", content = "detail", rename_all = "lowercase")]
pub enum Fix {
    /// A tweak from the catalogue.
    Tweak(&'static str),
    /// A command to run once, and what to know first.
    Run { command: String, note: String },
    /// What to change in an app or in System Settings.
    Steps(String),
    /// Nothing worth doing by hand: it refills by itself.
    Leave(String),
}

impl Fix {
    /// The fix as one line, to print under its cause.
    pub fn line(&self) -> String {
        match self {
            Fix::Tweak(id) => {
                let title = tweaks::find(id).map_or(*id, |t| t.title);
                format!("{title} (`mdif tweaks apply {id}`).")
            }
            Fix::Run { command, note } => format!("`{command}`. {note}"),
            Fix::Steps(s) | Fix::Leave(s) => s.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Suggestion {
    /// The cause, in one sentence with its evidence.
    pub cause: String,
    pub fix: Fix,
    /// Space it concerns now, when measured.
    pub space: Option<u64>,
    /// How fast it grows, bytes a day, when known.
    pub per_day: Option<f64>,
    /// The file or folder it would delete, clean or move, for keeping it
    /// instead (`mdif keep add`).
    pub path: Option<String>,
    /// A clean-up MyDiskIsFull can do itself when asked (`mdif clean`).
    pub action: Option<Action>,
    /// A short title for the app, when the cause doesn't start with one
    /// ("Safari keeps rewriting the disk").
    pub title: Option<String>,
    #[serde(flatten)]
    pub measured: Measured,
    /// Incidents come first, then what was measured, biggest first.
    #[serde(skip)]
    rank: (u8, u64),
    #[serde(skip)]
    key: String,
}

/// What measuring a suggestion's folder found, for the app to show.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Measured {
    /// Bytes the fix frees, an estimate: the private size of what it
    /// deletes (what goes to the Trash, once it's emptied).
    pub frees: Option<u64>,
    /// Seconds since the files in the folder were last modified, on
    /// average, each weighted by its size.
    pub age: Option<i64>,
    /// The folder's size a day apart, as far back as the history goes
    /// (three days at most), oldest first, then now.
    pub sizes: Vec<SizePoint>,
    /// A folder the watcher follows, whose growth the history knows.
    #[serde(skip)]
    followed: bool,
    /// The growth the suggestion is about, when it's about that.
    #[serde(skip)]
    grown: Option<Grown>,
}

/// How much a folder grew, and over how many seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Grown {
    bytes: u64,
    span: i64,
}

impl Grown {
    fn per_day(&self) -> f64 {
        self.bytes as f64 * DAY as f64 / self.span.max(1) as f64
    }

    /// The cause, for the folder shown as `name`.
    fn cause(&self, name: &str) -> String {
        format!(
            "{name} grew {} in the last {} ({} a day).",
            bytes(self.bytes),
            ago(self.span),
            bytes(self.per_day() as u64)
        )
    }

    fn rank(&self) -> (u8, u64) {
        (1, u64::MAX - (self.per_day() * 30.0) as u64)
    }
}

impl Measured {
    fn followed(followed: bool) -> Measured {
        Measured {
            followed,
            ..Measured::default()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SizePoint {
    pub ts: i64,
    /// Allocated bytes.
    pub bytes: u64,
}

const GB: u64 = 1_000_000_000;
/// How long a restarted helper is watched before it's offered again: the
/// churn window, after which its writes are all from after the restart.
const RESTART_WATCH: i64 = HOUR;

/// Where `mdif clean` notes when it restarted `helper`.
pub fn restarted_key(helper: &str) -> String {
    format!("restarted:{helper}")
}
/// Finished worktrees of a project are suggested once they take this much.
const WORKTREES_FROM: u64 = 500_000_000;

/// Whether Google's caches folder holds only Chrome's (Chrome, its Beta,
/// Canary), not Android Studio's. One that can't be listed counts as
/// Chrome's, the usual case.
fn only_chrome(dir: &Path) -> bool {
    std::fs::read_dir(dir).map_or(true, |entries| {
        entries.flatten().all(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name.starts_with("Chrome")
                || name.starts_with('.')
                || !e.file_type().is_ok_and(|t| t.is_dir())
        })
    })
}

/// What an app's handler says of `rel` (from the home folder), as Where the
/// space goes says it: the folder is one a handler knows, or holds one. Apps
/// share the group containers (Office's holds Outlook's mail, and more), so
/// there only the folder itself counts.
fn from_handler(rel: &Path, home: &Path) -> Option<String> {
    if let Some(h) = handlers::find(rel) {
        return Some(format!("{} {}", h.what, h.how));
    }
    if rel.starts_with("Library/Group Containers") {
        return None;
    }
    let there = |p: &Path| {
        let p = home.join(p);
        crate::privacy::may_open(&p) && p.is_dir()
    };
    let mut held = handlers::inside(rel).filter(|(_, p)| there(p));
    let (h, _) = held.next()?;
    // Several apps' folders in it: whose grew isn't known.
    if held.next().is_some() {
        return None;
    }
    Some(format!("It holds {}. {} {}", h.title, h.what, h.how))
}

/// The fix for growth in `owner`, a folder from [`owners::Rules`].
pub fn for_folder(owner: &Path, home: &Path) -> Fix {
    let name = owner
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if let Ok(rel) = owner.strip_prefix(home) {
        let r = rel.to_string_lossy();
        let lower = r.to_lowercase();
        match r.as_ref() {
            "Library/Application Support/Google" if home.join(CHROME_MODEL).exists() => {
                return Fix::Tweak("chrome-ai-model");
            }
            // Google's caches hold Android Studio's too: Chrome's tweak
            // only when Chrome's is all there is.
            "Library/Caches/Google" if only_chrome(owner) => return Fix::Tweak("chrome-cache"),
            "Library/Caches/com.google.Chrome" => return Fix::Tweak("chrome-cache"),
            ".gradle" => return Fix::Tweak("gradle-caches"),
            ".claude" => return Fix::Tweak("claude-transcripts"),
            "Library/Caches/Homebrew" => return Fix::Tweak("homebrew-downloads"),
            ".Trash" => return Fix::Tweak("trash-auto-empty"),
            "Library/Messages" => return Fix::Steps(MESSAGES.into()),
            _ => {}
        }
        // Owners here are two levels down (`CoreSimulator/Devices`, `Xcode/DerivedData`).
        if r.starts_with("Library/Developer/CoreSimulator") {
            return Fix::Run {
                command: "xcrun simctl delete unavailable".into(),
                note: "Removes simulators of runtimes no longer installed; Xcode → Settings → \
                       Components lists the runtimes themselves."
                    .into(),
            };
        }
        if r.starts_with("Library/Developer/Xcode") {
            return Fix::Steps(XCODE.into());
        }
        // The backups an iPhone's WhatsApp makes; the Mac app's own chats
        // are in its container, which a handler knows.
        if r.starts_with("Library/Mobile Documents/") && lower.contains("whatsapp") {
            return Fix::Steps(WHATSAPP.into());
        }
        if r.starts_with("Library/Containers/com.docker.docker")
            || r.starts_with("Library/Group Containers/group.com.docker")
        {
            return docker();
        }
        if r.starts_with("Pictures/") && name.ends_with(".photoslibrary") {
            return Fix::Steps(PHOTOS.into());
        }
        if r.starts_with("Library/Mobile Documents") {
            return Fix::Steps(ICLOUD.into());
        }
        if r.starts_with("Library/CloudStorage/") {
            return Fix::Steps(format!(
                "{name} keeps a local copy of what you open or pin. In Finder, Control-click \
                 the folders you don't need offline and choose Free Up Space (they stay in the \
                 cloud, and download again when opened)."
            ));
        }
        if let Some(steps) = from_handler(rel, home) {
            return Fix::Steps(steps);
        }
        if r.starts_with("Library/Logs/") {
            return Fix::Steps(format!(
                "{name} is writing a lot of logs. A debug log level left on, or something \
                 failing over and over, is the usual cause; look in its settings, or restart it."
            ));
        }
        if r.starts_with("Library/Caches/") {
            return Fix::Leave(CACHE.into());
        }
    }
    let parts: Vec<&str> = owner
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => s.to_str(),
            _ => None,
        })
        .collect();
    if parts.windows(2).any(|w| w == [".claude", "worktrees"]) {
        return Fix::Steps(WORKTREE.into());
    }
    // Right in the home folder it's a folder of yours (`~/build`), not a
    // project's output; nor anywhere outside a project in a code folder.
    let dotnet = || owners::dotnet_output(&name) && clean::build_output(owner);
    if (ARTIFACTS.contains(&name.as_str()) || dotnet())
        && clean::in_a_project(owner, home)
        && let Some(project) = owner.parent()
        && !clean::built_in_home(owner, home)
    {
        return artifact(&name, project);
    }
    // vc/<id>/{C,T,X}/<app>: macOS's per-user caches and temporary files.
    if let Some(i) = parts
        .windows(3)
        .position(|w| w == ["private", "var", "folders"])
    {
        match parts.get(i + 5) {
            Some(&"C") => return Fix::Leave(CACHE.into()),
            Some(&"T") => {
                return Fix::Steps(format!(
                    "Temporary files of {name}. Quitting it usually deletes them, and a \
                     restart clears what's left."
                ));
            }
            _ => {}
        }
    }
    if owner == Path::new("/private/var/vm") {
        return Fix::Steps(SWAP.into());
    }
    // `mdif writers` isn't there on Windows (yet): what can be done is by hand.
    if cfg!(windows) {
        if ["pagefile.sys", "swapfile.sys"]
            .iter()
            .any(|f| name.eq_ignore_ascii_case(f))
        {
            return Fix::Steps(PAGE_FILE.into());
        }
        let temp = parts
            .windows(3)
            .any(|w| w[0] == "AppData" && w[1] == "Local" && w[2].eq_ignore_ascii_case("Temp"));
        // A file directly in the profile folder or a drive's root is an owner
        // of its own (no privacy prompt on Windows to look).
        return Fix::Steps(if temp {
            "Temporary files. Settings → System → Storage → Temporary files removes what \
             isn't in use, and Storage Sense can do it on a schedule; a program that keeps \
             filling it is the one to look at."
                .to_string()
        } else if owner.is_file() {
            format!(
                "{name} keeps growing. The program writing it may have a setting for how big it \
                 gets (a log level, a cache size), or it is failing and writing the same thing \
                 over and over; closing it stops that for now."
            )
        } else {
            format!(
                "Open {name} and see what is growing in it. The program that keeps it may have \
                 a setting for how much it holds, or something it keeps writing because it is \
                 failing."
            )
        });
    }
    Fix::Steps(
        "`mdif writers` shows which processes write the most; the app behind it may have a \
         setting for how much it keeps."
            .into(),
    )
}

/// The fix for a process that keeps rewriting data it doesn't keep.
pub fn for_process(name: &str, home: &Path) -> Fix {
    if name == "cfprefsd" {
        return prefs_churn(home, std::time::SystemTime::now());
    }
    // Only names we know go into a command: the name comes from the process
    // table, and anything could be in it.
    let app = match name {
        "OneDrive" | "OneDrive File Provider" | "OneDriveStandaloneUpdater" => Some("OneDrive"),
        "Dropbox" => Some("Dropbox"),
        "Google Drive" => Some("Google Drive"),
        _ => None,
    };
    if let Some(app) = app {
        return Fix::Run {
            command: format!("osascript -e 'quit app \"{app}\"'; sleep 5; open -a '{app}'"),
            note: format!(
                "A sync that is stuck usually starts over cleanly. If the writes come back, \
                 sign out of {app} and in again."
            ),
        };
    }
    if matches!(name, "bird" | "cloudd" | "fileproviderd") {
        return Fix::Steps(
            "iCloud's sync is stuck on something. A restart usually clears it; if not, sign \
             out of iCloud and in again."
                .into(),
        );
    }
    if let Some(app) = crate::clean::helper(name) {
        let app = crate::text::printable(&app.name).into_owned();
        return Fix::Steps(format!(
            "It's {app}'s helper ({}). Restarting it usually stops this, and {app} keeps its \
             windows. If it starts again, quit and reopen {app}.",
            crate::text::printable(name)
        ));
    }
    Fix::Steps(format!(
        "Quit and reopen {}. If it starts again, something in it is stuck (a sync, a log \
         level, a crash loop): look at its settings or logs.",
        crate::text::printable(name)
    ))
}

/// cfprefsd saves preferences for other apps, so its churn is an app saving
/// its settings over and over, each save rewriting the whole file. The
/// biggest preferences file rewritten in the last two minutes is the likely
/// one (on the Mac this was found on, a 2.8 MB file every few seconds).
fn prefs_churn(home: &Path, now: std::time::SystemTime) -> Fix {
    let mut dirs = vec![home.join("Library/Preferences")];
    for (root, sub) in [
        ("Library/Containers", "Data/Library/Preferences"),
        ("Library/Group Containers", "Library/Preferences"),
    ] {
        if let Ok(rd) = std::fs::read_dir(home.join(root)) {
            dirs.extend(rd.flatten().map(|e| e.path().join(sub)));
        }
    }
    let recent = std::time::Duration::from_secs(120);
    let busiest = dirs
        .iter()
        .filter(|d| crate::privacy::may_open(d))
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|rd| rd.flatten())
        .filter(|e| e.path().extension().is_some_and(|x| x == "plist"))
        .filter_map(|e| {
            // Some containers link to the shared file; count it there.
            let m = std::fs::symlink_metadata(e.path()).ok()?;
            let age = now.duration_since(m.modified().ok()?).unwrap_or_default();
            (m.is_file() && age < recent).then(|| (m.len(), e.path()))
        })
        .max();
    match busiest {
        Some((size, path)) if size >= 100_000 => {
            let domain = path
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            Fix::Steps(format!(
                "cfprefsd saves settings for other apps. The likely one here is {domain}: its \
                 settings file ({}) was just rewritten, and every save rewrites all of it. \
                 Quit that app when you don't need it, and tell its developer.",
                bytes(size)
            ))
        }
        _ => Fix::Steps(
            "cfprefsd saves settings for other apps, so one of them is saving its settings \
             over and over. The file that changes most often names it: \
             `ls -lt ~/Library/Preferences ~/Library/Containers/*/Data/Library/Preferences | \
             head`."
                .into(),
        ),
    }
}

pub fn for_incident(i: &Incident, home: &Path, keep: &Keep) -> Fix {
    match i.kind {
        Kind::Growth => {
            let path = Path::new(&i.subject);
            let fix = settled(for_folder(path, home), home);
            kept(&fix, path, keep).unwrap_or(fix)
        }
        Kind::Churn => settled(for_process(&i.subject, home), home),
    }
}

/// What a fix for `path` becomes because of what you keep, or `None` when
/// that changes nothing: nothing suggests deleting what you keep, and no
/// cleanup deletes a folder with something kept inside it. (An incident is
/// shown anyway, with this instead; a suggestion is dropped.)
fn kept(fix: &Fix, path: &Path, keep: &Keep) -> Option<Fix> {
    let quoted = |e: &str| crate::text::printable(e).into_owned();
    if let Some(entry) = keep.covering(path) {
        return Some(Fix::Leave(format!(
            "You keep it ({}), so nothing here suggests deleting it.{}",
            quoted(entry),
            if cfg!(target_os = "macos") {
                " `mdif suggest` lists what else could go."
            } else {
                ""
            }
        )));
    }
    match fix {
        Fix::Run { .. } | Fix::Tweak(_) => keep.inside(path).map(|entry| {
            Fix::Steps(format!(
                "You keep {}, inside it, and its usual cleanup would delete that too: clear the \
                 rest by hand, or leave it.",
                quoted(entry)
            ))
        }),
        Fix::Steps(_) | Fix::Leave(_) => None,
    }
}

/// `fix`, unless it is a tweak that is already applied or waiting for
/// approval: then what to do about that instead.
pub fn settled(fix: Fix, home: &Path) -> Fix {
    settled_on(fix, home, tweaks::supported_here())
}

/// [`settled`], for an OS where tweaks are (`supported`) or aren't yet: then
/// there is no command to offer, only what the tweak would change.
fn settled_on(fix: Fix, home: &Path, supported: bool) -> Fix {
    let Fix::Tweak(id) = fix else {
        return fix;
    };
    let Some(t) = tweaks::find(id) else {
        return fix;
    };
    if !supported {
        return Fix::Steps(format!(
            "\"{}\": MyDiskIsFull can't change that setting on this operating system yet.",
            t.title
        ));
    }
    match t.status(home) {
        Ok(Status::Applied) => Fix::Steps(format!(
            "\"{}\" is already applied; `mdif tweaks` shows whether it is working.",
            t.title
        )),
        Ok(Status::Pending) => Fix::Steps(format!(
            "\"{}\" is waiting for you to install its profile in System Settings → {}.",
            t.title,
            crate::profile::settings_place()
        )),
        _ => fix,
    }
}

/// Everything worth doing now, most useful first: from the watcher's
/// history when there is one, and from a look at the disk.
pub fn gather(
    home: &Path,
    volume: &Path,
    store: Option<&Store>,
    keep: &Keep,
    now: i64,
) -> Result<Vec<Suggestion>> {
    crate::os::fs::forbid_dataless_materialization()?;
    let st = crate::os::fs::statfs(volume)?;
    let mut tight = st.avail * 100 < st.total * 15;
    let mut out = Vec::new();

    if let Some(store) = store {
        let pts = store.space_since(&st.history_key(), now - 400 * DAY)?;
        let f = forecast::forecast(&pts, &Params::default());
        tight |= f
            .as_ref()
            .and_then(|f| f.full_in.as_ref())
            .is_some_and(|fi| fi.days < 30.0);
        from_history(store, home, now, &mut out)?;
    }
    // The tweaks' catalogue, local snapshots, swap, Docker's disk image and
    // what updates leave in /Users/Shared are a Mac's: on Windows, what the
    // watcher found and finished worktrees, so far.
    let mac = cfg!(target_os = "macos");
    if mac {
        from_tweaks(store, home, now, tight, keep, &mut out);
    }
    if mac && tight {
        from_system(home, &st.mount_point, st.avail, &mut out);
    }
    from_worktrees(home, store, now, keep, &mut out);
    if mac {
        from_leftovers(keep, &mut out);
    }
    out.retain(|s| {
        s.path
            .as_deref()
            .is_none_or(|p| kept(&s.fix, Path::new(p), keep).is_none())
    });

    out.sort_by(|a, b| a.rank.cmp(&b.rank).then(b.space.cmp(&a.space)));
    let mut seen = std::collections::HashSet::new();
    out.retain(|s| seen.insert(s.key.clone()));
    measure_folders(&mut out, home, store, keep, now);
    Ok(out)
}

/// A folder measured for a suggestion, and when.
#[derive(Debug, Clone, Copy, Serialize, serde::Deserialize)]
struct FolderSize {
    measured: i64,
    allocated: u64,
    private: u64,
    /// When its bytes were last modified, on average.
    mtime: Option<i64>,
    /// Some of it couldn't be read: it holds more than this.
    #[serde(default)]
    partial: bool,
}

/// The history's record of [`FolderSize`]s, for the folders suggested last.
const FOLDER_SIZES: &str = "folder_sizes";
/// How long a measurement stands: these folders are growing, and the app
/// asks for suggestions every ten minutes while someone looks.
const FOLDER_FRESH: i64 = 30 * 60;

/// Measures the folders of suggestions about one the watcher follows, or
/// one the fix deletes or moves to the Trash: what doing it frees, how old
/// the files are, and for a followed one its size each day back. Build
/// output gets a button that deletes it, unless something kept is in it.
///
/// A folder can't have grown by more than it holds. The history can say it
/// did: what's deleted from a folder the watcher hadn't listed since it
/// started isn't known to it. Then it grew by what it holds at most, and
/// one emptied since isn't suggested any more.
fn measure_folders(
    out: &mut Vec<Suggestion>,
    home: &Path,
    store: Option<&Store>,
    keep: &Keep,
    now: i64,
) {
    let known: std::collections::HashMap<PathBuf, FolderSize> = store
        .and_then(|s| s.meta(FOLDER_SIZES).ok().flatten())
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default();
    let mut used: std::collections::HashMap<PathBuf, FolderSize> = Default::default();
    // How far back the history goes.
    let first = store
        .and_then(|s| s.sample_times(now - 3 * DAY - HOUR).ok())
        .and_then(|t| t.first().copied());
    let opts = scan::Options {
        max_depth: 0,
        min_node: u64::MAX,
        big_files: None,
    };
    for s in out.iter_mut() {
        let Some(path) = s.path.clone().map(PathBuf::from) else {
            continue;
        };
        let kind = s.action.as_ref().map(|a| a.kind);
        let build = kind.is_none()
            && !clean::built_in_home(&path, home)
            && clean::in_a_project(&path, home)
            && clean::build_output(&path);
        let trash = kind == Some("trash");
        if !(s.measured.followed || build || trash) {
            continue;
        }
        let fresh = |k: &&FolderSize| now - k.measured < FOLDER_FRESH;
        let size = match used.get(&path).or_else(|| known.get(&path).filter(fresh)) {
            Some(k) => *k,
            None => {
                let Ok(t) = scan::scan(&path, &opts).map(|s| s.root.totals) else {
                    continue;
                };
                FolderSize {
                    measured: now,
                    allocated: t.allocated,
                    private: t.private,
                    mtime: t.mean_mtime(),
                    partial: t.unreadable_dirs > 0,
                }
            }
        };
        used.insert(path.clone(), size);
        s.measured.age = size.mtime.map(|m| (now - m).max(0));
        if let Some(g) = &mut s.measured.grown
            && !size.partial
            && size.allocated < g.bytes
        {
            g.bytes = size.allocated;
            s.cause = g.cause(&display(&path, home));
            s.per_day = Some(g.per_day());
            s.rank = g.rank();
        }
        if s.measured.followed
            && let Some(store) = store
        {
            let owner = path.to_string_lossy();
            s.measured.sizes =
                size_points(store, &owner, size.allocated, now, first).unwrap_or_default();
        }
        let delete = build && !keep.touches(&path);
        if delete {
            s.action = Some(Action {
                kind: "delete",
                done: None,
                label: "Delete Build Output".into(),
                paths: vec![path.to_string_lossy().into_owned()],
                confirm: Some(format!(
                    "Delete {}? {} on disk. It's deleted, not moved to the Trash; the next \
                     build makes it again.",
                    display(&path, home),
                    bytes(size.allocated)
                )),
                safe: true,
                ..Default::default()
            });
        }
        if delete || trash {
            s.measured.frees = Some(size.private);
        }
    }
    let changed = used.len() != known.len()
        || used
            .iter()
            .any(|(p, s)| known.get(p).is_none_or(|k| k.measured != s.measured));
    if changed && let (Some(store), Ok(v)) = (store, serde_json::to_string(&used)) {
        // Only a cache: measured again next time if it can't be saved.
        let _ = store.set_meta(FOLDER_SIZES, &v);
    }
    out.retain(|s| s.measured.grown.is_none_or(|g| g.bytes >= GB));
    out.sort_by(|a, b| a.rank.cmp(&b.rank).then(b.space.cmp(&a.space)));
}

/// `owner`'s size a whole day back, two and three, as far as the history
/// covers (`first` is its first sample), then now (`bytes`): what it is now
/// less what it grew since.
fn size_points(
    store: &Store,
    owner: &str,
    bytes: u64,
    now: i64,
    first: Option<i64>,
) -> Result<Vec<SizePoint>> {
    let Some(first) = first else {
        return Ok(Vec::new());
    };
    let grew = store.growth_of(owner, now - 3 * DAY)?;
    let mut out: Vec<SizePoint> = (1..=3)
        .rev()
        .map(|back| now - back * DAY)
        .filter(|&at| at >= first)
        .map(|at| {
            let since: i64 = grew.iter().filter(|(ts, _)| *ts > at).map(|(_, b)| b).sum();
            SizePoint {
                ts: at,
                bytes: (bytes as i64 - since).max(0) as u64,
            }
        })
        .collect();
    out.push(SizePoint { ts: now, bytes });
    Ok(out)
}

fn from_history(store: &Store, home: &Path, now: i64, out: &mut Vec<Suggestion>) -> Result<()> {
    let show = |p: &str| display(Path::new(p), home);
    for e in store.incidents_since(now)? {
        if e.closed.is_some() {
            continue;
        }
        let i = &e.incident;
        // What you keep is dropped with the rest, below.
        let fix = for_incident(i, home, &Keep::default());
        // A helper that churns is named by its app, which can restart it.
        let helper = (i.kind == Kind::Churn)
            .then(|| crate::clean::helper(&i.subject))
            .flatten();
        // Restarted lately: the watcher needs its window to tell whether
        // that worked, and until then the button would do nothing more.
        let restarted = store
            .meta(&restarted_key(&i.subject))?
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|&t| now - t < RESTART_WATCH);
        out.push(Suggestion {
            cause: i.sentence(Some(home)),
            key: key_for(&fix, &i.subject),
            fix,
            space: i.size,
            per_day: Some(i.per_day),
            path: (i.kind == Kind::Growth).then(|| i.subject.clone()),
            action: helper.as_ref().map(|a| Action {
                done: restarted,
                ..crate::clean::restart_action(&i.subject, a)
            }),
            title: helper
                .as_ref()
                .map(|a| format!("{} keeps rewriting the disk", a.name)),
            measured: Measured::followed(i.kind == Kind::Growth),
            rank: (0, 0),
        });
    }

    // What grew, over the time the watcher has been watching (up to a week).
    let first = store.sample_times(now - 7 * DAY)?.first().copied();
    if let Some(first) = first.filter(|&t| now - t >= 6 * HOUR) {
        let span = now - first;
        for (owner, grown) in store.growth_since(first)?.into_iter().take(8) {
            if grown < GB as i64 {
                break;
            }
            // Deleted since: nothing left to do. (Only looked at where that
            // can't show a privacy prompt.)
            let gone = crate::privacy::may_open(Path::new(&owner))
                && matches!(std::fs::symlink_metadata(&owner),
                            Err(e) if e.kind() == std::io::ErrorKind::NotFound);
            if gone {
                continue;
            }
            let fix = settled(for_folder(Path::new(&owner), home), home);
            let grown = Grown {
                bytes: grown as u64,
                span,
            };
            out.push(Suggestion {
                cause: grown.cause(&show(&owner)),
                key: key_for(&fix, &owner),
                fix,
                space: None,
                per_day: Some(grown.per_day()),
                path: Some(owner.clone()),
                action: None,
                title: None,
                measured: Measured {
                    grown: Some(grown),
                    ..Measured::followed(true)
                },
                rank: grown.rank(),
            });
        }
    }

    // Cleanups that came back.
    for r in owners::regrowth(&store.growth_series(now - 30 * DAY)?, GB) {
        if r.share() < 0.5 {
            continue;
        }
        let fix = match settled(for_folder(Path::new(&r.owner), home), home) {
            Fix::Steps(s) if s.starts_with("`mdif writers`") => Fix::Leave(
                "It refills by itself: leave it, or cap it in the app that writes it.".into(),
            ),
            f => f,
        };
        out.push(Suggestion {
            cause: format!(
                "{} was cleared of {} {} ago and {} came back since: clearing it by hand \
                 doesn't last.",
                show(&r.owner),
                bytes(r.freed),
                ago(now - r.at),
                bytes(r.back.max(0) as u64)
            ),
            key: key_for(&fix, &r.owner),
            fix,
            space: Some(r.back.max(0) as u64),
            per_day: None,
            path: Some(r.owner.clone()),
            action: None,
            title: Some(format!("{} fills up again", name_of(&r.owner))),
            measured: Measured::followed(true),
            rank: (1, u64::MAX - r.back.max(0) as u64),
        });
    }
    Ok(())
}

/// Tweaks that would help, judged by what their folders hold now (one with
/// nothing to measure, like Apple Intelligence, only when space is tight),
/// and applied ones that still need something or were undone.
fn from_tweaks(
    store: Option<&Store>,
    home: &Path,
    now: i64,
    tight: bool,
    keep: &Keep,
    out: &mut Vec<Suggestion>,
) {
    for t in CATALOGUE {
        // A setting that can't be read is no reason to fail the rest.
        let Ok(status) = t.status(home) else {
            continue;
        };
        let check = store.and_then(|s| t.check(home, s, now).ok().flatten());
        // Applied here: judged by what it recorded ([`tweaks::Tweak::check`]).
        let status = check.as_ref().map_or(status, |c| c.status);
        let size = check
            .as_ref()
            .and_then(|c| c.size_now())
            .or_else(|| t.size(home));
        let mut push =
            |title: String, cause: String, fix: Fix, path: Option<PathBuf>, rank: (u8, u64)| {
                // The one with a path is Chrome's model, left behind once its
                // tweak is in: `mdif clean` moves it to the Trash.
                let action = path.as_ref().map(|p| Action {
                    kind: "trash",
                    done: None,
                    label: "Move to Trash".into(),
                    paths: vec![p.to_string_lossy().into_owned()],
                    confirm: None,
                    ..Default::default()
                });
                out.push(Suggestion {
                    cause,
                    fix,
                    space: size,
                    per_day: None,
                    path: path.map(|p| p.to_string_lossy().into_owned()),
                    action,
                    title: Some(title),
                    measured: Measured::default(),
                    rank,
                    key: format!("tweak:{}", t.id),
                })
            };
        match status {
            Status::Absent(_) => {}
            // A tweak clears out what it is about: not what you keep.
            Status::NotApplied | Status::Partial
                if t.targets(home).iter().any(|p| keep.touches(p)) => {}
            Status::NotApplied | Status::Partial => {
                if let Some(c) = &check {
                    push(
                        format!("Undone: {}", t.title),
                        format!(
                            "\"{}\" was applied {} ago and has been undone since, by an update \
                             or by the app itself.",
                            t.title,
                            ago(now - c.applied)
                        ),
                        Fix::Tweak(t.id),
                        None,
                        (1, 0),
                    );
                    continue;
                }
                let measured = !t.targets(home).is_empty();
                if (measured && size.is_none_or(|s| s < t.suggest_from)) || (!measured && !tight) {
                    continue;
                }
                let cause = match size {
                    Some(s) if measured => {
                        format!("{}. {}", t.takes(s), t.why)
                    }
                    _ => t.why.to_string(),
                };
                let rank = size.map_or((2, 0), |s| (1, u64::MAX - s));
                push(t.title.to_string(), cause, Fix::Tweak(t.id), None, rank);
            }
            Status::Pending => {
                let app = match t.after {
                    After::Approve(app) => app,
                    _ => "the app",
                };
                push(
                    format!("Waiting for approval: {}", t.title),
                    format!("\"{}\" is waiting for your approval.", t.title),
                    Fix::Steps(format!(
                        "In System Settings → {}, install the MyDiskIsFull profile, then quit \
                         and reopen {app}.",
                        crate::profile::settings_place()
                    )),
                    None,
                    (1, 0),
                );
            }
            Status::Applied => {
                if check.as_ref().is_some_and(|c| c.restart_pending) {
                    push(
                        format!("After a restart: {}", t.title),
                        format!("\"{}\" takes effect after a restart.", t.title),
                        Fix::Steps("Restart the Mac when it suits you.".into()),
                        None,
                        (2, 0),
                    );
                } else if t.id == "chrome-ai-model" && size.is_some_and(|s| s >= GB) {
                    let dir = home.join(CHROME_MODEL);
                    push(
                        "Chrome's leftover AI model".into(),
                        format!(
                            "Chrome no longer downloads its AI model, but the copy it has \
                             still takes {}.",
                            bytes(size.unwrap_or(0))
                        ),
                        Fix::Run {
                            command: format!("rm -rf {}", shell_quote(&dir)),
                            note: "Quit Chrome first. The policy keeps it from coming back.".into(),
                        },
                        Some(dir.clone()),
                        (1, u64::MAX - size.unwrap_or(0)),
                    );
                }
            }
        }
    }
}

/// What macOS updates moved aside in `/Users/Shared`, one folder per update:
/// clutter more than space, and nothing reads it again. Always, not only
/// when space is tight.
fn from_leftovers(keep: &Keep, out: &mut Vec<Suggestion>) {
    // Not what you keep: `mdif clean` would refuse it.
    let relocated: Vec<PathBuf> = clean::relocated_in(Path::new(clean::SHARED))
        .into_iter()
        .filter(|p| !keep.touches(p))
        .collect();
    if !relocated.is_empty() {
        let size: u64 = relocated.iter().filter_map(|p| scan::size_of(p)).sum();
        let oldest = relocated
            .first()
            .and_then(|p| std::fs::symlink_metadata(p).ok()?.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| crate::space::civil(d.as_secs() as i64).0);
        let n = relocated.len();
        out.push(Suggestion {
            cause: format!(
                "{n} folder{} of files macOS updates moved aside {} in /Users/Shared{}.",
                if n == 1 { "" } else { "s" },
                if n == 1 { "is" } else { "are" },
                oldest.map_or(String::new(), |y| format!(", the oldest from {y}"))
            ),
            fix: Fix::Steps(RELOCATED.into()),
            space: Some(size),
            per_day: None,
            path: Some(clean::SHARED.into()),
            action: Some(Action {
                kind: "finder-trash",
                label: format!("Move {n} to the Trash"),
                paths: relocated
                    .iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect(),
                confirm: None,
                done: None,
                ..Default::default()
            }),
            title: Some("Leftovers from macOS updates".into()),
            measured: Measured::default(),
            rank: (2, u64::MAX - size),
            key: "relocated".into(),
        });
    }
}

fn from_system(home: &Path, mount: &str, free: u64, out: &mut Vec<Suggestion>) {
    let snaps = apfs::local_snapshots(Path::new(mount)).unwrap_or_default();
    // Time Machine's own, by name; only a well-formed date goes into the
    // command.
    let dates: Vec<&str> = snaps
        .iter()
        .filter_map(|s| clean::snapshot_date(Path::new(s)))
        .collect();
    if !dates.is_empty() {
        // What they hold takes root to measure, but macOS counts it as
        // purgeable, with the caches it would delete by itself: so at most
        // that.
        let held = crate::space::purgeable(Path::new(mount), free);
        out.push(Suggestion {
            cause: format!(
                "{} local Time Machine snapshot{} (from {}) keep{} the space of files deleted \
                 since {} taken{}, and the disk is nearly full.",
                dates.len(),
                if dates.len() == 1 { "" } else { "s" },
                clean::snapshot_when(dates[0]),
                if dates.len() == 1 { "s" } else { "" },
                if dates.len() == 1 {
                    "it was"
                } else {
                    "they were"
                },
                if held > 0 {
                    format!(": up to {}, which macOS counts as purgeable", bytes(held))
                } else {
                    String::new()
                },
            ),
            fix: Fix::Run {
                command: dates
                    .iter()
                    .map(|d| format!("tmutil deletelocalsnapshots {d}"))
                    .collect::<Vec<_>>()
                    .join("; "),
                note: "No password needed. Backups on your backup disk aren't touched; changes \
                       since the last backup lose their local copy."
                    .into(),
            },
            space: (held > 0).then_some(held),
            per_day: None,
            path: None,
            action: clean::snapshots_action(&snaps),
            title: Some(if dates.len() == 1 {
                "A local Time Machine snapshot".into()
            } else {
                format!("{} local Time Machine snapshots", dates.len())
            }),
            measured: Measured::default(),
            // Among what was measured, by size: the biggest thing to free
            // when they hold tens of GB.
            rank: if held > 0 {
                (1, u64::MAX - held)
            } else {
                (2, 0)
            },
            key: "snapshots".into(),
        });
    }
    if let Ok(swap) = crate::os::sys::swap_used()
        && swap >= 2 * GB
    {
        out.push(Suggestion {
            cause: format!("macOS is using {} of swap, on the same disk.", bytes(swap)),
            fix: Fix::Steps(SWAP.into()),
            space: Some(swap),
            per_day: None,
            path: None,
            action: None,
            title: None,
            measured: Measured::default(),
            rank: (1, u64::MAX - swap),
            key: "swap".into(),
        });
    }
    let docker_disk = home.join("Library/Containers/com.docker.docker/Data/vms/0/data/Docker.raw");
    if let Some(size) = scan::size_of(&docker_disk).filter(|&s| s >= 10 * GB) {
        out.push(Suggestion {
            cause: format!(
                "Docker's disk image takes {}: images, containers and build cache, including \
                 ones no longer used.",
                bytes(size)
            ),
            fix: docker(),
            space: Some(size),
            per_day: None,
            path: Some(docker_disk.to_string_lossy().into_owned()),
            // The app asks Docker what can go, and you pick (`mdif docker`).
            action: Some(Action {
                kind: "docker",
                label: "Review…".into(),
                paths: Vec::new(),
                confirm: None,
                done: None,
                ..Default::default()
            }),
            title: Some("Docker's disk image".into()),
            measured: Measured::default(),
            rank: (2, 0),
            key: "docker".into(),
        });
    }
}

/// Worktrees whose work is merged and that hold nothing to lose: an agent's
/// together for each project, one made by hand on its own, since it may be
/// a workspace to keep.
fn from_worktrees(
    home: &Path,
    store: Option<&Store>,
    now: i64,
    keep: &Keep,
    out: &mut Vec<Suggestion>,
) {
    let finished: Vec<Finished> = worktrees::finished(home, now)
        .into_iter()
        .filter(|f| !keep.touches(&f.path))
        .collect();
    let sizes = worktree_sizes(&finished, store, now);
    // What one of them grew is said here instead.
    out.retain(|s| {
        s.path
            .as_deref()
            .is_none_or(|p| !finished.iter().any(|f| f.path == Path::new(p)))
    });
    let mut groups: Vec<Vec<&Finished>> = Vec::new();
    for f in &finished {
        match groups
            .iter_mut()
            .find(|g| f.agents && g[0].agents && g[0].repo == f.repo)
        {
            Some(g) => g.push(f),
            None => groups.push(vec![f]),
        }
    }
    let show = |p: &Path| display(p, home);
    for g in groups {
        let Some(measured) = g
            .iter()
            .map(|f| sizes.get(&f.path).copied())
            .collect::<Option<Vec<WorktreeSize>>>()
        else {
            continue;
        };
        let allocated: u64 = measured.iter().map(|m| m.allocated).sum();
        let private: u64 = measured.iter().map(|m| m.private).sum();
        if allocated < WORKTREES_FROM {
            continue;
        }
        let mut into: Vec<&str> = g.iter().map(|f| f.into.as_str()).collect();
        into.dedup();
        let into = into.join(" or ");
        let (repo, n) = (&g[0].repo, g.len());
        let (they, take) = if n == 1 {
            ("It", "takes")
        } else {
            ("They", "take")
        };
        let mut size = format!("{they} {take} {}", bytes(allocated));
        // Blocks shared with clones elsewhere stay.
        let it = if n == 1 { "it" } else { "them" };
        if private < 1_000_000 {
            // All of it a clone's, or a local snapshot's until it goes.
            size += &format!(
                "; removing {it} frees little now: {} blocks are shared with copies \
                 elsewhere (a clone, or a local snapshot)",
                if n == 1 { "its" } else { "their" }
            );
        } else if private * 10 < allocated * 9 {
            size += &format!("; removing {it} frees at least {}", bytes(private));
        }
        let rel = |f: &Finished| shell_quote(f.path.strip_prefix(repo).unwrap_or(&f.path));
        let lost = "nothing is lost: git refuses a worktree with changes, and what it ignores \
                    in them is build output or in the main checkout too";
        let (cause, fix, path) = if g[0].agents {
            let cause = if n == 1 {
                format!(
                    "An agent's worktree of {} is merged into {into} and has nothing \
                     uncommitted. {size}.",
                    show(repo)
                )
            } else {
                format!(
                    "{n} agent worktrees of {} are merged into {into} and have nothing \
                     uncommitted. {size}.",
                    show(repo)
                )
            };
            let command = if n == 1 {
                format!("git -C {} worktree remove {}", shell_quote(repo), rel(g[0]))
            } else if cfg!(windows) {
                // PowerShell's own loop: it has no `for … do`.
                format!(
                    "foreach ($w in {}) {{ git -C {} worktree remove $w }}",
                    g.iter().map(|f| rel(f)).collect::<Vec<_>>().join(", "),
                    shell_quote(repo)
                )
            } else {
                format!(
                    "cd {} && for w in {}; do git worktree remove \"$w\"; done",
                    shell_quote(repo),
                    g.iter().map(|f| rel(f)).collect::<Vec<_>>().join(" ")
                )
            };
            let note = format!("Their branches stay, and {lost}.");
            // Keeping their folder keeps every one of them.
            // Not once one in it is kept: the others would go with the
            // suggestion (one placed on a folder with something kept in it
            // is dropped).
            let parent = g[0]
                .path
                .parent()
                .filter(|p| g.iter().all(|f| f.path.parent() == Some(*p)))
                .filter(|p| !keep.touches(p));
            (
                cause,
                Fix::Run { command, note },
                parent.map(Path::to_path_buf),
            )
        } else {
            let f = g[0];
            let cause = format!(
                "{}, a worktree of {}, is merged into {into}, has nothing uncommitted and \
                 nothing happened in it for {}. {size}.",
                show(&f.path),
                show(repo),
                ago(now - f.touched)
            );
            let command = format!("git -C {} worktree remove {}", shell_quote(repo), rel(f));
            let note = format!(
                "Its branch stays, and {}. If you still work in it, keep it instead \
                 (`mdif keep add {}`).",
                lost.replace("them", "it"),
                shell_quote(&f.path)
            );
            (cause, Fix::Run { command, note }, Some(f.path.clone()))
        };
        let (label, what) = if n == 1 {
            ("Remove Worktree".to_string(), "this worktree".to_string())
        } else {
            (
                format!("Remove {n} Worktrees"),
                format!("these {n} worktrees"),
            )
        };
        let action = Action {
            kind: "worktrees",
            done: None,
            label,
            paths: g
                .iter()
                .map(|f| f.path.to_string_lossy().into_owned())
                .collect(),
            confirm: Some(format!(
                "Remove {what} of {}? {} on disk; they don't go to the Trash. Their branches \
                 stay, git refuses one with changes, and what git ignores in them is build \
                 output or in the main checkout too.",
                show(repo),
                bytes(private)
            )),
            safe: true,
            frees: Some(private),
            ..Default::default()
        };
        out.push(Suggestion {
            cause,
            fix,
            space: Some(private),
            per_day: None,
            path: path.map(|p| p.to_string_lossy().into_owned()),
            action: Some(action),
            title: Some(if n == 1 {
                format!("A merged worktree of {}", name_of(repo))
            } else {
                format!("{n} merged worktrees of {}", name_of(repo))
            }),
            measured: Measured {
                frees: Some(private),
                age: mean_age(&measured, now),
                ..Measured::default()
            },
            rank: (1, u64::MAX - private),
            key: format!("worktrees:{}", g[0].path.display()),
        });
    }
}

/// What a finished worktree takes, and when that was measured.
#[derive(Debug, Clone, Copy, Serialize, serde::Deserialize)]
struct WorktreeSize {
    /// When something last happened in it, as it was measured.
    touched: i64,
    measured: i64,
    allocated: u64,
    private: u64,
    /// When its bytes were last modified, on average (not in records from
    /// before it was measured).
    #[serde(default)]
    mtime: Option<i64>,
}

/// How long ago the bytes of these worktrees were last modified, on average.
fn mean_age(sizes: &[WorktreeSize], now: i64) -> Option<i64> {
    let allocated: u64 = sizes.iter().map(|s| s.allocated).sum();
    let weighted = sizes
        .iter()
        .map(|s| Some(s.mtime? as i128 * s.allocated as i128))
        .sum::<Option<i128>>()?;
    (allocated > 0).then(|| (now - (weighted / allocated as i128) as i64).max(0))
}

/// The history's record of [`WorktreeSize`]s, for the finished worktrees
/// only.
const WORKTREE_SIZES: &str = "worktree_sizes";

/// What each finished worktree takes. Measuring one of 5 GB lists hundreds
/// of thousands of files (seconds), and a finished worktree is idle: so it
/// is measured again only once something happened in it, or a day later.
fn worktree_sizes(
    finished: &[Finished],
    store: Option<&Store>,
    now: i64,
) -> std::collections::HashMap<PathBuf, WorktreeSize> {
    let known: std::collections::HashMap<PathBuf, WorktreeSize> = store
        .and_then(|s| s.meta(WORKTREE_SIZES).ok().flatten())
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default();
    let opts = scan::Options {
        max_depth: 0,
        min_node: u64::MAX,
        big_files: None,
    };
    let sizes: std::collections::HashMap<PathBuf, WorktreeSize> = finished
        .iter()
        .filter_map(|f| {
            let size = match known.get(&f.path) {
                Some(k)
                    if k.touched == f.touched && now - k.measured < DAY && k.mtime.is_some() =>
                {
                    *k
                }
                _ => {
                    let t = scan::scan(&f.path, &opts).ok()?.root.totals;
                    WorktreeSize {
                        touched: f.touched,
                        measured: now,
                        allocated: t.allocated,
                        private: t.private,
                        mtime: t.mean_mtime(),
                    }
                }
            };
            Some((f.path.clone(), size))
        })
        .collect();
    let changed = sizes.len() != known.len()
        || sizes
            .iter()
            .any(|(p, s)| known.get(p).is_none_or(|k| k.measured != s.measured));
    if changed && let (Some(store), Ok(v)) = (store, serde_json::to_string(&sizes)) {
        // Only a cache: measured again next time if it can't be saved.
        let _ = store.set_meta(WORKTREE_SIZES, &v);
    }
    sizes
}

fn artifact(name: &str, project: &Path) -> Fix {
    let has = |f: &str| crate::privacy::may_open(project) && project.join(f).exists();
    let q = shell_quote(project);
    match name {
        // This target: cargo's own may be set elsewhere (build.target-dir).
        "target" if has("Cargo.toml") => Fix::Run {
            command: format!(
                "cargo clean --manifest-path {} --target-dir {}",
                shell_quote(&project.join("Cargo.toml")),
                shell_quote(&project.join("target"))
            ),
            note: "Rust rebuilds it locally, without downloading. Each worktree builds its own; \
                   pointing them at one folder (build.target-dir in .cargo/config.toml) stops \
                   that, but builds then wait for each other."
                .into(),
        },
        "build" | ".dart_tool" if has("pubspec.yaml") => Fix::Run {
            // PowerShell (Windows' own shell, 5.1) has no `&&`.
            command: if cfg!(windows) {
                format!("Set-Location -LiteralPath {q}; flutter clean")
            } else {
                format!("cd {q} && flutter clean")
            },
            note: "Flutter rebuilds it locally on the next run.".into(),
        },
        "node_modules" => Fix::Steps(
            "Reinstalled from the lockfile when needed (that downloads). pnpm keeps one copy \
             of each package for every project instead of one per project."
                .into(),
        ),
        _ => Fix::Steps(format!(
            "{name} is build output: safe to delete while nothing is building, and it comes \
             back with the next build."
        )),
    }
}

fn docker() -> Fix {
    Fix::Run {
        command: "docker system prune".into(),
        note: "Removes stopped containers, unused networks, dangling images and build cache \
               (it asks first). Docker Desktop → Settings → Resources caps the disk image."
            .into(),
    }
}

/// One suggestion per fix: the same tweak or command for two causes is
/// listed once, under the first (best ranked) cause.
fn key_for(fix: &Fix, subject: &str) -> String {
    match fix {
        Fix::Tweak(id) => format!("tweak:{id}"),
        _ => subject.to_string(),
    }
}

pub(crate) fn display(path: &Path, home: &Path) -> String {
    let text = crate::text::tilde(path, home).unwrap_or_else(|| path.display().to_string());
    crate::text::printable(&text).into_owned()
}

/// The path quoted for the shell, whatever it holds ([`text::shell_quote`]).
///
/// [`text::shell_quote`]: crate::text::shell_quote
fn shell_quote(path: &Path) -> String {
    crate::text::shell_quote(&path.to_string_lossy())
}

/// A path's last part, for a title ("target", "myapp").
fn name_of(path: impl AsRef<Path>) -> String {
    let p = path.as_ref();
    let name = p
        .file_name()
        .map_or_else(|| p.to_string_lossy(), |n| n.to_string_lossy());
    crate::text::printable(&name).into_owned()
}

fn ago(secs: i64) -> String {
    if secs >= 2 * DAY {
        format!("{} days", secs / DAY)
    } else if secs >= 2 * HOUR {
        format!("{} hours", secs / HOUR)
    } else {
        format!("{} minutes", (secs / 60).max(1))
    }
}

const CACHE: &str = "A cache: the app or macOS rebuilds it after it's cleared, so clearing it \
                     doesn't last. Leave it, unless the app offers a size limit.";
const RELOCATED: &str = "Each macOS update moves aside the files it didn't recognise (old copies of \
                         system settings) and leaves them there. Nothing reads them again; Finder \
                         asks for your password, since they belong to the system, and Put Back \
                         returns them.";

const SWAP: &str = "Restart the Mac when it suits you: swap files are only removed then. If it \
                    fills again, an app is using more memory than the Mac has.";
const PAGE_FILE: &str = "Windows grows its page file when programs use more memory than the PC \
                         has. A restart usually brings it back to its usual size; if it grows \
                         again, Task Manager → Processes, sorted by Memory, shows which program \
                         uses the most.";
const WORKTREE: &str = "An agent's worktree, with its own build output. Once its work is \
                        merged, `git worktree remove <path>` deletes it (it refuses if \
                        anything is uncommitted).";
const MESSAGES: &str = "Messages keeps every attachment forever by default. Messages → Settings \
                        → General → Keep messages: 1 Year (or 30 Days) deletes older ones.";
const WHATSAPP: &str = "WhatsApp's chat backups. WhatsApp → Settings → Chats → Chat Backup: \
                        turn off Include Videos, or set Auto Backup to Off.";
const PHOTOS: &str = "With iCloud Photos on, Photos → Settings → iCloud → Optimize Mac Storage \
                      keeps full-size originals in iCloud and smaller versions here.";
const ICLOUD: &str = "System Settings → your name → iCloud → Drive: turn on Optimize Mac \
                      Storage, so files you don't use are kept in iCloud only.";
const XCODE: &str = "Xcode's DerivedData and old device support files are rebuilt when needed. \
                     Xcode → Settings → Locations shows DerivedData; delete it while Xcode \
                     isn't building.";

// What these tests assert is macOS: its folders, tools and file system.
/// What Windows' folders get: its own words and PowerShell's commands.
#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;

    #[test]
    fn windows_folders_get_windows_fixes() {
        let home = Path::new(r"C:\Users\me");
        let steps = |p: &Path| match for_folder(p, home) {
            Fix::Steps(s) => s,
            f => panic!("{}: {f:?}", p.display()),
        };
        assert!(steps(Path::new(r"C:\pagefile.sys")).contains("page file"));
        assert!(steps(Path::new(r"C:\Users\me\AppData\Local\Temp")).contains("Temporary files"));
        assert!(steps(Path::new(r"C:\Users\me\AppData\Local\Spotify")).starts_with("Open Spotify"));
        // A file is said as one (a file directly in the profile folder is an
        // owner of its own). This test's own program: a file made for it would
        // be in the temporary folder, and said as temporary files.
        let file = std::env::current_exe().unwrap();
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let said = steps(&file);
        assert!(said.starts_with(&format!("{name} keeps growing")), "{said}");
        // Commands are PowerShell's: single quotes, no `&&`. Build output is
        // a project's in a code folder.
        let t = tempfile::tempdir().unwrap();
        let app = t.path().join(r"source\repos\app");
        std::fs::create_dir_all(app.join("target")).unwrap();
        std::fs::write(app.join("Cargo.toml"), "").unwrap();
        let Fix::Run { command, .. } = for_folder(&app.join("target"), t.path()) else {
            panic!("no command");
        };
        assert!(
            command.starts_with("cargo clean --manifest-path '"),
            "{command}"
        );
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    const HOME: &str = "/Users/me";

    fn fix(p: &str) -> Fix {
        for_folder(Path::new(p), Path::new(HOME))
    }

    #[test]
    fn folders_map_to_the_fix_that_stops_them() {
        assert_eq!(fix("/Users/me/.gradle"), Fix::Tweak("gradle-caches"));
        assert_eq!(fix("/Users/me/.claude"), Fix::Tweak("claude-transcripts"));
        assert_eq!(
            fix("/Users/me/Library/Caches/Google"),
            Fix::Tweak("chrome-cache")
        );
        assert_eq!(fix("/Users/me/.Trash"), Fix::Tweak("trash-auto-empty"));
        // Android Studio's caches beside Chrome's: not Chrome's tweak.
        let home = tempfile::tempdir().unwrap();
        let google = home.path().join("Library/Caches/Google");
        std::fs::create_dir_all(google.join("Chrome")).unwrap();
        assert_eq!(for_folder(&google, home.path()), Fix::Tweak("chrome-cache"));
        std::fs::create_dir_all(google.join("AndroidStudio2024.2")).unwrap();
        assert_ne!(for_folder(&google, home.path()), Fix::Tweak("chrome-cache"));
        assert!(matches!(
            fix("/Users/me/Library/Caches/com.spotify.client"),
            Fix::Leave(_)
        ));
        assert!(matches!(
            fix("/private/var/folders/vc/abc123/C/com.apple.mediaanalysisd"),
            Fix::Leave(_)
        ));
        let Fix::Steps(s) =
            fix("/Users/me/Library/Mobile Documents/57T9237FN3~net~whatsapp~WhatsApp")
        else {
            panic!()
        };
        assert!(s.contains("Chat Backup"));
        let Fix::Steps(s) = fix("/Users/me/devel/app/.claude/worktrees/agent-1") else {
            panic!()
        };
        assert!(s.contains("git worktree remove"));
        let Fix::Steps(s) = fix("/Users/me/Library/CloudStorage/OneDrive-Personal") else {
            panic!()
        };
        assert!(s.starts_with("OneDrive-Personal keeps") && s.contains("Free Up Space"));
        assert!(matches!(
            fix("/Users/me/Library/Containers/com.docker.docker"),
            Fix::Run { .. }
        ));
        // Owners two levels under Library/Developer.
        assert!(matches!(
            fix("/Users/me/Library/Developer/CoreSimulator/Devices"),
            Fix::Run { .. }
        ));
        let Fix::Steps(s) = fix("/Users/me/Library/Developer/Xcode/DerivedData") else {
            panic!()
        };
        assert!(s.contains("DerivedData"));
        // A project named after an app is still a project.
        let Fix::Steps(s) = fix("/Users/me/devel/whatsapp-bot/node_modules") else {
            panic!()
        };
        assert!(s.contains("lockfile"), "{s}");
    }

    #[test]
    fn a_folder_a_handler_knows_gets_its_advice() {
        let steps = |f: Fix| match f {
            Fix::Steps(s) => s,
            f => panic!("{f:?}"),
        };
        let s = steps(fix(
            "/Users/me/Library/Group Containers/6N38VWS5BX.ru.keepcoder.Telegram",
        ));
        assert!(
            s.contains("Storage Usage") && !s.contains("mdif writers"),
            "{s}"
        );
        // WhatsApp's chats aren't its backups, and may not download again.
        let s = steps(fix(
            "/Users/me/Library/Group Containers/group.net.whatsapp.WhatsApp.shared",
        ));
        assert!(
            s.contains("Save what you want") && !s.contains("Chat Backup"),
            "{s}"
        );
        // The watcher follows Signal's folder; the handler knows one in it,
        // which counts once it's there.
        let home = tempfile::tempdir().unwrap();
        let signal = home.path().join("Library/Application Support/Signal");
        std::fs::create_dir_all(&signal).unwrap();
        assert!(steps(for_folder(&signal, home.path())).contains("mdif writers"));
        std::fs::create_dir(signal.join("attachments.noindex")).unwrap();
        let s = steps(for_folder(&signal, home.path()));
        assert!(s.starts_with("It holds Signal's attachments. "), "{s}");
        // Office's apps share theirs: the old Outlook's mail needn't be what grew.
        let office = home
            .path()
            .join("Library/Group Containers/UBF8T346G9.Office");
        std::fs::create_dir_all(office.join("Outlook/Outlook 15 Profiles")).unwrap();
        assert!(steps(for_folder(&office, home.path())).contains("mdif writers"));
    }

    #[test]
    fn a_tweak_already_applied_is_not_suggested_again() {
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        std::fs::create_dir(h.join(".claude")).unwrap();
        let tweak = Fix::Tweak("claude-transcripts");
        assert_eq!(settled_on(tweak.clone(), h, true), tweak);
        std::fs::write(
            h.join(".claude/settings.json"),
            "{\"cleanupPeriodDays\": 14}",
        )
        .unwrap();
        let Fix::Steps(s) = settled_on(tweak, h, true) else {
            panic!()
        };
        assert!(s.contains("already applied"), "{s}");
    }

    #[test]
    fn where_tweaks_arent_supported_the_fix_is_not_a_command() {
        let home = tempfile::tempdir().unwrap();
        let fix = settled_on(Fix::Tweak("gradle-caches"), home.path(), false);
        let Fix::Steps(s) = &fix else {
            panic!("{fix:?}")
        };
        assert!(s.contains("can't change that setting"), "{s}");
        assert!(!fix.line().contains("mdif tweaks"), "{}", fix.line());
        // Other fixes pass through.
        let run = Fix::Leave("x".into());
        assert_eq!(settled_on(run.clone(), home.path(), false), run);
    }

    #[test]
    fn build_output_fixes_know_the_toolchain() {
        let dir = tempfile::tempdir().unwrap();
        let h = dir.path();
        let proj = h.join("devel/it's a project");
        std::fs::create_dir_all(&proj).unwrap();
        std::fs::write(proj.join("Cargo.toml"), "").unwrap();
        let Fix::Run { command, .. } = for_folder(&proj.join("target"), h) else {
            panic!()
        };
        // Quoted for the shell, apostrophe included.
        assert!(
            command.starts_with("cargo clean --manifest-path '"),
            "{command}"
        );
        assert!(
            command.contains(r"it'\''s a project/Cargo.toml'"),
            "{command}"
        );
        // Without a manifest, `target` is just build output.
        std::fs::remove_file(proj.join("Cargo.toml")).unwrap();
        let Fix::Steps(s) = for_folder(&proj.join("target"), h) else {
            panic!()
        };
        assert!(s.contains("safe to delete"), "{s}");

        // Not in a project in a code folder: a folder of yours that has the
        // name, not build output.
        std::fs::write(h.join("package.json"), "{}").unwrap();
        for mine in ["build", "dist", "devel/build"] {
            std::fs::create_dir_all(h.join(mine)).unwrap();
            let Fix::Steps(s) = for_folder(&h.join(mine), h) else {
                panic!()
            };
            assert!(!s.contains("safe to delete"), "{mine}: {s}");
        }
    }

    #[test]
    fn churners_get_a_restart_and_unknown_names_stay_out_of_commands() {
        let Fix::Run { command, .. } = for_process("OneDrive", Path::new(HOME)) else {
            panic!()
        };
        assert!(command.contains("quit app \"OneDrive\"") && command.contains("open -a"));
        let Fix::Steps(s) = for_process("evil\"; rm -rf ~; \u{1b}[2J", Path::new(HOME)) else {
            panic!()
        };
        assert!(!s.contains('\u{1b}'), "{s:?}");
    }

    #[test]
    fn settings_churn_names_the_app_saving_its_settings() {
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        let put = |rel: &str, size: usize, age: u64| {
            let p = h.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, vec![0u8; size]).unwrap();
            let t = std::time::SystemTime::now() - std::time::Duration::from_secs(age);
            std::fs::File::options()
                .write(true)
                .open(&p)
                .unwrap()
                .set_modified(t)
                .unwrap();
        };
        put("Library/Preferences/com.example.small.plist", 2_000, 5);
        put("Library/Preferences/com.example.old.plist", 9_000_000, 3600);
        put(
            "Library/Containers/net.example.Chat/Data/Library/Preferences/net.example.Chat.plist",
            2_800_000,
            5,
        );
        let Fix::Steps(s) = for_process("cfprefsd", h) else {
            panic!()
        };
        assert!(
            s.contains("net.example.Chat") && s.contains("(3 MB)"),
            "{s}"
        );
        // Nothing big rewritten lately: how to find it.
        std::fs::remove_dir_all(h.join("Library/Containers")).unwrap();
        let Fix::Steps(s) = for_process("cfprefsd", h) else {
            panic!()
        };
        assert!(s.contains("ls -lt"), "{s}");
    }

    #[test]
    fn nothing_suggests_deleting_what_you_keep() {
        let keep = Keep::parse(
            "~/Library/CloudStorage/OneDrive*\n~/devel/app/target/release\n",
            Path::new(HOME),
        );
        let onedrive = Path::new("/Users/me/Library/CloudStorage/OneDrive-Personal");
        let Some(Fix::Leave(s)) = kept(&fix(onedrive.to_str().unwrap()), onedrive, &keep) else {
            panic!()
        };
        assert!(
            s.contains("You keep it (~/Library/CloudStorage/OneDrive*)"),
            "{s}"
        );
        // A cleanup that would delete something kept inside the folder.
        let target = Path::new("/Users/me/devel/app/target");
        let clean = Fix::Run {
            command: "cargo clean".into(),
            note: String::new(),
        };
        let Some(Fix::Steps(s)) = kept(&clean, target, &keep) else {
            panic!()
        };
        assert!(s.contains("~/devel/app/target/release, inside it"), "{s}");
        // Advice deletes nothing, and the rest isn't kept.
        assert_eq!(kept(&Fix::Steps("x".into()), target, &keep), None);
        assert_eq!(
            kept(&clean, Path::new("/Users/me/devel/other/target"), &keep),
            None
        );
        // An incident about a kept folder is shown, with that as its fix.
        let i = Incident {
            kind: Kind::Growth,
            subject: onedrive.to_string_lossy().into_owned(),
            at: 0,
            window: 6 * HOUR,
            amount: 5 * GB,
            per_day: 20.0 * GB as f64,
            fit: 0.99,
            size: None,
            full_in_days: None,
        };
        assert!(matches!(
            for_incident(&i, Path::new(HOME), &keep),
            Fix::Leave(_)
        ));
        assert!(matches!(
            for_incident(&i, Path::new(HOME), &Keep::default()),
            Fix::Steps(_)
        ));
    }

    /// The fixture the app's contract check decodes (app/Tests): clean-up
    /// actions, which a fresh history in CI can't produce. Held here to the
    /// real serialization.
    #[test]
    fn the_apps_action_fixture_has_the_shape_suggest_prints() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../app/Tests/suggest-actions.json")).unwrap();
        let real = serde_json::to_value(Suggestion {
            cause: String::new(),
            fix: Fix::Run {
                command: String::new(),
                note: String::new(),
            },
            space: Some(1),
            per_day: None,
            path: Some("/x".into()),
            action: Some(Action {
                kind: "trash",
                done: None,
                label: String::new(),
                paths: vec![],
                confirm: None,
                ..Default::default()
            }),
            title: None,
            measured: Measured {
                frees: Some(1),
                age: Some(1),
                sizes: vec![SizePoint { ts: 0, bytes: 1 }],
                followed: true,
                grown: None,
            },
            rank: (0, 0),
            key: String::new(),
        })
        .unwrap();
        let keys = |v: &serde_json::Value| {
            v.as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect::<std::collections::BTreeSet<_>>()
        };
        for shown in fixture.as_array().unwrap() {
            assert_eq!(keys(shown), keys(&real));
            assert_eq!(keys(&shown["action"]), keys(&real["action"]));
            assert_eq!(keys(&shown["fix"]["detail"]), keys(&real["fix"]["detail"]));
            for p in shown["sizes"].as_array().unwrap() {
                assert_eq!(keys(p), keys(&real["sizes"][0]));
            }
        }
        let kinds: Vec<&str> = fixture
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|s| s["action"]["kind"].as_str())
            .collect();
        assert_eq!(kinds, ["worktrees", "trash", "delete"]);
    }

    #[test]
    fn a_folder_grew_by_no_more_than_it_holds_now() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().canonicalize().unwrap();
        let lib = home.join("Library/Application Support");
        for app in ["Emptied", "Partly", "Unread"] {
            std::fs::create_dir_all(lib.join(app)).unwrap();
        }
        let store = Store::open_in_memory().unwrap();
        let now = 1_800_000_000;
        // The watcher knows what came, not that it was deleted since.
        let point = crate::store::SpacePoint {
            ts: now - 5 * DAY,
            total: 1000 * GB,
            avail: 100 * GB,
        };
        store.add_space("v", point).unwrap();
        let name = |app: &str| lib.join(app).to_string_lossy().into_owned();
        let grew = ["Emptied", "Partly", "Unread"].map(|a| (name(a), 36 * GB as i64));
        store.add_growth(now - 2 * DAY, &grew).unwrap();
        // As measured a minute ago.
        let size = |allocated, partial| FolderSize {
            measured: now - 60,
            allocated,
            private: 0,
            mtime: None,
            partial,
        };
        let sizes: std::collections::HashMap<PathBuf, FolderSize> = [
            (lib.join("Emptied"), size(60_000_000, false)),
            (lib.join("Partly"), size(10 * GB, false)),
            // Not all of it could be read: the history is the better guess.
            (lib.join("Unread"), size(0, true)),
        ]
        .into();
        store
            .set_meta(FOLDER_SIZES, &serde_json::to_string(&sizes).unwrap())
            .unwrap();
        let mut out = Vec::new();
        from_history(&store, &home, now, &mut out).unwrap();
        assert_eq!(out.len(), 3);
        measure_folders(&mut out, &home, Some(&store), &Keep::default(), now);
        let causes: Vec<&str> = out.iter().map(|s| s.cause.as_str()).collect();
        assert_eq!(
            causes,
            [
                "~/Library/Application Support/Unread grew 36.0 GB in the last 5 days \
                 (7.2 GB a day).",
                "~/Library/Application Support/Partly grew 10.0 GB in the last 5 days \
                 (2.0 GB a day)."
            ]
        );
        assert_eq!(out[1].per_day, Some(2.0 * GB as f64));
    }

    #[test]
    fn a_folders_size_each_day_back_is_now_less_what_it_grew_since() {
        let store = Store::open_in_memory().unwrap();
        let now = 10 * DAY;
        let owner = "/Users/me/devel/app/target";
        for (ts, grew) in [
            (now - 3 * DAY + HOUR, GB as i64),
            (now - 2 * DAY + HOUR, 2 * GB as i64),
            (now - HOUR, 3 * GB as i64),
            // A cleanup since: growth is a change, either way.
            (now - HOUR / 2, -(GB as i64)),
        ] {
            store
                .add_growth(ts, &[(owner.to_string(), grew), ("/other".into(), 7)])
                .unwrap();
        }
        let points = |first| size_points(&store, owner, 10 * GB, now, first).unwrap();
        let at = |p: &[SizePoint]| p.iter().map(|p| (p.ts, p.bytes)).collect::<Vec<_>>();
        assert_eq!(
            at(&points(Some(now - 5 * DAY))),
            [
                (now - 3 * DAY, 5 * GB),
                (now - 2 * DAY, 6 * GB),
                (now - DAY, 8 * GB),
                (now, 10 * GB)
            ]
        );
        // Only as far back as the history goes; nothing without one.
        assert_eq!(
            at(&points(Some(now - DAY - HOUR))),
            [(now - DAY, 8 * GB), (now, 10 * GB)]
        );
        assert!(points(None).is_empty());
        // More growth recorded than it holds now (it was measured
        // differently): never below nothing.
        assert_eq!(
            size_points(&store, owner, GB, now, Some(now - 5 * DAY)).unwrap()[0].bytes,
            0
        );
    }

    #[test]
    fn one_suggestion_per_fix() {
        let a = key_for(&Fix::Tweak("gradle-caches"), "/Users/me/.gradle");
        let b = key_for(&Fix::Tweak("gradle-caches"), "tweak probe");
        assert_eq!(a, b);
        assert_ne!(
            key_for(&Fix::Steps("x".into()), "/a"),
            key_for(&Fix::Steps("x".into()), "/b")
        );
    }

    #[test]
    fn every_fix_line_is_a_sentence() {
        for p in [
            "/Users/me/.gradle",
            "/Users/me/Library/Messages",
            "/Users/me/Library/Logs/SomeApp",
            "/Users/me/Library/Developer/CoreSimulator",
            "/private/var/vm",
            "/somewhere/else",
        ] {
            let line = fix(p).line();
            assert!(line.ends_with('.') || line.ends_with(')'), "{p}: {line}");
        }
        assert_eq!(
            Fix::Tweak("gradle-caches").line(),
            "Let Gradle clear caches unused for 14 days (`mdif tweaks apply gradle-caches`)."
        );
    }
}
