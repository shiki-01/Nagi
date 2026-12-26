//! 学習ファイルの flush が、他プロセスの flock に変換経路（learner の Mutex）を巻き込まれないことの検査。

use nagi_config::Config;
use nagi_learn::{FlushLock, LearnConfig, Learner};
use nagi_profile::SystemInfo;
use nagi_server::{Runtime, Tunables};
use std::sync::Arc;
use std::time::{Duration, Instant};

const SYSTEM: SystemInfo = SystemInfo {
    total_memory_mb: 16384,
    cpu_cores: 8,
    has_gpu: false,
};

fn runtime(name: &str) -> (Arc<Runtime>, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("nagi-learn-flush-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("learning.tsv");
    let rt = Runtime::new(
        SYSTEM,
        false,
        Tunables::from_config(&Config::default()),
        Learner::new(LearnConfig::default()),
        Some(path.clone()),
    );
    (rt, path)
}

#[test]
fn flush_waiting_for_another_process_lock_does_not_block_learner_access() {
    let (rt, path) = runtime("blocked");
    rt.learn_record("こうえん", "公園", 0);
    // 他プロセスが学習ファイルのロックを保持している状態
    let held = FlushLock::acquire(&path, None).unwrap().unwrap();

    let rt2 = rt.clone();
    let flusher = std::thread::spawn(move || rt2.flush_learning(true));
    std::thread::sleep(Duration::from_millis(100));
    // flush がロック待ちの間も、変換経路（学習の参照・記録）は止まらない
    let start = Instant::now();
    let _ = rt.learn_lookup("こうえん", 0);
    rt.learn_record("こうえん", "講演", 0);
    assert!(
        start.elapsed() < Duration::from_millis(500),
        "learner の Mutex がロック待ちの間も握られている: {:?}",
        start.elapsed()
    );
    flusher.join().unwrap();
    // ロックが取れなかった flush は先送りで、データは dirty のまま残る
    assert!(!path.exists());
    drop(held);
    rt.flush_learning(true);
    let file = std::fs::read_to_string(&path).unwrap();
    assert!(file.contains("公園") && file.contains("講演"), "{file}");
}

/// 別プロセス相当（別の `Learner`）でディスク上のファイルを更新する
fn external_edit(path: &std::path::Path, edit: impl FnOnce(&mut Learner)) {
    let (mut l, _) = Learner::load(path, LearnConfig::default()).unwrap();
    edit(&mut l);
    l.flush(path).unwrap();
}

fn surfaces(rt: &Runtime) -> Vec<String> {
    let mut v: Vec<String> = rt.learn_rows().into_iter().map(|r| r.surface).collect();
    v.sort();
    v
}

#[test]
fn sync_picks_up_words_deleted_or_added_by_another_process() {
    let (rt, path) = runtime("sync-clean");
    rt.learn_record("こうえん", "公園", 0);
    rt.learn_record("こうえん", "講演", 0);
    rt.flush_learning(true);
    assert_eq!(surfaces(&rt), ["公園", "講演"]);

    external_edit(&path, |l| {
        assert!(l.forget("こうえん", "講演"));
    });
    rt.sync_learning_from_disk();
    assert_eq!(surfaces(&rt), ["公園"]);
    assert_eq!(rt.learned_entries(), 1);
    // 取り込み済みなので、保存し直しても削除した語は復活しない
    rt.flush_learning(true);
    assert!(!std::fs::read_to_string(&path).unwrap().contains("講演"));

    external_edit(&path, |l| {
        l.record("かんじ", "漢字", 0, "conv", 1_000_000);
    });
    rt.sync_learning_from_disk();
    assert_eq!(surfaces(&rt), ["公園", "漢字"]);
}

#[test]
fn sync_merges_with_unflushed_changes() {
    let (rt, path) = runtime("sync-dirty");
    rt.learn_record("こうえん", "公園", 0);
    rt.learn_record("こうえん", "講演", 0);
    rt.flush_learning(true);

    external_edit(&path, |l| {
        assert!(l.forget("こうえん", "講演"));
    });
    // 未保存の追加がある状態で同期しても、ディスク側の削除は保たれる
    rt.learn_record("かんじ", "漢字", 0);
    rt.sync_learning_from_disk();
    assert_eq!(surfaces(&rt), ["公園", "漢字"]);
    let file = std::fs::read_to_string(&path).unwrap();
    assert!(file.contains("漢字") && !file.contains("講演"), "{file}");
}
