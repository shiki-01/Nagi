//! 英語の自動判定（`Pipeline::english_level`）: 日本語として引ける読みの優先・語彙なしの劣化動作・
//! 評価コーパス（実データがあるときだけ）での誤判定率と取りこぼし率

mod common;

use common::{FakeModel, dict_with_extra};
use nagi_config::Config;
use nagi_engine::ConversionBackend;
use nagi_english::{Level, Lexicon, LexiconBuilder};
use nagi_learn::{LearnConfig, Learner};
use nagi_profile::SystemInfo;
use nagi_romaji::{Composer, RomajiTable, ShiftLetterMode};
use nagi_server::{Pipeline, Runtime, Tunables};
use std::path::PathBuf;
use std::sync::Arc;

const EXTRA: &str = "\
ばなな\t1\t1\t3000\tバナナ
";

fn runtime() -> Arc<Runtime> {
    Runtime::new(
        SystemInfo {
            total_memory_mb: 16384,
            cpu_cores: 8,
            has_gpu: false,
        },
        false,
        Tunables::from_config(&Config::default()),
        Learner::new(LearnConfig::default()),
        None,
    )
}

fn lexicon(words: &[(&str, u8)]) -> Arc<Lexicon> {
    let mut b = LexiconBuilder::new();
    for (w, t) in words {
        b.add(w, *t);
    }
    Arc::new(Lexicon::from_vec(b.build().unwrap()).unwrap())
}

/// 打鍵列を日本語として読んだかな（保留の n は ん）
fn reading_of(raw: &str) -> String {
    let mut c = Composer::new(RomajiTable::standard(), ShiftLetterMode::LiteralContinue);
    for ch in raw.chars() {
        c.insert_char(ch);
    }
    c.flush_pending();
    c.text()
}

fn pipeline(lex: Option<Arc<Lexicon>>) -> Pipeline {
    let mut p = Pipeline::new(
        Some(dict_with_extra(EXTRA)),
        Some(Box::new(FakeModel::new(&[]))),
        runtime(),
    );
    p.set_english_lexicon(lex);
    p
}

fn level(p: &Pipeline, raw: &str) -> Level {
    p.english_level(raw, &reading_of(raw))
}

#[test]
fn readings_known_to_the_dictionary_stay_japanese() {
    let p = pipeline(Some(lexicon(&[
        ("banana", 20),
        ("data", 10),
        ("typescript", 70),
    ])));
    assert!(p.has_english_lexicon());
    // 辞書で引ける（ばなな）→ 語彙にあっても日本語を優先
    assert_eq!(level(&p, "banana"), Level::None);
    // 辞書で引けない有効なローマ字 → 中程度
    assert_eq!(level(&p, "data"), Level::Mid);
    // 日本語に無い子音連続を含む語彙の語 → 高い
    assert_eq!(level(&p, "typescript"), Level::High);
    // 語彙に無い日本語
    assert_eq!(level(&p, "kyouha"), Level::None);
}

#[test]
fn works_without_a_lexicon_using_features_only() {
    let p = pipeline(None);
    assert!(!p.has_english_lexicon());
    assert_eq!(level(&p, "banana"), Level::None);
    assert_eq!(level(&p, "data"), Level::None);
    assert!(level(&p, "typescript") >= Level::Mid);
    assert_eq!(level(&p, "kyouha"), Level::None);
}

#[test]
fn user_dictionary_and_learning_make_a_reading_known() {
    // 学習で「だた」が引けるようになると、`data` は日本語として尤もらしい
    let rt = runtime();
    let mut p = Pipeline::new(
        Some(dict_with_extra(EXTRA)),
        Some(Box::new(FakeModel::new(&[]))),
        rt.clone(),
    );
    p.set_english_lexicon(Some(lexicon(&[("data", 10)])));
    assert_eq!(level(&p, "data"), Level::Mid);
    rt.learn_record("だた", "ダタ", nagi_learn::context_hash(""));
    assert_eq!(level(&p, "data"), Level::None);
}

#[test]
fn spellings_use_the_lexicon_and_keep_japanese_first() {
    use nagi_engine::ConversionBackend;
    let p = pipeline(Some(lexicon(&[
        ("typescript", 70),
        ("world", 30),
        ("banana", 20),
    ])));
    let spell = |raw: &str| p.english_spellings(raw, &reading_of(raw), 3);
    assert_eq!(spell("typscript"), ["typescript"]);
    // QWERTY で隣のキー（o → p）の打ち間違い
    assert_eq!(spell("wprld"), ["world"]);
    // 語彙にある語には出さない
    assert!(spell("typescript").is_empty());
    // 有効なローマ字（ばなか）は日本語を優先し、小さい誤り（隣のキー・入れ替え）だけ
    assert!(spell("banaka").is_empty());
    assert_eq!(spell("banama"), ["banana"]);
    assert!(
        pipeline(None)
            .english_spellings("typscript", "", 3)
            .is_empty()
    );
}

/// 実データ（`data/dict/nagi-dict.bin` と `data/english/words.fst`）で評価コーパスを測る。無ければ省略
#[test]
fn corpus_with_real_data_if_available() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let (dict_path, lex_path) = (
        root.join("data/dict/nagi-dict.bin"),
        root.join("data/english/words.fst"),
    );
    if !dict_path.exists() || !lex_path.exists() {
        eprintln!("実データが無いので省略（cargo xtask fetch-dict / build-dict / fetch-english）");
        return;
    }
    let dict = Arc::new(nagi_dict::Dictionary::load(&dict_path).unwrap());
    let mut p = Pipeline::new(Some(dict), None, runtime());
    p.set_english_lexicon(Some(Arc::new(Lexicon::load(&lex_path).unwrap())));
    let text = std::fs::read_to_string(root.join("bench/auto-english/corpus.tsv")).unwrap();
    let (mut neg, mut fp_mid, mut fp_high) = (0, Vec::new(), Vec::new());
    let (mut pos, mut miss_mid, mut miss_high) = (0, Vec::new(), Vec::new());
    for l in text
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let c: Vec<&str> = l.split('\t').collect();
        let lv = level(&p, c[1]);
        match c[0] {
            "ja" | "mixed" => {
                neg += 1;
                if lv >= Level::Mid {
                    fp_mid.push(c[1].to_string());
                }
                if lv >= Level::High {
                    fp_high.push(c[1].to_string());
                }
            }
            "en" => {
                pos += 1;
                if lv < Level::Mid {
                    miss_mid.push(c[1].to_string());
                }
                if lv < Level::High {
                    miss_high.push(c[1].to_string());
                }
            }
            _ => {}
        }
    }
    println!(
        "[実辞書+SCOWL] 誤判定 Mid+ {}/{neg} High {}/{neg} / 取りこぼし Mid+ {}/{pos} High {}/{pos}",
        fp_mid.len(),
        fp_high.len(),
        miss_mid.len(),
        miss_high.len()
    );
    println!("  誤判定(Mid+): {fp_mid:?}\n  取りこぼし(Mid+): {miss_mid:?}");
    assert!(fp_high.is_empty(), "{fp_high:?}");
    assert!(fp_mid.len() * 100 <= neg, "{fp_mid:?}");
    assert!(miss_mid.len() * 100 <= pos * 12, "{miss_mid:?}");

    // 通しの確認: 実バックエンドで、Space の 2 番目に英字が出る（先頭は打った通りのまま）
    let mut e = nagi_engine::Engine::new(Arc::new(p), nagi_engine::EngineConfig::default());
    for c in "typescript".chars() {
        e.process_key("s", &nagi_engine::parse_key(&c.to_string()).unwrap());
    }
    let r = e.process_key("s", &nagi_engine::parse_key("Space").unwrap());
    let items: Vec<String> = r
        .candidates
        .expect("候補ウィンドウ")
        .items
        .into_iter()
        .map(|i| i.surface)
        .collect();
    println!("  typescript の候補: {items:?}");
    assert_eq!(
        items.iter().position(|i| i == "typescript"),
        Some(1),
        "{items:?}"
    );
}

/// 綴りの「もしかして」を実データ（`data/english/words.fst`。辞書 `data/dict/nagi-dict.bin` もあれば使う）で
/// 測る: 打ち間違いのコーパスの上位 3 件の再現率、日本語・日英混在の入力に出てしまう件数、1 回の時間。
/// 語彙が無ければ省略
#[test]
fn spellings_with_real_data_if_available() {
    use nagi_engine::ConversionBackend;
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let lex_path = root.join("data/english/words.fst");
    if !lex_path.exists() {
        eprintln!("実データが無いので省略（cargo xtask fetch-english）");
        return;
    }
    let dict_path = root.join("data/dict/nagi-dict.bin");
    let dict = dict_path
        .exists()
        .then(|| Arc::new(nagi_dict::Dictionary::load(&dict_path).unwrap()));
    let mut p = Pipeline::new(dict, None, runtime());
    p.set_english_lexicon(Some(Arc::new(Lexicon::load(&lex_path).unwrap())));

    let typos = std::fs::read_to_string(root.join("bench/auto-english/typos.tsv")).unwrap();
    let (mut total, mut top1, mut top3, mut missed) = (0, 0, 0, Vec::new());
    let mut slowest = std::time::Duration::ZERO;
    for l in typos
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let (typo, want) = l.split_once('\t').unwrap();
        total += 1;
        let start = std::time::Instant::now();
        let got = p.english_spellings(typo, &reading_of(typo), 3);
        slowest = slowest.max(start.elapsed());
        match got.iter().position(|w| w == want) {
            Some(0) => {
                top1 += 1;
                top3 += 1;
            }
            Some(_) => top3 += 1,
            None => missed.push(format!("{typo}→{want} {got:?}")),
        }
    }
    let corpus = std::fs::read_to_string(root.join("bench/auto-english/corpus.tsv")).unwrap();
    let (mut neg, mut noisy) = (0, Vec::new());
    for l in corpus
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let c: Vec<&str> = l.split('\t').collect();
        if c[0] == "ja" || c[0] == "mixed" {
            neg += 1;
            let got = p.english_spellings(c[1], &reading_of(c[1]), 3);
            if !got.is_empty() {
                noisy.push(format!("{} {got:?}", c[1]));
            }
        }
    }
    println!(
        "[SCOWL{}] 綴り: 1 位 {top1}/{total}・3 位以内 {top3}/{total} / 日本語・混在に出た {}/{neg} / 最長 {slowest:?}",
        if dict_path.exists() { "+辞書" } else { "" },
        noisy.len()
    );
    println!("  取りこぼし: {missed:?}\n  日本語・混在に出た: {noisy:?}");
    // 実測（docs/decisions.md H-70）から余裕を持たせた下限
    assert!(top3 * 100 >= total * 60, "{missed:?}");
    assert!(noisy.len() * 100 <= neg * 10, "{noisy:?}");
}

#[test]
fn learning_promotes_and_suppresses_auto_english_judgement() {
    use nagi_engine::{AutoEnglishMode, CommitContext, Engine, EngineConfig, parse_key};
    use nagi_protocol::methods::TouchAction;
    use nagi_server::learning::LearningObserver;

    let dir =
        std::env::temp_dir().join(format!("nagi-server-auto-en-learn-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let rt = Runtime::new(
        SystemInfo {
            total_memory_mb: 16384,
            cpu_cores: 8,
            has_gpu: false,
        },
        false,
        Tunables::from_config(&Config::default()),
        Learner::new(LearnConfig::default()),
        Some(dir.join("learning.tsv")),
    );
    rt.set_auto_english_path(Some(dir.join(nagi_server::auto_english::FILE_NAME)));

    let mut p = Pipeline::new(
        Some(dict_with_extra(EXTRA)),
        Some(Box::new(FakeModel::new(&[]))),
        rt.clone(),
    );
    p.set_english_lexicon(Some(lexicon(&[("typescript", 70)])));
    let p = Arc::new(p);

    // 初期状態: kubectl（語彙なし）は Mid、typescript（語彙あり）は High
    assert_eq!(level(&p, "kubectl"), Level::Mid);
    assert_eq!(level(&p, "typescript"), Level::High);

    let mut e = Engine::new(
        p.clone(),
        EngineConfig {
            auto_english: AutoEnglishMode::Standard,
            ..EngineConfig::default()
        },
    );
    e.set_commit_observer(Arc::new(LearningObserver::new(rt.clone())));

    // 1. kubectl を Space の候補から選んで確定 → 次回から High へ昇格
    for c in "kubectl".chars() {
        e.process_key("s", &parse_key(&c.to_string()).unwrap());
    }
    let r = e.process_key("s", &parse_key("Space").unwrap());
    let items: Vec<String> = r
        .candidates
        .unwrap()
        .items
        .into_iter()
        .map(|i| i.surface)
        .collect();
    let idx = items.iter().position(|s| s == "kubectl").unwrap();
    for _ in 0..idx {
        e.process_key("s", &parse_key("Space").unwrap());
    }
    let c = e.process_key("s", &parse_key("Enter").unwrap());
    assert_eq!(c.commit.as_deref(), Some("kubectl"));
    assert_eq!(level(&p, "kubectl"), Level::High);

    // 昇格した kubectl は 段階 2 で 1 回目の Space から先頭になる
    for c in "kubectl".chars() {
        e.process_key("s", &parse_key(&c.to_string()).unwrap());
    }
    let r = e.process_key("s", &parse_key("Space").unwrap());
    assert_eq!(r.preedit.unwrap().text, "kubectl");
    e.perform_action("s", &TouchAction::Cancel);
    e.perform_action("s", &TouchAction::Cancel);

    // 2. typescript を F6（ひらがな）へ戻す → 抑制されて Mid 未満になる
    for c in "typescript".chars() {
        e.process_key("s", &parse_key(&c.to_string()).unwrap());
    }
    let r = e.process_key("s", &parse_key("Space").unwrap());
    assert_eq!(r.preedit.unwrap().text, "typescript");
    e.perform_action("s", &TouchAction::ToHiragana);
    e.process_key("s", &parse_key("Enter").unwrap());
    assert!(level(&p, "typescript") < Level::Mid);

    // 3. もう一度英語として確定し直せば再び High へ戻る
    p.set_session_context(&CommitContext {
        session_id: "s",
        app_id: None,
        secure_input: false,
    });
    rt.auto_english_record(false, None, "typescript", true);
    assert_eq!(level(&p, "typescript"), Level::High);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn learning_for_auto_english_is_not_recorded_or_read_in_secure_input_or_disabled_app() {
    use nagi_engine::CommitContext;

    let mut config = Config::default();
    config.learning.disabled_apps = vec!["com.example.vault".to_string()];
    let rt = Runtime::new(
        SystemInfo {
            total_memory_mb: 16384,
            cpu_cores: 8,
            has_gpu: false,
        },
        false,
        Tunables::from_config(&config),
        Learner::new(LearnConfig::default()),
        None,
    );
    let mut p = Pipeline::new(
        Some(dict_with_extra(EXTRA)),
        Some(Box::new(FakeModel::new(&[]))),
        rt.clone(),
    );
    p.set_english_lexicon(Some(lexicon(&[("typescript", 70)])));

    // 1. secure input 中・停止アプリ中は記録されない
    rt.auto_english_record(true, Some("com.example.editor"), "kubectl", true);
    rt.auto_english_record(false, Some("com.example.vault"), "kubectl", true);
    assert_eq!(rt.auto_english_len(), 0);

    // 2. 通常時に学習させる（kubectl を昇格、typescript を抑制）
    rt.auto_english_record(false, Some("com.example.editor"), "kubectl", true);
    rt.auto_english_record(false, Some("com.example.editor"), "typescript", false);
    p.set_session_context(&CommitContext {
        session_id: "s",
        app_id: Some("com.example.editor"),
        secure_input: false,
    });
    assert_eq!(level(&p, "kubectl"), Level::High);
    assert!(level(&p, "typescript") < Level::Mid);

    // 3. secure input 中は学習を参照しない（どちらも元の判定に戻る）
    p.set_session_context(&CommitContext {
        session_id: "s",
        app_id: Some("com.example.editor"),
        secure_input: true,
    });
    assert_eq!(level(&p, "kubectl"), Level::Mid);
    assert_eq!(level(&p, "typescript"), Level::High);

    // 4. 停止アプリでも学習を参照しない
    p.set_session_context(&CommitContext {
        session_id: "s",
        app_id: Some("com.example.vault"),
        secure_input: false,
    });
    assert_eq!(level(&p, "kubectl"), Level::Mid);
    assert_eq!(level(&p, "typescript"), Level::High);

    // 5. learning.enabled = false でも記録も参照もしない
    config.learning.enabled = false;
    rt.apply_config(&config);
    rt.auto_english_record(false, Some("com.example.editor"), "docker", true);
    assert_eq!(rt.auto_english_preference("docker"), None);
    p.set_session_context(&CommitContext {
        session_id: "s",
        app_id: Some("com.example.editor"),
        secure_input: false,
    });
    assert_eq!(level(&p, "kubectl"), Level::Mid);
    assert_eq!(level(&p, "typescript"), Level::High);
}

#[test]
fn auto_english_learning_persists_with_flush_lock_and_clears() {
    use nagi_learn::FlushLock;
    use std::time::Instant;

    let dir = std::env::temp_dir().join(format!("nagi-auto-en-flush-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(nagi_server::auto_english::FILE_NAME);

    let rt = Runtime::new(
        SystemInfo {
            total_memory_mb: 16384,
            cpu_cores: 8,
            has_gpu: false,
        },
        false,
        Tunables::from_config(&Config::default()),
        Learner::new(LearnConfig::default()),
        None,
    );
    rt.set_auto_english_path(Some(path.clone()));
    rt.auto_english_record(false, None, "kubernetes", true);

    // 他プロセスが FlushLock を保持していても、変換経路（参照・記録）はブロックしない
    let held = FlushLock::acquire(&path, None).unwrap().unwrap();
    let rt2 = rt.clone();
    let flusher = std::thread::spawn(move || rt2.flush_learning(true));
    std::thread::sleep(std::time::Duration::from_millis(80));
    let t0 = Instant::now();
    assert_eq!(
        rt.auto_english_preference("kubernetes").map(|p| p.english),
        Some(1)
    );
    rt.auto_english_record(false, None, "rustlang", true);
    assert!(t0.elapsed() < std::time::Duration::from_millis(500));
    flusher.join().unwrap();
    assert!(!path.exists(), "ロック中は書かれずに dirty のまま残る");
    drop(held);

    rt.flush_learning(true);
    assert!(path.exists());

    // 新しい Runtime へ読み込み直せる
    let rt_reloaded = Runtime::new(
        SystemInfo {
            total_memory_mb: 16384,
            cpu_cores: 8,
            has_gpu: false,
        },
        false,
        Tunables::from_config(&Config::default()),
        Learner::new(LearnConfig::default()),
        None,
    );
    rt_reloaded.set_auto_english_path(Some(path.clone()));
    assert_eq!(rt_reloaded.auto_english_len(), 2);
    assert_eq!(
        rt_reloaded
            .auto_english_preference("kubernetes")
            .map(|p| p.english),
        Some(1)
    );

    // 全削除でファイルも消える
    rt_reloaded.learn_clear();
    assert_eq!(rt_reloaded.auto_english_len(), 0);
    assert!(!path.exists());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn server_rpc_applies_app_overrides_and_learning() {
    use nagi_server::{Server, ServerOptions, build};
    use serde_json::{Value, json};

    let dir = std::env::temp_dir().join(format!("nagi-srv-auto-en-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    std::fs::write(
        dir.join("config.toml"),
        "[apps]\ncode_mode = \"keep\"\n\n[input.auto_english]\nmode = \"conservative\"\n\n[input.auto_english.app_overrides]\n\"com.apple.Terminal\" = \"standard\"\n\"com.microsoft.VSCode\" = \"aggressive\"\n",
    )
    .unwrap();
    let mut built = build(&ServerOptions {
        data_dir: None,
        user_dir: Some(dir.clone()),
        config_path: Some(dir.join("config.toml")),
        use_llm: false,
        ..ServerOptions::default()
    });
    built.pipeline = Arc::new({
        let mut p = Pipeline::new(
            Some(dict_with_extra(EXTRA)),
            Some(Box::new(FakeModel::new(&[]))),
            built.runtime.clone(),
        );
        p.set_english_lexicon(Some(lexicon(&[("typescript", 70)])));
        p
    });
    let mut s = Server::from_built(built);
    let call = |s: &mut Server, id: i64, method: &str, params: Value| -> Value {
        let lines = s.handle_line(
            &json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}).to_string(),
        );
        let v: Value = serde_json::from_str(&lines[0]).unwrap();
        assert!(v.get("error").is_none(), "RPC error for {method}: {v}");
        v
    };
    let type_word = |s: &mut Server, base_id: i64, word: &str| -> String {
        let mut last = String::new();
        for (i, ch) in word.chars().enumerate() {
            let r = call(
                s,
                base_id + i as i64,
                "process_key",
                json!({"session_id":"s","keysym":ch as u32,"keycode":0,"text":ch.to_string(),
                       "modifiers":{"shift":false,"ctrl":false,"alt":false,"meta":false},"kind":"down"}),
            );
            if let Some(t) = r["result"]["preedit"]["text"].as_str() {
                last = t.to_string();
            }
        }
        last
    };
    call(
        &mut s,
        1,
        "initialize",
        json!({"protocol_version":1,"client_name":"t","client_version":"0","os":"macos"}),
    );

    // 規定アプリ: Conservative（入力中はかな、Space の 2 番目に ASCII）
    call(
        &mut s,
        2,
        "set_context",
        json!({"session_id":"s","app_id":"com.apple.Notes"}),
    );
    assert_eq!(
        type_word(&mut s, 10, "typescript"),
        reading_of("typescript")
    );
    let sp = call(
        &mut s,
        25,
        "perform_action",
        json!({"session_id":"s","action":{"type":"space"}}),
    );
    assert_eq!(
        sp["result"]["candidates"]["items"][1]["surface"],
        "typescript"
    );
    assert_ne!(
        sp["result"]["candidates"]["items"][0]["surface"],
        "typescript"
    );
    call(&mut s, 26, "reset", json!({"session_id":"s"}));

    // Terminal: Standard（入力中はかな、Space で先頭に昇格）
    call(
        &mut s,
        3,
        "set_context",
        json!({"session_id":"s","app_id":"com.apple.Terminal"}),
    );
    assert_eq!(
        type_word(&mut s, 30, "typescript"),
        reading_of("typescript")
    );
    let sp = call(
        &mut s,
        45,
        "perform_action",
        json!({"session_id":"s","action":{"type":"space"}}),
    );
    assert_eq!(sp["result"]["preedit"]["text"], "typescript");
    assert_eq!(
        sp["result"]["candidates"]["items"][0]["surface"],
        "typescript"
    );
    call(&mut s, 46, "reset", json!({"session_id":"s"}));

    // VSCode: Aggressive（入力中から typescript に切り替わり、commit で確定＋学習される）
    call(
        &mut s,
        4,
        "set_context",
        json!({"session_id":"s","app_id":"com.microsoft.VSCode"}),
    );
    assert_eq!(type_word(&mut s, 50, "typescript"), "typescript");
    let c = call(
        &mut s,
        65,
        "perform_action",
        json!({"session_id":"s","action":{"type":"commit"}}),
    );
    assert_eq!(c["result"]["commit"], "typescript");

    // focus_out で auto_english.tsv に保存され、clear_learning で消える
    call(&mut s, 70, "focus_out", json!({"session_id":"s"}));
    assert!(dir.join(nagi_server::auto_english::FILE_NAME).exists());
    call(&mut s, 71, "clear_learning", json!({}));
    assert!(!dir.join(nagi_server::auto_english::FILE_NAME).exists());

    let _ = std::fs::remove_dir_all(&dir);
}
