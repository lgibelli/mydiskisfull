//! Parallel tree walk that measures space honestly.
//!
//! `du` adds up allocated blocks, so APFS clones are counted once per copy,
//! hard links once per name, and space trapped in a snapshot looks like it
//! belongs to live files. Here:
//!
//! - every file also carries its *private* size, what deleting it frees;
//! - a hard-linked file is counted once, and its space is only called
//!   reclaimable when all its links are inside the scanned folder;
//! - files that may share blocks with clones are measured by their physical
//!   extents, so a modified clone (which no longer has its original's clone
//!   ID but still shares most of its blocks) is counted once too. When the
//!   extents can't be read the overlap may be counted twice, and how much
//!   is reported as uncertainty instead of hidden.
//! - each folder also knows what of its own `allocated` its clones count
//!   twice, so a folder of copies sharing their blocks (what Chrome leaves
//!   when it's killed) is measured by what it really takes.
//!
//! The walk never leaves the starting volume, never follows symlinks and
//! never descends into dataless (cloud-only) directories, which would make
//! the File Provider download their listing.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::os::bulk::{self, Entry, Kind};
use crate::os::extents;
use rayon::prelude::*;
use serde::Serialize;

/// APFS allocation block.
const BLOCK: u64 = 4096;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Totals {
    /// What `du` reports, hard links counted once.
    pub allocated: u64,
    /// Freed immediately if everything here were deleted.
    pub private: u64,
    /// Sum of file lengths.
    pub logical: u64,
    /// Files (a hard-linked file counts once).
    pub files: u64,
    pub dirs: u64,
    /// Cloud placeholders: listed here, content not on this disk.
    pub dataless_files: u64,
    pub dataless_logical: u64,
    /// Allocated bytes in files macOS may delete on its own under pressure.
    pub purgeable: u64,
    pub unreadable_dirs: u64,
    /// Mount points of other volumes, skipped.
    pub other_volumes: u64,
    /// Private bytes of hard-linked files that also have links outside this
    /// folder: deleting the folder doesn't free them.
    pub linked_elsewhere: u64,
    /// Private bytes of files whose names couldn't be counted (Windows: one
    /// it holds open, such as the page file): counted once, but not as freed
    /// by deleting the folder, as they may have other names.
    pub links_unknown: u64,
    /// Allocated bytes times their file's modification time, summed: see
    /// [`Totals::mean_mtime`].
    #[serde(skip)]
    pub mtime_weighted: i128,
    /// Allocated bytes of files last modified more than [`COLD_AGE`] before
    /// the scan started.
    #[serde(skip)]
    pub cold: u64,
    /// Shared bytes (allocated less private) of files that may share blocks
    /// with a clone: where `allocated` may count the same blocks twice.
    #[serde(skip)]
    pub cloned: u64,
    /// Allocated bytes that only a snapshot shares: freed when it goes, once
    /// everything here is deleted. Of files with no link outside this folder
    /// and no blocks a clone may share, so it's at least this.
    #[serde(skip)]
    pub held: u64,
    /// Of `allocated`, what clones here count more than once: the blocks
    /// they share with each other, less one copy. Only for this folder as a
    /// whole: a parent's isn't the sum of its folders'.
    #[serde(skip)]
    pub twice: u64,
}

/// How long a file goes unmodified before its bytes count as cold.
pub const COLD_AGE: i64 = 365 * 86_400;

impl Totals {
    fn add(&mut self, o: &Totals) {
        self.allocated += o.allocated;
        self.private += o.private;
        self.logical += o.logical;
        self.files += o.files;
        self.dirs += o.dirs;
        self.dataless_files += o.dataless_files;
        self.dataless_logical += o.dataless_logical;
        self.purgeable += o.purgeable;
        self.unreadable_dirs += o.unreadable_dirs;
        self.other_volumes += o.other_volumes;
        self.linked_elsewhere += o.linked_elsewhere;
        self.links_unknown += o.links_unknown;
        self.mtime_weighted += o.mtime_weighted;
        self.cold += o.cold;
        self.cloned += o.cloned;
        self.held += o.held;
    }

    /// When the bytes here were last modified, on average (each file
    /// weighted by its allocated size); `None` when nothing is allocated.
    pub fn mean_mtime(&self) -> Option<i64> {
        (self.allocated > 0).then(|| (self.mtime_weighted / self.allocated as i128) as i64)
    }

    /// One file, all of whose links are in this folder. Modified before
    /// `cold_before`, its bytes are cold.
    fn add_file(&mut self, e: &Entry, cold_before: i64) {
        self.add_linked(e, cold_before);
        self.private += e.private;
        if !e.may_share_blocks() {
            self.held += e.shared();
        }
    }

    /// One file, counted without its private bytes being reclaimable.
    fn add_linked(&mut self, e: &Entry, cold_before: i64) {
        self.files += 1;
        self.logical += e.logical;
        self.allocated += e.allocated;
        self.mtime_weighted += e.allocated as i128 * e.mtime as i128;
        if e.mtime < cold_before {
            self.cold += e.allocated;
        }
        if e.may_share_blocks() {
            self.cloned += e.shared();
        }
        if e.is_dataless() {
            self.dataless_files += 1;
            self.dataless_logical += e.logical;
        }
        if e.is_purgeable() {
            self.purgeable += e.allocated;
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Node {
    #[serde(serialize_with = "crate::text::lossy_path")]
    pub path: PathBuf,
    pub totals: Totals,
    /// Largest first. Only kept down to `Options::max_depth` and for
    /// subtrees of at least `Options::min_node` allocated bytes; the rest is
    /// still included in `totals`.
    pub children: Vec<Node>,
}

#[derive(Debug, Clone)]
pub struct Options {
    pub max_depth: usize,
    pub min_node: u64,
    /// Also list each file of at least this many allocated bytes
    /// ([`Scan::big_files`]); none when `None`.
    pub big_files: Option<u64>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            max_depth: 6,
            min_node: 50_000_000,
            big_files: None,
        }
    }
}

/// A file at least [`Options::big_files`] big. Only files with one name: a
/// hard-linked file isn't freed by deleting one of its names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BigFile {
    pub path: PathBuf,
    pub allocated: u64,
    /// Freed if it were deleted.
    pub private: u64,
    /// Last accessed and modified (Unix seconds), as the file system keeps
    /// them; the scan reads neither the file nor its access time's update.
    pub atime: i64,
    pub mtime: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Scan {
    pub root: Node,
    /// Bytes the tree really occupies: every block once, however many
    /// clones, hard links or snapshots share it.
    pub real: u64,
    /// The part of `real` that isn't private: blocks shared with clones or
    /// held by a snapshot (counted once), and files linked from elsewhere.
    pub shared_once: u64,
    /// Bytes of possibly cloned files whose physical layout couldn't be
    /// read. They are counted in full, so `real` may be up to this much too
    /// high.
    pub shared_uncertain: u64,
    /// Sample of directories we could not read (permissions).
    #[serde(serialize_with = "crate::text::lossy_paths")]
    pub unreadable: Vec<PathBuf>,
    /// With [`Options::big_files`]: the files that big, in no order.
    #[serde(skip)]
    pub big_files: Vec<BigFile>,
}

const UNREADABLE_SAMPLE: usize = 50;

/// A hard-linked file whose links haven't all been seen yet.
struct Link {
    seen: u32,
    entry: Entry,
    path: PathBuf,
}

type Links = HashMap<(i32, u64), Link>;

/// Physical accounting shared by the whole walk.
struct Ctx<'a> {
    dev: i32,
    opts: &'a Options,
    /// Files modified before this (Unix seconds) are cold.
    cold_before: i64,
    /// Blocks of files that share nothing with other live files.
    plain: AtomicU64,
    clones: Mutex<Clones>,
    /// Files of at least [`Options::big_files`] bytes: few, so one list.
    big: Mutex<Vec<BigFile>>,
}

#[derive(Default)]
struct Clones {
    /// Each clone ID measured (pure clones have identical extents): its
    /// extents and the bytes they cover, none when they couldn't be read.
    measured: HashMap<u64, Option<Shared>>,
    uncertain: u64,
}

/// The physical extents of a file that shares blocks, and the bytes they
/// cover.
type Shared = (Arc<[(u64, u64)]>, u64);

/// Bytes covered by `extents`, overlaps counted once. Sorts in place.
pub fn union_len(extents: &mut [(u64, u64)]) -> u64 {
    extents.sort_unstable();
    let mut total = 0;
    let mut cur: Option<(u64, u64)> = None;
    for &(start, len) in extents.iter() {
        let end = start + len;
        cur = match cur {
            Some((s, e)) if start <= e => Some((s, e.max(end))),
            Some((s, e)) => {
                total += e - s;
                Some((start, end))
            }
            None => Some((start, end)),
        };
    }
    total + cur.map_or(0, |(s, e)| e - s)
}

/// Extents of the files under a folder that share blocks, each counted
/// once, and what they'd add up to file by file.
#[derive(Default)]
struct Blocks {
    extents: Vec<(u64, u64)>,
    mapped: u64,
}

impl Blocks {
    fn add(&mut self, s: Option<Shared>) {
        if let Some((x, mapped)) = s {
            self.extents.extend_from_slice(&x);
            self.mapped += mapped;
        }
    }

    fn merge(&mut self, o: Blocks) {
        if o.extents.len() > self.extents.len() {
            let mapped = self.mapped;
            let mine = std::mem::replace(self, o);
            self.extents.extend(mine.extents);
            self.mapped += mapped;
        } else {
            self.extents.extend(o.extents);
            self.mapped += o.mapped;
        }
    }

    /// Merges overlapping extents; returns what they'd count twice.
    fn coalesce(&mut self) -> u64 {
        let x = &mut self.extents;
        x.sort_unstable();
        let mut n = 0;
        for i in 0..x.len() {
            let (start, len) = x[i];
            if n > 0 && start <= x[n - 1].0 + x[n - 1].1 {
                let end = (start + len).max(x[n - 1].0 + x[n - 1].1);
                x[n - 1].1 = end - x[n - 1].0;
            } else {
                x[n] = (start, len);
                n += 1;
            }
        }
        x.truncate(n);
        self.mapped
            .saturating_sub(x.iter().map(|&(_, len)| len).sum::<u64>())
    }

    fn covered(&self) -> u64 {
        self.extents.iter().map(|&(_, len)| len).sum()
    }
}

impl Ctx<'_> {
    /// Lists a file with one name if it's big enough.
    fn note_big(&self, path: &Path, e: &Entry) {
        if e.kind == Kind::File
            && e.nlink <= 1
            && !e.is_dataless()
            && self.opts.big_files.is_some_and(|min| e.allocated >= min)
        {
            self.big.lock().unwrap().push(BigFile {
                path: path.to_path_buf(),
                allocated: e.allocated,
                private: e.private,
                atime: e.atime,
                mtime: e.mtime,
            });
        }
    }

    /// Count the blocks of one file (once per inode). A file that shares
    /// blocks with clones comes back with its extents.
    fn account(&self, path: &Path, e: &Entry) -> Option<Shared> {
        if e.is_dataless() {
            // Nothing on the disk on a Mac; a cloud file on Windows can be partly
            // here, and what is here is counted (from the entry, not its contents).
            self.plain.fetch_add(e.allocated, Ordering::Relaxed);
            return None;
        }
        if e.kind != Kind::File || !e.may_share_blocks() || e.shared() == 0 {
            // Its shared bytes, if any, are only shared with a snapshot.
            self.plain.fetch_add(e.allocated, Ordering::Relaxed);
            return None;
        }
        if let Some(s) = self.clones.lock().unwrap().measured.get(&e.clone_id) {
            return s.clone();
        }
        let read = extents::physical(path, BLOCK).ok().map(|mut x| {
            let mapped = union_len(&mut x);
            (Arc::<[(u64, u64)]>::from(x), mapped)
        });
        let mut clones = self.clones.lock().unwrap();
        if let Some(s) = clones.measured.get(&e.clone_id) {
            // Measured meanwhile, from another of its clones.
            return s.clone();
        }
        match &read {
            // Allocated but not mapped to extents: APFS reserves the tail of
            // small sparse files.
            Some((_, mapped)) => self
                .plain
                .fetch_add(e.allocated.saturating_sub(*mapped), Ordering::Relaxed),
            None => {
                clones.uncertain += e.shared();
                self.plain.fetch_add(e.allocated, Ordering::Relaxed)
            }
        };
        clones.measured.insert(e.clone_id, read.clone());
        read
    }
}

struct Walked {
    /// Totals as reported for this folder.
    node: Node,
    /// The same without the hard links still in `links`, which the parent
    /// adds once it has merged its children's.
    base: Totals,
    links: Links,
    /// Of the files counted in `base`.
    blocks: Blocks,
    unreadable: Vec<PathBuf>,
}

/// Allocated bytes of `path`, a folder (every file in it once) or a file: 0
/// when it doesn't exist, `None` when it can't be read.
pub fn size_of(path: &Path) -> Option<u64> {
    measured(path, |t| t.allocated, |_| true)
}

/// What deleting `path` frees at once: a folder's private bytes (what is
/// hard-linked from outside it, pnpm's store, or cloned, a copy Finder
/// made, frees nothing or less), a file's allocated ones, none while it
/// has another link. 0 when it doesn't exist, `None` when it can't be read.
pub fn freed_by(path: &Path) -> Option<u64> {
    measured(
        path,
        |t| t.private,
        |m| crate::portable::links(path, m) <= 1,
    )
}

/// What deleting the folder `path` doesn't free because a local snapshot
/// still holds it, until the snapshot goes ([`Totals::held`]). 0 for a file
/// or nothing, `None` when it can't be read.
pub fn held_by_snapshots(path: &Path) -> Option<u64> {
    measured(path, |t| t.held, |_| false)
}

/// A folder's `total`, or a file's allocated bytes when it `counts`.
fn measured(
    path: &Path,
    total: impl Fn(&Totals) -> u64,
    counts: impl Fn(&std::fs::Metadata) -> bool,
) -> Option<u64> {
    // Measuring must never download a cloud placeholder.
    crate::os::fs::forbid_dataless_materialization().ok()?;
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => {
            let opts = Options {
                max_depth: 0,
                min_node: u64::MAX,
                big_files: None,
            };
            scan(path, &opts).ok().map(|s| total(&s.root.totals))
        }
        Ok(m) if !counts(&m) => Some(0),
        Ok(m) => Some(crate::portable::allocated(path, &m)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Some(0),
        Err(_) => None,
    }
}

pub fn scan(root: &Path, opts: &Options) -> io::Result<Scan> {
    // Every scan, whoever asks: a listing must never download a cloud folder.
    crate::os::fs::forbid_dataless_materialization()?;
    if !crate::privacy::may_open(root) {
        return Err(crate::portable::denied());
    }
    // Whoever calls it: listing a cloud placeholder must never download it.
    crate::os::fs::forbid_dataless_materialization()?;
    let dev = crate::os::fs::dev_of(root)?;
    // Fails loudly instead of reporting an empty tree.
    bulk::open_dir(root)?;
    let started = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let ctx = Ctx {
        dev,
        opts,
        cold_before: started - COLD_AGE,
        plain: AtomicU64::new(0),
        clones: Mutex::new(Clones::default()),
        big: Mutex::new(Vec::new()),
    };
    let mut w = walk(root, 0, &ctx);
    // Links to these files live outside the scanned tree (or in folders we
    // couldn't read), but their blocks are still used here.
    for l in w.links.values() {
        w.blocks.add(ctx.account(&l.path, &l.entry));
    }
    w.blocks.coalesce();
    let clones = ctx.clones.into_inner().unwrap();
    let real = ctx.plain.into_inner() + w.blocks.covered();
    let t = w.node.totals;
    Ok(Scan {
        real,
        shared_once: real.saturating_sub(t.private),
        shared_uncertain: clones.uncertain,
        root: w.node,
        unreadable: w.unreadable,
        big_files: ctx.big.into_inner().unwrap(),
    })
}

fn walk(dir: &Path, depth: usize, ctx: &Ctx) -> Walked {
    let mut base = Totals {
        dirs: 1,
        ..Totals::default()
    };
    let mut links = Links::new();
    // A folder that would show a privacy prompt counts as unreadable when
    // prompts are being avoided (see crate::privacy).
    let listed = if crate::privacy::may_open(dir) {
        bulk::read_dir(dir)
    } else {
        Err(crate::portable::denied())
    };
    let entries = match listed {
        // A volume mounted here: its folder was listed above with this
        // volume's device (the folder it covers), but what's in it is the
        // other volume's, which this scan doesn't cross into.
        Ok(e) if e.first().is_some_and(|f| f.dev != ctx.dev) => {
            base.dirs = 0;
            base.other_volumes = 1;
            return Walked {
                node: Node {
                    path: dir.to_path_buf(),
                    totals: base,
                    children: Vec::new(),
                },
                base,
                links,
                blocks: Blocks::default(),
                unreadable: Vec::new(),
            };
        }
        Ok(e) => e,
        Err(_) => {
            base.unreadable_dirs = 1;
            return Walked {
                node: Node {
                    path: dir.to_path_buf(),
                    totals: base,
                    children: Vec::new(),
                },
                base,
                links,
                blocks: Blocks::default(),
                unreadable: vec![dir.to_path_buf()],
            };
        }
    };

    let mut blocks = Blocks::default();
    let mut subdirs = Vec::new();
    let mut unreadable = Vec::new();
    for e in entries {
        match e.kind {
            // Listed, but its attributes couldn't be read: not a 0-byte
            // file, nor a folder with nothing in it, but unknown.
            _ if e.error != 0 => {
                base.unreadable_dirs += 1;
                if unreadable.len() < UNREADABLE_SAMPLE {
                    unreadable.push(dir.join(&e.name));
                }
            }
            // Another volume: by its device, or mounted here though it
            // shows the covered folder's (`/Volumes/*`, a disk image).
            Kind::Dir if e.dev != ctx.dev || e.mount_point => base.other_volumes += 1,
            // Cloud-only folder: its listing isn't local; don't fetch it.
            Kind::Dir if e.is_dataless() => base.dataless_files += 1,
            Kind::Dir => subdirs.push(dir.join(&e.name)),
            _ if e.nlink > 1 => {
                let path = dir.join(&e.name);
                links
                    .entry((e.dev, e.inode))
                    .and_modify(|l| l.seen += 1)
                    .or_insert(Link {
                        seen: 1,
                        entry: e,
                        path,
                    });
            }
            _ => {
                base.add_file(&e, ctx.cold_before);
                let path = dir.join(&e.name);
                blocks.add(ctx.account(&path, &e));
                ctx.note_big(&path, &e);
            }
        }
    }

    let walked: Vec<Walked> = subdirs
        .par_iter()
        .map(|d| walk(d, depth + 1, ctx))
        .collect();
    let mut children = Vec::new();
    for w in walked {
        base.add(&w.base);
        blocks.merge(w.blocks);
        merge(&mut links, w.links);
        if unreadable.len() < UNREADABLE_SAMPLE {
            unreadable.extend(w.unreadable);
            unreadable.truncate(UNREADABLE_SAMPLE);
        }
        if depth < ctx.opts.max_depth && w.node.totals.allocated >= ctx.opts.min_node {
            children.push(w.node);
        }
    }
    // Hard links all found below here: count the file once, as ours.
    links.retain(|_, l| {
        if l.seen < l.entry.nlink {
            return true;
        }
        base.add_file(&l.entry, ctx.cold_before);
        blocks.add(ctx.account(&l.path, &l.entry));
        false
    });
    base.twice = blocks.coalesce();
    let mut totals = base;
    for l in links.values() {
        totals.add_linked(&l.entry, ctx.cold_before);
        if l.entry.nlink == bulk::LINKS_UNKNOWN {
            totals.links_unknown += l.entry.private;
        } else {
            totals.linked_elsewhere += l.entry.private;
        }
    }
    children.sort_by_key(|n| std::cmp::Reverse(n.totals.allocated));
    Walked {
        node: Node {
            path: dir.to_path_buf(),
            totals,
            children,
        },
        base,
        links,
        blocks,
        unreadable,
    }
}

fn merge(into: &mut Links, mut from: Links) {
    if from.len() > into.len() {
        std::mem::swap(into, &mut from);
    }
    for (k, l) in from {
        match into.get_mut(&k) {
            Some(x) => x.seen += l.seen,
            None => {
                into.insert(k, l);
            }
        }
    }
}

// What these tests assert is macOS: its folders, tools and file system.
#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    #[cfg(target_os = "macos")]
    use std::process::Command;

    #[test]
    fn union_merges_overlaps() {
        let mut v = vec![(10, 10), (0, 5), (15, 10), (40, 1)];
        assert_eq!(union_len(&mut v), 5 + 15 + 1);
        assert_eq!(union_len(&mut []), 0);
    }

    fn write(path: &Path, len: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        // Non-repeating content so APFS can't compress it away.
        let data: Vec<u8> = (0..len as u32)
            .map(|i| (i.wrapping_mul(2654435761) >> 13) as u8)
            .collect();
        fs::write(path, data).unwrap();
        // APFS reports a private size of 0 until dirty data is flushed.
        // Opened for writing: Windows flushes only a handle that may write.
        fs::OpenOptions::new()
            .write(true)
            .open(path)
            .unwrap()
            .sync_all()
            .unwrap();
    }

    fn opts(min: u64) -> Options {
        Options {
            max_depth: 6,
            min_node: min,
            big_files: None,
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn clones_are_counted_once() {
        let t = tempfile::tempdir().unwrap();
        write(&t.path().join("a/orig.bin"), 8_000_000);
        fs::create_dir(t.path().join("b")).unwrap();
        assert!(
            Command::new("cp")
                .arg("-c")
                .arg(t.path().join("a/orig.bin"))
                .arg(t.path().join("b/clone.bin"))
                .status()
                .unwrap()
                .success()
        );
        write(&t.path().join("c/own.bin"), 2_000_000);

        let s = scan(t.path(), &opts(0)).unwrap();
        let tot = s.root.totals;
        assert_eq!(tot.files, 3);
        // du-style allocation counts the clone twice ...
        assert!(tot.allocated >= 18_000_000, "{tot:?}");
        // ... but only the independent file is private ...
        assert!(
            tot.private >= 2_000_000 && tot.private < 3_000_000,
            "{tot:?}"
        );
        // ... and the clone pair is counted once.
        assert!(
            s.shared_once >= 8_000_000 && s.shared_once < 9_000_000,
            "{}",
            s.shared_once
        );
        assert!(s.real < tot.allocated);
        assert_eq!(s.shared_uncertain, 0);
    }

    #[cfg(target_os = "macos")]
    fn clone(from: &Path, to: &Path) {
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        assert!(
            Command::new("cp")
                .arg("-c")
                .arg(from)
                .arg(to)
                .status()
                .unwrap()
                .success()
        );
    }

    const MIB: u64 = 1 << 20;

    #[cfg(target_os = "macos")]
    #[test]
    fn a_modified_clone_is_counted_once() {
        // Clone 8 MiB, then overwrite 1 MiB of the clone: it gets its own
        // clone ID but still shares 7 MiB with the original.
        let t = tempfile::tempdir().unwrap();
        let (orig, copy) = (t.path().join("a/orig.bin"), t.path().join("b/copy.bin"));
        write(&orig, 8 * MIB as usize);
        clone(&orig, &copy);
        let f = fs::OpenOptions::new().write(true).open(&copy).unwrap();
        std::os::unix::fs::FileExt::write_all_at(&f, &vec![1u8; MIB as usize], 2 * MIB).unwrap();
        f.sync_all().unwrap();

        let s = scan(t.path(), &opts(0)).unwrap();
        assert_eq!(s.root.totals.allocated, 16 * MIB, "du counts both copies");
        assert_eq!(s.root.totals.private, 2 * MIB, "1 MiB of each is its own");
        assert_eq!(s.real, 9 * MIB, "7 MiB shared + 1 + 1");
        assert_eq!(s.shared_once, 7 * MIB);
        assert_eq!(s.shared_uncertain, 0);
    }

    #[test]
    fn hard_links_are_counted_once() {
        let t = tempfile::tempdir().unwrap();
        let (a, b) = (t.path().join("x/data.bin"), t.path().join("y/link.bin"));
        write(&a, 8 * MIB as usize);
        fs::create_dir(t.path().join("y")).unwrap();
        fs::hard_link(&a, &b).unwrap();

        // Both links inside: one file, fully reclaimable.
        let s = scan(t.path(), &opts(0)).unwrap();
        let tot = s.root.totals;
        assert_eq!(
            (tot.files, tot.allocated, tot.private),
            (1, 8 * MIB, 8 * MIB)
        );
        assert_eq!(tot.linked_elsewhere, 0);
        assert_eq!(s.real, 8 * MIB);
        // Each child holds one link: there, deleting it frees nothing.
        for child in &s.root.children {
            let c = child.totals;
            assert_eq!(
                (c.files, c.allocated, c.private),
                (1, 8 * MIB, 0),
                "{child:?}"
            );
            assert_eq!(c.linked_elsewhere, 8 * MIB);
        }

        // Scanning only one side: the file is used here but not reclaimable.
        let s = scan(&t.path().join("y"), &opts(0)).unwrap();
        let tot = s.root.totals;
        assert_eq!(
            (tot.allocated, tot.private, tot.linked_elsewhere),
            (8 * MIB, 0, 8 * MIB)
        );
        assert_eq!(s.real, 8 * MIB);
    }

    /// A pnpm `node_modules` is hard links into its store: deleting it
    /// frees nothing, however big it is, and that's what's said freed.
    #[cfg(target_os = "macos")]
    #[test]
    fn what_deleting_frees_leaves_out_what_is_linked_elsewhere() {
        let t = tempfile::tempdir().unwrap();
        let store = t.path().join("store/pkg.js");
        write(&store, 8 * MIB as usize);
        let modules = t.path().join("app/node_modules");
        fs::create_dir_all(&modules).unwrap();
        fs::hard_link(&store, modules.join("pkg.js")).unwrap();
        write(&modules.join("own.js"), MIB as usize);
        assert_eq!(size_of(&modules), Some(9 * MIB));
        assert_eq!(freed_by(&modules), Some(MIB));
        // A file with another link frees nothing either; one without, all.
        assert_eq!(freed_by(&modules.join("pkg.js")), Some(0));
        assert_eq!(freed_by(&modules.join("own.js")), Some(MIB));
        assert_eq!(freed_by(&t.path().join("gone")), Some(0));
        assert_eq!(held_by_snapshots(&t.path().join("gone")), Some(0));
    }

    /// Only what a snapshot alone keeps is said held by it: a link outside
    /// (pnpm's store) or a clone keeps the blocks whatever the snapshot does.
    #[cfg(target_os = "macos")]
    #[test]
    fn what_a_snapshot_holds_leaves_out_links_and_clones() {
        let t = tempfile::tempdir().unwrap();
        write(&t.path().join("f"), 8 * MIB as usize);
        let mut e = bulk::read_dir(t.path()).unwrap().remove(0);
        let count = |e: &Entry, linked: bool| {
            let mut t = Totals::default();
            if linked {
                t.add_linked(e, 0);
            } else {
                t.add_file(e, 0);
            }
            t.held
        };
        e.ext_flags = 0;
        assert_eq!(count(&e, false), 0, "all its own");
        // In a snapshot: none of it is private any more.
        e.private = 0;
        assert_eq!(count(&e, false), 8 * MIB);
        assert_eq!(count(&e, true), 0, "a link outside keeps it");
        // EF_MAY_SHARE_BLOCKS: maybe a clone's.
        e.ext_flags = 1;
        assert!(e.may_share_blocks());
        assert_eq!(count(&e, false), 0);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn small_sparse_files_count_what_apfs_reserves() {
        // APFS reserves the whole length of a small sparse file although its
        // private size and extents cover only the written part.
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("sparse.bin");
        let f = fs::File::create(&p).unwrap();
        f.set_len(16 * MIB).unwrap();
        std::os::unix::fs::FileExt::write_all_at(&f, &[1u8; 4096], 4 * MIB).unwrap();
        f.sync_all().unwrap();
        let allocated = std::os::unix::fs::MetadataExt::blocks(&f.metadata().unwrap()) * 512;
        let s = scan(t.path(), &opts(0)).unwrap();
        assert_eq!(s.real, allocated);
    }

    #[test]
    fn tree_is_sorted_and_pruned_but_totals_stay_complete() {
        let t = tempfile::tempdir().unwrap();
        write(&t.path().join("big/x.bin"), 3_000_000);
        write(&t.path().join("small/y.bin"), 10_000);
        write(&t.path().join("top.bin"), 1_000);

        let s = scan(t.path(), &opts(1_000_000)).unwrap();
        let names: Vec<_> = s
            .root
            .children
            .iter()
            .map(|n| n.path.file_name().unwrap().to_owned())
            .collect();
        assert_eq!(names, ["big"], "small subtree pruned from the tree");
        assert_eq!(s.root.totals.files, 3, "but still counted");
        assert_eq!(s.root.totals.dirs, 3);
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_dirs_are_reported_not_fatal() {
        let t = tempfile::tempdir().unwrap();
        write(&t.path().join("locked/secret.bin"), 1_000);
        let locked = t.path().join("locked");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        let s = scan(t.path(), &opts(0));
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        let s = s.unwrap();
        assert_eq!(s.root.totals.unreadable_dirs, 1);
        assert_eq!(s.unreadable, [locked]);
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_are_not_followed() {
        let t = tempfile::tempdir().unwrap();
        write(&t.path().join("real/data.bin"), 4_000_000);
        std::os::unix::fs::symlink(t.path().join("real"), t.path().join("alias")).unwrap();
        let s = scan(t.path(), &opts(0)).unwrap();
        assert_eq!(s.root.totals.files, 2, "data.bin + the symlink itself");
        assert!(s.root.totals.allocated < 5_000_000);
    }

    // A disk image mounted inside the scanned folder: its folder is listed with
    // this volume's device, but nothing in it is this volume's.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_volume_mounted_inside_is_not_crossed_into() {
        let t = tempfile::tempdir().unwrap();
        let (img, mnt) = (t.path().join("v.dmg"), t.path().join("root/mnt"));
        fs::create_dir_all(&mnt).unwrap();
        let hdiutil = |args: &[&std::ffi::OsStr]| {
            Command::new("/usr/bin/hdiutil")
                .args(args)
                .status()
                .is_ok_and(|s| s.success())
        };
        let made = hdiutil(&[
            "create".as_ref(),
            "-quiet".as_ref(),
            "-size".as_ref(),
            "16m".as_ref(),
            "-fs".as_ref(),
            "APFS".as_ref(),
            img.as_os_str(),
        ]) && hdiutil(&[
            "attach".as_ref(),
            "-quiet".as_ref(),
            "-nobrowse".as_ref(),
            "-mountpoint".as_ref(),
            mnt.as_os_str(),
            img.as_os_str(),
        ]);
        if !made {
            eprintln!("no disk image could be mounted: skipped");
            return;
        }
        struct Detach<'a>(&'a Path);
        impl Drop for Detach<'_> {
            fn drop(&mut self) {
                let _ = Command::new("/usr/bin/hdiutil")
                    .args(["detach".as_ref(), "-force".as_ref(), self.0.as_os_str()])
                    .status();
            }
        }
        let _detach = Detach(&mnt);
        write(&mnt.join("inside.bin"), 4_000_000);
        write(&t.path().join("root/outside.bin"), 1_000_000);
        let s = scan(&t.path().join("root"), &opts(0)).unwrap();
        let totals = s.root.totals;
        assert_eq!(totals.files, 1, "{totals:?}");
        assert_eq!(totals.other_volumes, 1, "{totals:?}");
        assert!(totals.allocated < 2_000_000, "{totals:?}");
    }

    #[test]
    fn the_mean_age_weighs_files_by_size() {
        let t = tempfile::tempdir().unwrap();
        let day = 86_400;
        let at = |rel: &str, len: usize, days: u64| {
            let p = t.path().join(rel);
            write(&p, len);
            let when =
                std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 - days * day);
            fs::File::options()
                .write(true)
                .open(&p)
                .unwrap()
                .set_modified(when)
                .unwrap();
        };
        // Three quarters of the bytes 40 days old, a quarter 0 days old.
        at("old/a.bin", 3_000_000, 40);
        at("new/b.bin", 1_000_000, 0);
        let tot = scan(t.path(), &opts(0)).unwrap().root.totals;
        let age = (1_700_000_000 - tot.mean_mtime().unwrap()) / day as i64;
        assert!((29..=31).contains(&age), "{age} days, {tot:?}");
        assert_eq!(Totals::default().mean_mtime(), None);
    }

    #[test]
    fn bytes_unmodified_for_a_year_are_cold() {
        let t = tempfile::tempdir().unwrap();
        let now = std::time::SystemTime::now();
        let aged = |rel: &str, len: usize, days: u64| {
            let p = t.path().join(rel);
            write(&p, len);
            fs::File::options()
                .write(true)
                .open(&p)
                .unwrap()
                .set_modified(now - std::time::Duration::from_secs(days * 86_400))
                .unwrap();
            crate::portable::allocated(&p, &fs::metadata(&p).unwrap())
        };
        let old = aged("old/a.bin", 3_000_000, 400);
        let older = aged("mixed/b.bin", 1_000_000, 900);
        aged("mixed/c.bin", 2_000_000, 300);
        aged("new.bin", 500_000, 0);
        let s = scan(t.path(), &opts(0)).unwrap();
        assert_eq!(s.root.totals.cold, old + older);
        let cold_of = |name: &str| {
            s.root
                .children
                .iter()
                .find(|n| n.path.ends_with(name))
                .unwrap()
                .totals
                .cold
        };
        assert_eq!(cold_of("old"), old);
        assert_eq!(cold_of("mixed"), older);
    }

    #[test]
    fn big_files_are_listed_only_when_asked() {
        let t = tempfile::tempdir().unwrap();
        let big = t.path().join("a/b/big.bin");
        write(&big, 3 * MIB as usize);
        let at = |secs| std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
        fs::File::options()
            .write(true)
            .open(&big)
            .unwrap()
            .set_times(
                fs::FileTimes::new()
                    .set_accessed(at(1_600_000_000))
                    .set_modified(at(1_500_000_000)),
            )
            .unwrap();
        write(&t.path().join("a/small.bin"), MIB as usize);
        // A hard-linked file: deleting one name frees nothing.
        write(&t.path().join("c/linked.bin"), 3 * MIB as usize);
        fs::hard_link(t.path().join("c/linked.bin"), t.path().join("c/again.bin")).unwrap();

        let none = scan(t.path(), &opts(0)).unwrap();
        assert!(none.big_files.is_empty());
        let o = Options {
            big_files: Some(2 * MIB),
            ..opts(0)
        };
        let s = scan(t.path(), &o).unwrap();
        let allocated = crate::portable::allocated(&big, &fs::metadata(&big).unwrap());
        assert_eq!(
            s.big_files,
            [BigFile {
                path: big.clone(),
                allocated,
                private: allocated,
                atime: 1_600_000_000,
                mtime: 1_500_000_000,
            }]
        );
        // Listing them changes nothing else.
        assert_eq!(s.root.totals, none.root.totals);
        // And reads no file: its access time is as it was.
        assert_eq!(
            crate::portable::atime(&fs::metadata(&big).unwrap()),
            1_600_000_000
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn shared_bytes_of_clones_are_told_apart() {
        let t = tempfile::tempdir().unwrap();
        write(&t.path().join("a/orig.bin"), 4 * MIB as usize);
        clone(&t.path().join("a/orig.bin"), &t.path().join("b/copy.bin"));
        write(&t.path().join("c/own.bin"), MIB as usize);
        let tot = scan(t.path(), &opts(0)).unwrap().root.totals;
        // Both sides of the clone pair share all of their blocks.
        assert_eq!(tot.cloned, 8 * MIB, "{tot:?}");
        assert_eq!(tot.allocated - tot.private, tot.cloned);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_folder_of_copies_is_measured_by_what_it_really_takes() {
        // What Chrome leaves when it's killed: copies of the same files,
        // in their own folders, sharing every block.
        let t = tempfile::tempdir().unwrap();
        write(&t.path().join("app/bin"), 4 * MIB as usize);
        for n in 0..3 {
            clone(
                &t.path().join("app/bin"),
                &t.path().join(format!("left/{n}/bin")),
            );
        }
        // One modified: 1 MiB of it its own, the rest still shared.
        let edited = t.path().join("left/2/bin");
        let mut f = fs::OpenOptions::new().write(true).open(&edited).unwrap();
        std::io::Write::write_all(&mut f, &[9u8; MIB as usize]).unwrap();
        f.sync_all().unwrap();
        write(&t.path().join("left/own.bin"), MIB as usize);

        let s = scan(t.path(), &opts(0)).unwrap();
        let find = |name: &str| -> Totals {
            let at = t.path().join(name);
            fn find<'a>(n: &'a Node, at: &Path) -> Option<&'a Node> {
                if n.path == at {
                    return Some(n);
                }
                n.children.iter().find_map(|c| find(c, at))
            }
            find(&s.root, &at).unwrap().totals
        };
        let (left, one, app) = (find("left"), find("left/0"), find("app"));
        assert_eq!(left.allocated, 3 * 4 * MIB + MIB, "{left:?}");
        // The three copies take 4 MiB, the edit 1 MiB more and the other
        // file 1 MiB: the rest is counted twice.
        assert_eq!(left.allocated - left.twice, 6 * MIB, "{left:?}");
        // Alone, a copy counts nothing twice; nor does the original.
        assert_eq!((one.twice, app.twice), (0, 0));
        // The whole tree shares the copies' blocks with the original too.
        assert_eq!(s.root.totals.twice, 3 * 4 * MIB - MIB);
        assert_eq!(s.real, s.root.totals.allocated - s.root.totals.twice);
    }
}
