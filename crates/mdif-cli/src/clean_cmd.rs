//! `mdif clean`: the clean-ups a suggestion offers, done when asked (see
//! mdif_core::clean). Each path is checked again first, and refused unless
//! it is still what was suggested; the rest go ahead.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use mdif_core::clean::{self, Done, Step};
use mdif_core::text::printable;
use mdif_core::units::bytes;
use mdif_core::watch::unix_now;
use mdif_core::{docker, scan, worktrees};
use serde_json::json;

use crate::watch_cmd::{home, tilde};

pub fn clean(
    db: &Path,
    volume: &Path,
    paths: &[PathBuf],
    dry_run: bool,
    json_out: bool,
) -> Result<()> {
    let home = home();
    let keep = crate::keep_cmd::load(db)?;
    // A local snapshot and Docker's items go by their names, not paths. A
    // path is made whole and rebuilt from its parts: a trailing `/` would
    // make a link to a folder count as the folder.
    let paths: Vec<PathBuf> = paths
        .iter()
        .map(|p| match clean::snapshot_date(p) {
            _ if docker::is_item(p) => p.clone(),
            Some(_) => p.clone(),
            None => std::path::absolute(p)
                .unwrap_or_else(|_| p.clone())
                .components()
                .collect(),
        })
        .collect();
    // Docker, asked once, right before: only what's still as shown goes.
    // What's old is asked when it's done, Docker started for it if need be.
    // (Docker and Time Machine are a Mac's alone so far: elsewhere their
    // names go to `clean::plan`, which says so.)
    let mac = cfg!(target_os = "macos");
    let one_item = |p: &PathBuf| mac && docker::is_item(p) && p != Path::new(docker::OLD);
    let snapshot = |p: &PathBuf| mac && clean::snapshot_date(p).is_some();
    let docker_now = paths.iter().any(one_item).then(|| docker::report(&home));
    // Only worth running tmutil when one of them is a snapshot.
    let snapshots = if paths.iter().any(snapshot) {
        mdif_core::apfs::local_snapshots(volume).map_err(|e| format!("{e:#}"))
    } else {
        Ok(Vec::new())
    };
    // Only worth running git when one of them is a worktree.
    let finished = if paths.iter().any(|p| p.join(".git").is_file()) {
        worktrees::finished(&home, unix_now())
    } else {
        Vec::new()
    };
    // Only worth reading the history when one of them is an app.
    let churning = if paths
        .iter()
        .any(|p| p.extension().is_some_and(|e| e == "app"))
    {
        churning(db)
    } else {
        Vec::new()
    };
    let mut steps: Vec<Step> = Vec::new();
    let mut failed: Vec<(PathBuf, String)> = Vec::new();
    for p in &paths {
        let step = match (&snapshots, &docker_now) {
            (_, Some(now)) if one_item(p) => match &now.why {
                Some(why) => Err(why.clone()),
                None => docker::check(p, now).map(|removal| Step::Docker {
                    name: p.clone(),
                    removal,
                }),
            },
            _ if !snapshot(p) => clean::plan(p, &home, &keep, &finished, &churning),
            (Ok(listed), _) => clean::snapshot(p, listed, volume),
            (Err(why), _) => Err(why.clone()),
        };
        match step {
            Ok(s) => steps.push(s),
            Err(why) => failed.push((p.clone(), why)),
        }
    }

    // The snapshots that keep what's deleted now, when something is.
    let count = || mdif_core::apfs::local_snapshots(volume).map_or(0, |l| l.len());
    let mut keeping = if mac && steps.iter().any(deletes) {
        count()
    } else {
        0
    };
    let held = |s: &Step, keeping: usize| {
        if keeping > 0 {
            clean::held_by_snapshots(s)
        } else {
            0
        }
    };

    if dry_run {
        // What's in use would be refused when done: said now.
        steps.retain(|s| match clean::in_use(s, &home) {
            Some(why) => {
                failed.push((s.path().to_path_buf(), why));
                false
            }
            None => true,
        });
        if json_out {
            let would: Vec<(&Step, u64)> = steps.iter().map(|s| (s, held(s, keeping))).collect();
            let out = would_value(&would, &failed, keeping);
            println!("{}", serde_json::to_string_pretty(&out)?);
        } else {
            for s in &steps {
                let verb = match s {
                    Step::RemoveWorktree(_) => "Would remove (git worktree remove)",
                    Step::Trash { .. } => "Would move to the Trash",
                    Step::Delete(_) => "Would delete",
                    Step::Empty { .. } => "Would empty",
                    Step::EmptyTrash(_) if cfg!(windows) => "Would empty the Recycle Bin",
                    Step::EmptyTrash(_) => "Would empty the Trash",
                    Step::FinderTrash(_) => "Would move to the Trash with Finder",
                    Step::Restart { .. } => "Would restart a helper of",
                    Step::DeleteSnapshot { .. } => "Would delete the local snapshot",
                    Step::Docker { .. } => "Would remove from Docker",
                    Step::DockerOld => {
                        "Would start Docker if need be, and remove what it hasn't used in a week"
                    }
                    Step::DeleteRuntime { .. } => "Would delete the simulator runtime",
                    Step::Simulator { erase: true, .. } => "Would erase the simulator",
                    Step::Simulator { .. } => "Would delete the simulator",
                    Step::DeleteImage { .. } => "Would delete the Android system image",
                    Step::DeleteAvd { .. } => "Would delete the Android emulator",
                };
                println!("{verb}: {}", printable(&tilde(&s.path().to_string_lossy())));
            }
            for (_, why) in &failed {
                println!("Refused: {}", printable(why));
            }
        }
        return Ok(());
    }

    let before = mdif_core::os::fs::statfs(volume)?.avail;
    let docker_disk = docker_now.as_ref().and_then(|r| r.disk);
    let mut done: Vec<(Done, Option<u64>)> = Vec::new();
    // What goes through Finder goes at once: one password, not one each.
    let (finder, steps): (Vec<Step>, Vec<Step>) = steps
        .into_iter()
        .partition(|s| matches!(s, Step::FinderTrash(_)));
    if !finder.is_empty() {
        let paths: Vec<PathBuf> = finder.iter().map(|s| s.path().to_path_buf()).collect();
        match clean::finder_trash(&paths) {
            Ok(()) => done.extend(paths.into_iter().map(|path| {
                (
                    Done {
                        path,
                        how: "trashed",
                        ..Default::default()
                    },
                    None,
                )
            })),
            Err(why) => failed.extend(paths.into_iter().map(|p| (p, why.clone()))),
        }
    }
    // Started and not finished (a deletion that stopped part-way): what it
    // removed before is gone all the same.
    let mut broke_off: Vec<PathBuf> = Vec::new();
    let mut still_held = 0;
    for s in &steps {
        let keeps = held(s, keeping);
        // What goes to the Trash still takes its space there.
        let size = matches!(s, Step::Trash { .. })
            .then(|| scan::freed_by(s.path()))
            .flatten();
        match clean::run(s, &home) {
            Ok(d) => {
                if let Step::Restart { helper, .. } = s {
                    restarted(db, helper);
                }
                still_held += keeps;
                done.push((d, size))
            }
            Err(why) => {
                if matches!(
                    s,
                    Step::Delete(_)
                        | Step::Empty { .. }
                        | Step::EmptyTrash(_)
                        | Step::Docker { .. }
                ) {
                    broke_off.push(s.path().to_path_buf());
                }
                failed.push((s.path().to_path_buf(), why))
            }
        }
    }
    // Docker Desktop gives back what went from its disk image a few seconds
    // later: waited for, so what's freed is counted.
    let from_docker = done.iter().any(|(d, _)| d.how == "docker");
    let docker_changed = from_docker || done.iter().any(|(d, _)| d.how == "docker-old");
    if let Some(disk) = docker_disk.filter(|_| from_docker) {
        docker::settle(&home, disk);
    }
    // Nothing done frees nothing, whatever else changed on the disk meanwhile.
    let touched = !done.is_empty() || !broke_off.is_empty();
    let freed = if touched {
        mdif_core::os::fs::statfs(volume)?
            .avail
            .saturating_sub(before)
    } else {
        0
    };
    if touched {
        crate::watch_cmd::record_clean(db, freed);
        // What went to the Trash is there now too.
        let mut changed: Vec<PathBuf> = done
            .iter()
            .filter(|(d, _)| !d.how.starts_with("docker"))
            .map(|(d, _)| d.path.clone())
            .chain(broke_off.iter().filter(|p| p.is_absolute()).cloned())
            .collect();
        // (Windows measures its Recycle Bin when the report is made.)
        if !cfg!(windows) && done.iter().any(|(d, _)| d.how == "trashed") {
            changed.push(home.join(".Trash"));
        }
        if docker_changed {
            changed.push(home.join(docker::FOLDER));
        }
        crate::space_cmd::patch(db, &changed);
    }
    // Snapshots deleted with it: only those left hold anything.
    if still_held > 0 && done.iter().any(|(d, _)| d.how == "released") {
        keeping = count();
        if keeping == 0 {
            still_held = 0;
        }
    }
    let in_trash: u64 = done.iter().filter_map(|(_, s)| *s).sum();

    if json_out {
        let out = cleaned_value(&done, &failed, freed, in_trash, (still_held, keeping));
        println!("{}", serde_json::to_string_pretty(&out)?);
    } else {
        for (d, size) in &done {
            let shown = printable(&tilde(&d.path.to_string_lossy())).into_owned();
            match d.how {
                "trashed" => {
                    let bin = if cfg!(windows) {
                        "the Recycle Bin"
                    } else {
                        "the Trash"
                    };
                    println!(
                        "Moved to {bin}: {shown}{}",
                        size.map_or(String::new(), |s| format!(
                            " ({} comes back once {bin} is emptied)",
                            bytes(s)
                        ))
                    )
                }
                "deleted" => println!("Deleted: {shown}"),
                "emptied" => println!("Emptied: {shown}"),
                "erased" if cfg!(windows) => println!("Emptied the Recycle Bin"),
                "erased" => println!("Emptied the Trash"),
                "restarted" => println!("Restarted a helper of {shown}"),
                "released" => println!("Deleted the local snapshot {shown}"),
                "docker" => println!("Removed from Docker: {shown}"),
                "docker-old" | "runtime" | "reset" => {
                    println!("{}", printable(d.note.as_deref().unwrap_or(&shown)))
                }
                _ => println!("Removed: {shown} (its branch stays)"),
            }
        }
        for (_, why) in &failed {
            println!("Not done: {}", printable(why));
        }
        if !done.is_empty() || freed > 0 {
            println!("The disk has {} more free.", bytes(freed));
        }
        if still_held >= HELD_WORTH_SAYING {
            println!(
                "{} of it is still held by {}: it comes back when they go, within a day, or \
                 sooner when macOS needs the room.",
                bytes(still_held),
                match keeping {
                    1 => "a local Time Machine snapshot".to_string(),
                    n => format!("{n} local Time Machine snapshots"),
                }
            );
        }
    }
    // With --json the reasons are in what was printed.
    if !json_out && !failed.is_empty() && done.is_empty() {
        bail!("nothing was cleaned");
    }
    Ok(())
}

/// Less than this still held by snapshots isn't worth a line (the app's too).
const HELD_WORTH_SAYING: u64 = 100_000_000;

/// Whether `s` deletes or empties a folder for good: its space is expected
/// back at once.
fn deletes(s: &Step) -> bool {
    matches!(
        s,
        Step::Delete(_) | Step::Empty { .. } | Step::EmptyTrash(_) | Step::RemoveWorktree(_)
    )
}

fn how(s: &Step) -> &'static str {
    match s {
        Step::RemoveWorktree(_) => "remove",
        Step::Trash { .. } => "trash",
        Step::Delete(_) => "delete",
        Step::Empty { .. } => "empty",
        Step::EmptyTrash(_) => "empty-trash",
        Step::FinderTrash(_) => "finder-trash",
        Step::Restart { .. } => "restart",
        Step::DeleteSnapshot { .. } => "snapshots",
        Step::Docker { .. } => "docker",
        Step::DockerOld => "docker-old",
        Step::DeleteRuntime { .. } => "runtime",
        Step::Simulator { .. } => "simulators",
        Step::DeleteImage { .. } | Step::DeleteAvd { .. } => "android",
    }
}

/// When a helper was restarted, so the suggestion can wait to see whether
/// that worked before offering it again (see mdif_core::suggest).
fn restarted(db: &Path, helper: &str) {
    if let Ok(store) = mdif_core::store::Store::open(db) {
        let _ = store.set_meta(
            &mdif_core::suggest::restarted_key(helper),
            &unix_now().to_string(),
        );
    }
}

/// The processes that keep rewriting the disk now: open churn incidents.
fn churning(db: &Path) -> Vec<String> {
    let Ok(store) = mdif_core::store::Store::open(db) else {
        return Vec::new();
    };
    let now = unix_now();
    store
        .incidents_since(now)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.live(now) && e.incident.kind == mdif_core::incidents::Kind::Churn)
        .map(|e| e.incident.subject)
        .collect()
}

/// What `mdif clean --dry-run --json` prints (the app's `WouldClean`): what
/// would go, with what `keeping` local snapshots would still hold of it, and
/// what wouldn't, with why.
fn would_value(
    would: &[(&Step, u64)],
    refused: &[(PathBuf, String)],
    keeping: usize,
) -> serde_json::Value {
    json!({
        "would": would.iter().map(|(s, held)| {
            let mut w = json!({"path": s.path(), "how": how(s)});
            if *held > 0 {
                w["held"] = json!(held);
            }
            w
        }).collect::<Vec<_>>(),
        "refused": refused.iter().map(|(p, why)| json!({"path": p, "why": why})).collect::<Vec<_>>(),
        "snapshots": keeping,
    })
}

/// What `mdif clean --json` prints (the app's `Cleaned`). `held`: what local
/// snapshots still hold of what was deleted, and how many there are.
fn cleaned_value(
    done: &[(Done, Option<u64>)],
    failed: &[(PathBuf, String)],
    freed: u64,
    in_trash: u64,
    held: (u64, usize),
) -> serde_json::Value {
    json!({
        "done": done.iter().map(|(d, size)| json!({
            "path": d.path,
            "how": d.how,
            "to": d.to,
            "size": size,
            "note": d.note,
        })).collect::<Vec<_>>(),
        "failed": failed.iter().map(|(p, why)| json!({"path": p, "why": why})).collect::<Vec<_>>(),
        "freed": freed,
        "in_trash": in_trash,
        "held": held.0,
        "snapshots": held.1,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(v: &serde_json::Value) -> Vec<String> {
        let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
        k.sort();
        k
    }

    /// The fixture the app's contract check decodes (app/Tests/clean.json),
    /// with every field a clean-up prints: a fresh history has nothing to
    /// clean, so the check couldn't see a done item otherwise.
    #[test]
    fn the_apps_clean_fixture_has_the_shape_a_clean_up_prints() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../app/Tests/clean.json")).unwrap();
        let done = Done {
            path: PathBuf::from("/x"),
            how: "trashed",
            to: Some(PathBuf::from("/t")),
            note: Some(String::new()),
        };
        let real = cleaned_value(
            &[(done, Some(1))],
            &[(PathBuf::from("/y"), String::new())],
            1,
            1,
            (1, 1),
        );
        assert_eq!(keys(&fixture), keys(&real));
        for d in fixture["done"].as_array().unwrap() {
            assert_eq!(keys(d), keys(&real["done"][0]));
        }
        for f in fixture["failed"].as_array().unwrap() {
            assert_eq!(keys(f), keys(&real["failed"][0]));
        }
        assert!(!fixture["done"].as_array().unwrap().is_empty());
    }

    /// The same for what's asked before (app/Tests/would-clean.json).
    #[test]
    fn the_apps_would_clean_fixture_has_the_shape_a_dry_run_prints() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../app/Tests/would-clean.json")).unwrap();
        let step = |p: &str| Step::Empty {
            path: PathBuf::from(p),
            owner: "x".into(),
        };
        let (a, b) = (step("/a"), step("/b"));
        let real = would_value(
            &[(&a, 1), (&b, 0)],
            &[(PathBuf::from("/y"), String::new())],
            1,
        );
        assert_eq!(keys(&fixture), keys(&real));
        for i in 0..2 {
            assert_eq!(keys(&fixture["would"][i]), keys(&real["would"][i]));
        }
        assert_eq!(keys(&fixture["refused"][0]), keys(&real["refused"][0]));
    }
}
