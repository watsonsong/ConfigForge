// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::artifact::publication::{digest, stage};

fn staged_file(source: &Source) -> &Path {
    let Source::File(path) = source else {
        panic!("expected a staged file")
    };
    path
}

fn fixture(root: &Path) -> (Journal, BTreeMap<PathBuf, Source>) {
    fs::create_dir_all(root.join(MANIFESTS)).unwrap();
    let mut changes = Vec::new();
    let mut sources = BTreeMap::new();
    let manifest = format!("{MANIFESTS}/{}.json", digest(b"target"));
    for (i, (name, old, new)) in [
        ("added", None, Some("new")),
        ("changed", Some("old"), Some("new")),
        ("removed", Some("old"), None),
        (&manifest[..], Some("old manifest"), Some("new manifest")),
    ]
    .into_iter()
    .enumerate()
    {
        let path = Path::new(name);
        if let Some(content) = old {
            fs::write(root.join(path), content).unwrap();
        }
        if let Some(content) = new {
            let source = root.join(format!("source-{i}"));
            fs::write(&source, content).unwrap();
            sources.insert(path.to_owned(), Source::File(source));
        }
        changes.push(Change::new(
            path,
            old.map(|s| digest(s.as_bytes())),
            new.map(|s| digest(s.as_bytes())),
        ));
    }
    (
        Journal {
            version: 1,
            id: "build-1234567890abcdef".into(),
            changes,
        },
        sources,
    )
}

fn interrupted(root: &Path) -> Journal {
    let (journal, sources) = fixture(root);
    journal.validate(root, &BTreeSet::new(), true).unwrap();
    save(&root.join(PENDING), &serde_json::to_vec(&journal).unwrap()).unwrap();
    journal.prepare(root, &sources, &mut |_| {}).unwrap();
    journal
}

fn verify(root: &Path, journal: &Journal, committed: bool) {
    for (i, change) in journal.changes.iter().enumerate() {
        let paths = journal.paths(root, i);
        assert_eq!(
            checksum(&paths.dest).unwrap().as_ref(),
            if committed {
                change.after.as_ref()
            } else {
                change.before.as_ref()
            }
        );
        assert!(!paths.old.exists() && !paths.new.exists());
    }
    assert!(!root.join(PENDING).exists() && !root.join(COMMITTED).exists());
}

#[test]
fn restart_undoes_each_prefix_including_manifest_and_mid_replace() {
    for prefix in 0..=4 {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let journal = interrupted(root);
        for i in 0..prefix {
            journal.apply(root, i).unwrap();
        }
        if prefix == 1 {
            let paths = journal.paths(root, prefix);
            fs::rename(&paths.dest, &paths.old).unwrap();
        }
        recover(root, &BTreeSet::new()).unwrap();
        recover(root, &BTreeSet::new()).unwrap();
        verify(root, &journal, false);
    }
}

#[test]
fn committed_restart_keeps_new_generation_and_finishes_cleanup() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let journal = interrupted(root);
    for i in 0..journal.changes.len() {
        journal.apply(root, i).unwrap();
    }
    fs::rename(root.join(PENDING), root.join(COMMITTED)).unwrap();
    fs::remove_file(journal.paths(root, 1).old).unwrap();
    recover(root, &BTreeSet::new()).unwrap();
    verify(root, &journal, true);
}

#[test]
fn failed_recovery_keeps_backup_and_retries_without_overwriting_external_edits() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let journal = interrupted(root);
    for i in 0..3 {
        journal.apply(root, i).unwrap();
    }
    let paths = journal.paths(root, 1);
    fs::write(&paths.dest, "manual").unwrap();
    assert!(recover(root, &BTreeSet::new()).is_err());
    assert!(root.join(PENDING).exists());
    assert_eq!(fs::read_to_string(&paths.old).unwrap(), "old");
    assert_eq!(fs::read_to_string(&paths.dest).unwrap(), "manual");
    fs::remove_file(paths.dest).unwrap();
    recover(root, &BTreeSet::new()).unwrap();
    verify(root, &journal, false);
}

#[test]
fn failure_preparing_last_copy_preserves_finals_and_reclaims_siblings() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let (journal, sources) = fixture(root);
    let stage = stage(root).unwrap();
    fs::remove_file(staged_file(&sources[&journal.changes.last().unwrap().path])).unwrap();
    assert!(
        commit(
            root,
            &stage,
            journal.changes,
            &sources,
            &BTreeSet::new(),
            &mut |_| {}
        )
        .is_err()
    );
    assert!(!root.join(PENDING).exists());
    assert!(!root.join("added").exists());
    assert_eq!(fs::read_to_string(root.join("changed")).unwrap(), "old");
    assert!(fs::read_dir(root).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with(".new")
    }));
}

#[test]
fn recovery_rejects_unsafe_paths_and_newly_protected_inputs() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("root");
    let mut journal = interrupted(&root);
    journal.apply(&root, 0).unwrap();
    assert!(recover(&root, &BTreeSet::from([root.join("added")])).is_err());
    assert!(root.join("added").is_file());
    fs::write(tmp.path().join("outside"), "new").unwrap();
    journal.changes[0].path = "../outside".into();
    save(&root.join(PENDING), &serde_json::to_vec(&journal).unwrap()).unwrap();
    assert!(recover(&root, &BTreeSet::new()).is_err());
    assert!(tmp.path().join("outside").is_file());
}

#[test]
fn failed_manifest_replace_automatically_rolls_back_all_file_operations() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let journal = interrupted(root);
    fs::remove_file(journal.paths(root, 3).new).unwrap();
    assert!(publish(root, &journal, Ok(()), &mut |_| {}).is_err());
    verify(root, &journal, false);
}

#[test]
fn recovery_between_target_manifests_restores_the_whole_batch() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let (mut journal, mut sources) = fixture(root);
    let path = Path::new(MANIFESTS).join(format!("{}.json", digest(b"server")));
    let source = root.join("server-manifest");
    fs::write(&source, "second").unwrap();
    sources.insert(path.clone(), Source::File(source));
    journal
        .changes
        .push(Change::new(&path, None, Some(digest(b"second"))));
    journal.validate(root, &BTreeSet::new(), true).unwrap();
    save(&root.join(PENDING), &serde_json::to_vec(&journal).unwrap()).unwrap();
    journal.prepare(root, &sources, &mut |_| {}).unwrap();
    for i in 0..journal.changes.len() - 1 {
        journal.apply(root, i).unwrap();
    }
    recover(root, &BTreeSet::new()).unwrap();
    verify(root, &journal, false);
}

#[test]
fn parallel_prepare_returns_first_failure_and_rolls_back_all_siblings() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let (journal, sources) = fixture(root);
    let stage = stage(root).unwrap();
    // Two failures and a valid replacement exercise journal-order error selection
    // and cleanup of independently prepared files.
    let first = &sources[&journal.changes[0].path];
    fs::write(staged_file(first), "tampered").unwrap();
    fs::remove_file(staged_file(&sources[&journal.changes.last().unwrap().path])).unwrap();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let err = pool
        .install(|| {
            commit(
                root,
                &stage,
                journal.changes,
                &sources,
                &BTreeSet::new(),
                &mut |_| {},
            )
        })
        .unwrap_err();
    assert!(err.to_string().contains("staged content changed"), "{err}");
    assert!(!root.join(PENDING).exists());
    assert!(!root.join(COMMITTED).exists());
    assert!(!root.join("added").exists());
    for name in ["changed", "removed"] {
        assert_eq!(fs::read_to_string(root.join(name)).unwrap(), "old");
    }
    assert!(fs::read_dir(root).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with(".new")
    }));
}

#[test]
fn parallel_cleanup_preserves_modified_backups_and_retries_after_repair() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let journal = interrupted(root);
    for i in 0..journal.changes.len() {
        journal.apply(root, i).unwrap();
    }
    fs::rename(root.join(PENDING), root.join(COMMITTED)).unwrap();
    let first = journal.paths(root, 1).old;
    let second = journal.paths(root, 2).old;
    for path in [&first, &second] {
        fs::write(path, "external").unwrap();
    }
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let error = pool.install(|| journal.clean(root)).unwrap_err();
    assert!(
        error.to_string().contains(&first.display().to_string()),
        "{error}"
    );
    assert!(root.join(COMMITTED).exists());
    assert!(!journal.paths(root, 3).old.exists());
    for path in [&first, &second] {
        assert_eq!(fs::read_to_string(path).unwrap(), "external");
        fs::write(path, "old").unwrap();
    }
    recover(root, &BTreeSet::new()).unwrap();
    verify(root, &journal, true);
}

#[test]
fn parallel_preflight_reports_first_conflict_without_starting_a_transaction() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let (journal, sources) = fixture(root);
    let stage = stage(root).unwrap();
    for name in ["changed", "removed"] {
        fs::write(root.join(name), "external").unwrap();
    }
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let error = pool
        .install(|| {
            commit(
                root,
                &stage,
                journal.changes,
                &sources,
                &BTreeSet::new(),
                &mut |_| {},
            )
        })
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("`changed`: destination changed during preflight"),
        "{error}"
    );
    assert!(!root.join(PENDING).exists());
    assert!(!root.join(COMMITTED).exists());
    assert!(!root.join("added").exists());
    for name in ["changed", "removed"] {
        assert_eq!(fs::read_to_string(root.join(name)).unwrap(), "external");
    }
}

#[test]
fn replacement_is_exclusive_and_independent_of_staged_content() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("staged");
    let dest = temp.path().join("replacement");
    fs::write(&source, vec![b'A'; 256 * 1024]).unwrap();
    prepare_replacement(File::open(&source).unwrap(), &dest).unwrap();
    let expected = checksum(&source).unwrap();
    fs::write(&source, "different").unwrap();
    assert_eq!(checksum(&dest).unwrap(), expected);
    assert!(prepare_replacement(File::open(&source).unwrap(), &dest).is_err());
    assert_eq!(checksum(&dest).unwrap(), expected);
}

#[test]
fn replacement_copy_fallback_preserves_bytes_and_refuses_existing_files() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("staged");
    let dest = temp.path().join("replacement");
    fs::write(&source, b"payload").unwrap();
    copy_replacement(File::open(&source).unwrap(), &dest).unwrap();
    fs::write(&source, "changed").unwrap();
    assert!(copy_replacement(File::open(&source).unwrap(), &dest).is_err());
    assert_eq!(fs::read(dest).unwrap(), b"payload");
}

#[test]
fn inline_replacement_requires_matching_digest_and_rolls_back_file_siblings() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let (journal, mut sources) = fixture(root);
    let stage = stage(root).unwrap();
    sources.insert(
        "changed".into(),
        Source::Memory(b"wrong".to_vec().into_boxed_slice()),
    );
    let error = commit(
        root,
        &stage,
        journal.changes,
        &sources,
        &BTreeSet::new(),
        &mut |_| {},
    )
    .unwrap_err();
    assert!(error.to_string().contains("staged content changed"));
    assert!(!root.join(PENDING).exists());
    assert!(!root.join("added").exists());
    assert_eq!(fs::read(root.join("changed")).unwrap(), b"old");
    assert_eq!(fs::read(root.join("removed")).unwrap(), b"old");
}

#[test]
fn fresh_preparation_never_replaces_an_occupied_temporary_name() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let (mut journal, sources) = fixture(root);
    journal.changes.truncate(2);
    journal.changes[1].before = None;
    fs::remove_file(root.join("changed")).unwrap();
    let first = journal.paths(root, 0);
    let second = journal.paths(root, 1);
    fs::write(&second.new, "occupied").unwrap();
    assert!(journal.prepare(root, &sources, &mut |_| {}).is_err());
    assert_eq!(fs::read_to_string(&second.new).unwrap(), "occupied");
    assert!(!first.dest.exists() && !second.dest.exists());
    fs::write(staged_file(&sources[Path::new("added")]), "later").unwrap();
    assert_eq!(fs::read_to_string(&first.new).unwrap(), "new");
}

#[test]
fn split_sync_needs_large_and_fully_cloned_batches() {
    let n = super::super::CHECKSUM_BUFFER as u64;
    assert!(!separate_sync(&[]));
    assert!(!separate_sync(&[Some(n * 2)]));
    assert!(!separate_sync(&[Some(n * 2), None]));
    assert!(!separate_sync(&[Some(n - 1), Some(n)]));
    assert!(separate_sync(&[Some(n * 2), Some(0)]));
}

#[test]
fn staged_mismatch_after_fresh_preparation_never_publishes() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let (mut journal, sources) = fixture(root);
    journal.changes.truncate(2);
    journal.changes[1].before = None;
    fs::remove_file(root.join("changed")).unwrap();
    fs::write(staged_file(&sources[Path::new("added")]), vec![0; 100_000]).unwrap();
    let directory = stage(root).unwrap();
    let mut steps = Vec::new();
    let error = commit(
        root,
        &directory,
        journal.changes,
        &sources,
        &BTreeSet::new(),
        &mut |name| steps.push(name),
    )
    .unwrap_err();
    assert!(error.to_string().contains("staged content changed"));
    assert!(steps.starts_with(&["publication_preflight", "publication_journal"]));
    assert!(!steps.contains(&"publication_apply"));
    for path in [PENDING, COMMITTED, "added", "changed"] {
        assert!(!root.join(path).exists());
    }
}

#[test]
fn fresh_apply_joins_before_rollback_and_keeps_manifests_last() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let (mut journal, sources) = fixture(root);
    journal.changes.remove(2);
    for change in &mut journal.changes {
        if change.before.take().is_some() {
            fs::remove_file(root.join(&change.path)).unwrap();
        }
    }
    journal.prepare(root, &sources, &mut |_| {}).unwrap();
    let manifest = journal.paths(root, 2);
    let second = journal.paths(root, 1);
    fs::write(&second.dest, "external").unwrap();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let error = pool.install(|| journal.apply_all(root)).unwrap_err();
    assert!(error.to_string().contains("destination changed"));
    assert!(journal.paths(root, 0).dest.exists());
    assert_eq!(fs::read_to_string(&second.dest).unwrap(), "external");
    assert!(!manifest.dest.exists() && manifest.new.exists());
    save(&root.join(PENDING), &serde_json::to_vec(&journal).unwrap()).unwrap();
    assert!(journal.rollback(root).is_err());
    assert!(root.join(PENDING).exists());
    assert!(!journal.paths(root, 0).dest.exists());
    assert_eq!(fs::read_to_string(&second.dest).unwrap(), "external");
    fs::remove_file(second.dest).unwrap();
    recover(root, &BTreeSet::new()).unwrap();
    assert!(!root.join(PENDING).exists());
}

fn replacements(root: &Path, count: usize) -> Journal {
    let mut journal = Journal {
        version: 1,
        id: "build-1234567890abcdef".into(),
        changes: Vec::new(),
    };
    fs::create_dir_all(root.join(MANIFESTS)).unwrap();
    let old = vec![1; 65536];
    let new = vec![2; 65536];
    for index in 0..=count {
        let name = if index == count {
            format!("{MANIFESTS}/{}.json", digest(b"target"))
        } else {
            format!("data-{index}")
        };
        journal.changes.push(Change::new(
            Path::new(&name),
            Some(digest(&old)),
            Some(digest(&new)),
        ));
        let paths = journal.paths(root, index);
        fs::write(&paths.dest, &old).unwrap();
    }
    journal.validate(root, &BTreeSet::new(), true).unwrap();
    for i in 0..=count {
        fs::write(journal.paths(root, i).new, &new).unwrap();
    }
    journal
}

#[test]
fn replacement_failure_preserves_external_write_and_recovers_noncontiguous_backups() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let journal = replacements(root, 6);
    save(&root.join(PENDING), &serde_json::to_vec(&journal).unwrap()).unwrap();
    let external = journal.paths(root, 1).dest;
    fs::write(&external, b"external").unwrap();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    assert!(pool.install(|| journal.apply_all(root)).is_err());
    assert!(journal.paths(root, 4).old.is_file());
    assert!(journal.paths(root, 6).new.is_file());
    assert!(!journal.paths(root, 6).old.exists());
    assert!(recover(root, &BTreeSet::new()).is_err());
    assert_eq!(fs::read(&external).unwrap(), b"external");
    assert!(root.join(PENDING).is_file());
    fs::write(&external, vec![1; 65536]).unwrap();
    recover(root, &BTreeSet::new()).unwrap();
    verify(root, &journal, false);
}

#[test]
#[ignore = "release timing of checked replacement installs"]
fn benchmark_replacement_install() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let journal = replacements(root, 32);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let run = |parallel: bool| {
        let elapsed = pool.install(|| {
            let start = std::time::Instant::now();
            if parallel {
                journal.apply_all(root).unwrap()
            } else {
                for i in 0..journal.changes.len() {
                    journal.apply(root, i).unwrap();
                }
            }
            start.elapsed().as_nanos()
        });
        for i in 0..journal.changes.len() {
            let paths = journal.paths(root, i);
            assert_eq!(checksum(&paths.dest).unwrap(), journal.changes[i].after);
            assert_eq!(checksum(&paths.old).unwrap(), journal.changes[i].before);
            fs::rename(&paths.dest, &paths.new).unwrap();
            fs::rename(&paths.old, &paths.dest).unwrap();
        }
        elapsed
    };
    for i in 0..31 {
        let (a, b) = if i % 2 == 0 {
            (run(false), run(true))
        } else {
            let b = run(true);
            (run(false), b)
        };
        println!("install {i} {a} {b}");
    }
}

#[test]
fn inline_batch_joins_sync_before_checking_and_never_applies_bad_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (mut journal, mut sources) = fixture(root);
    journal.changes.remove(2);
    for source in sources.values_mut() {
        *source = Source::Memory(fs::read(staged_file(source)).unwrap().into_boxed_slice());
    }
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let run = |sources: &BTreeMap<PathBuf, Source>| {
        let mut steps = Vec::new();
        let result = pool.install(|| journal.prepare(root, sources, &mut |step| steps.push(step)));
        (result, steps)
    };
    let first = journal.paths(root, 0);
    let later = journal.paths(root, 1);
    fs::write(&later.new, "occupied").unwrap();
    let original = sources
        .insert(
            "added".into(),
            Source::Memory(b"corrupt".to_vec().into_boxed_slice()),
        )
        .unwrap();
    let (error, steps) = run(&sources);
    assert!(
        error
            .unwrap_err()
            .to_string()
            .contains("staged content changed")
    );
    assert_eq!(steps, ["publication_write", "publication_sync"]);
    assert_eq!(fs::read(&later.new).unwrap(), b"occupied");
    assert!(!first.dest.exists());
    assert_eq!(fs::read(&later.dest).unwrap(), b"old");
    for i in 0..journal.changes.len() {
        fs::remove_file(journal.paths(root, i).new).unwrap();
    }
    sources.insert("added".into(), original);
    let (ok, steps) = run(&sources);
    ok.unwrap();
    assert_eq!(
        steps,
        [
            "publication_write",
            "publication_sync",
            "publication_prepare"
        ]
    );
    for (i, change) in journal.changes.iter().enumerate() {
        assert_eq!(checksum(&journal.paths(root, i).new).unwrap(), change.after);
    }
}

#[test]
fn fresh_cleanup_preserves_unexpected_backups_and_committed_journal() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut journal = replacements(root, 4);
    for change in &mut journal.changes {
        change.before = None;
    }
    let marker = root.join(COMMITTED);
    fs::write(&marker, b"committed").unwrap();
    let old = journal.paths(root, 2).old;
    fs::write(&old, b"external").unwrap();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    assert!(pool.install(|| journal.clean(root)).is_err());
    assert_eq!(fs::read(&old).unwrap(), b"external");
    assert!(marker.exists());
    fs::remove_file(&old).unwrap();
    pool.install(|| journal.clean(root)).unwrap();
    assert!(!marker.exists());
}

#[test]
#[ignore = "release comparison of fresh backup checks"]
fn benchmark_fresh_cleanup() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut journal = replacements(root, 92);
    for change in &mut journal.changes {
        change.before = None;
    }
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let sample = |optimized| {
        let marker = root.join(COMMITTED);
        fs::write(&marker, b"committed").unwrap();
        let elapsed = pool.install(|| {
            let start = std::time::Instant::now();
            if optimized {
                journal.clean(root).unwrap();
            } else {
                for i in 0..journal.changes.len() {
                    let dest = root.join(&journal.changes[i].path);
                    let prefix = format!(".configforge-{}-{i}", journal.id);
                    let old = dest.with_file_name(format!("{prefix}.old"));
                    let _new = dest.with_file_name(format!("{prefix}.new"));
                    assert!(checksum(&old).unwrap().is_none());
                }
                remove_journal(root, COMMITTED).unwrap();
            }
            start.elapsed().as_nanos()
        });
        assert!(!marker.exists());
        elapsed
    };
    for i in 0..51 {
        let (a, b) = if i % 2 == 0 {
            (sample(false), sample(true))
        } else {
            let b = sample(true);
            (sample(false), b)
        };
        println!("cleanup {i} {a} {b}");
    }
}

#[cfg(unix)]
#[test]
fn readback_rejects_an_identical_file_with_a_different_inode() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("replacement");
    let mut file = File::create_new(&path).unwrap();
    file.write_all(b"same").unwrap();
    file.sync_all().unwrap();
    fs::rename(&path, dir.path().join("other")).unwrap();
    fs::write(&path, b"same").unwrap();
    assert!(
        verify_file(&path, file)
            .unwrap_err()
            .to_string()
            .contains("redirected")
    );
    assert_eq!(fs::read(path).unwrap(), b"same");
}

#[test]
fn last_batch_failure_leaves_the_first_batch_unpublished() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut changes = Vec::new();
    let mut sources = BTreeMap::new();
    let disk = root.join("source");
    fs::write(&disk, "original").unwrap();
    for i in 0..=BATCH {
        let path = PathBuf::from(format!("out/{i}"));
        changes.push(Change::new(&path, None, Some(digest(b"original"))));
        let source = match i {
            0 => Source::File(disk.clone()),
            BATCH => Source::Memory(b"wrong".to_vec().into()),
            _ => Source::Memory(b"original".to_vec().into()),
        };
        sources.insert(path, source);
    }
    let journal = Journal {
        version: 1,
        id: "build-1234567890abcdef".into(),
        changes,
    };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let mut steps = Vec::new();
    fs::create_dir_all(root.join(STATE)).unwrap();
    save(&root.join(PENDING), &serde_json::to_vec(&journal).unwrap()).unwrap();
    let prepared =
        pool.install(|| journal.prepare_batches(root, &sources, &mut |name| steps.push(name)));
    assert_eq!(
        steps.iter().filter(|&&s| s == "publication_sync").count(),
        2
    );
    let error = publish(root, &journal, prepared, &mut |_| {}).unwrap_err();
    assert!(error.to_string().contains("staged content changed"));
    assert!(!root.join(PENDING).exists());
    assert_eq!(fs::read(disk).unwrap(), b"original");
    assert_eq!(fs::read_dir(root.join("out")).unwrap().count(), 0);
}
