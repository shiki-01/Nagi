//! 英語の自動判定（日英混在入力）に対する学習ストア。
//!
//! 利用者が英語候補を確定した語（昇格）と、日本語（かな等）へ戻した語（抑制）の回数を
//! `<user-dir>/auto_english.tsv` に保存し、`nagi_english::Judge::judge_with_learning` へ渡す。
//!
//! ファイルの形: 1 行目 `# nagi auto_english v1`、以降 `打鍵列<TAB>英語回数<TAB>日本語回数`。
//! 不正な行は読み飛ばす。学習は通常の学習と同じ条件で止める（`learning.enabled`・
//! 停止リストのアプリ・secure input。停止中は記録も参照もしない）。`clear_learning` で消える。
//!
//! 件数は [`MAX_WORDS`] まで。超えたときは合計回数の最も少ない語（同じなら鍵の順で後ろ）を落とす。

use nagi_english::EnglishPreference;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// 保存ファイル名（`<user-dir>` 直下）
pub const FILE_NAME: &str = "auto_english.tsv";

/// ヘッダ行（形式の版を含む）
const HEADER: &str = "# nagi auto_english v1";

/// 記憶する語の最大件数
pub const MAX_WORDS: usize = 5000;

/// 回数の上限
const MAX_COUNT: u32 = 1_000_000;

/// 英語の自動判定で学習する語ごとの確定・戻し回数（小文字 ASCII 打鍵列 → 回数）
#[derive(Default)]
pub struct AutoEnglishStore {
    prefs: Mutex<BTreeMap<String, EnglishPreference>>,
    dirty: AtomicBool,
}

impl AutoEnglishStore {
    /// 空のストアを作る
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, EnglishPreference>> {
        self.prefs.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 対象となる打鍵列か（3 文字以上の小文字 ASCII のみ）
    fn valid_raw(raw: &str) -> bool {
        raw.len() >= 3 && raw.bytes().all(|b| b.is_ascii_lowercase())
    }

    /// ファイルから読んで置き換える。無い・ヘッダが違うときは何もしない。読めたら `true`
    pub fn load(&self, path: &Path) -> bool {
        let Ok(text) = std::fs::read_to_string(path) else {
            return false;
        };
        let mut lines = text.lines();
        if lines.next().map(str::trim_end) != Some(HEADER) {
            return false;
        }
        let mut prefs = BTreeMap::new();
        for line in lines {
            let mut parts = line.split('\t');
            let (Some(raw), Some(en), Some(ja), None) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            if !Self::valid_raw(raw) || prefs.len() >= MAX_WORDS {
                continue;
            }
            let (Ok(english), Ok(japanese)) = (en.trim().parse::<u32>(), ja.trim().parse::<u32>())
            else {
                continue;
            };
            if english == 0 && japanese == 0 {
                continue;
            }
            prefs.insert(
                raw.to_string(),
                EnglishPreference {
                    english: english.min(MAX_COUNT),
                    japanese: japanese.min(MAX_COUNT),
                },
            );
        }
        *self.lock() = prefs;
        self.dirty.store(false, Ordering::Relaxed);
        true
    }

    /// 打鍵列 `raw` の選択を記録する（`english == true` なら英語確定、`false` ならかな戻し等）
    pub fn record(&self, raw: &str, english: bool) {
        if !Self::valid_raw(raw) {
            return;
        }
        let mut prefs = self.lock();
        let entry = prefs.entry(raw.to_string()).or_default();
        if english {
            entry.english = entry.english.saturating_add(1).min(MAX_COUNT);
        } else {
            entry.japanese = entry.japanese.saturating_add(1).min(MAX_COUNT);
        }
        if prefs.len() > MAX_WORDS
            && let Some(old) = prefs
                .iter()
                .filter(|(k, _)| k.as_str() != raw)
                .min_by(|a, b| {
                    let ta = a.1.english.saturating_add(a.1.japanese);
                    let tb = b.1.english.saturating_add(b.1.japanese);
                    ta.cmp(&tb).then(b.0.cmp(a.0))
                })
                .map(|(k, _)| k.clone())
        {
            prefs.remove(&old);
        }
        self.dirty.store(true, Ordering::Relaxed);
    }

    /// 打鍵列 `raw` の学習済み回数
    pub fn get(&self, raw: &str) -> Option<EnglishPreference> {
        if !Self::valid_raw(raw) {
            return None;
        }
        self.lock().get(raw).copied()
    }

    /// 記憶している件数
    pub fn len(&self) -> usize {
        self.lock().len()
    }

    /// 空か
    pub fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }

    /// 全て消す（次の flush でファイルも消える）
    pub fn clear(&self) {
        self.lock().clear();
        self.dirty.store(true, Ordering::Relaxed);
    }

    /// 保存していない変更があるか
    pub fn is_dirty(&self) -> bool {
        self.dirty.load(Ordering::Relaxed)
    }

    /// 変更があるときだけ書く。空ならファイルを消す。`<path>.lock` で排他し、一時ファイル → rename で原子的に書く
    pub fn flush(&self, path: &Path) -> std::io::Result<()> {
        if !self.is_dirty() {
            return Ok(());
        }
        let lock = nagi_learn::FlushLock::acquire(path, None)
            .map_err(std::io::Error::other)?
            .ok_or_else(|| std::io::Error::other("lock timeout"))?;
        self.flush_with_lock(path, &lock)
    }

    /// 取得済みの [`nagi_learn::FlushLock`] の下で書き出す
    pub fn flush_with_lock(
        &self,
        path: &Path,
        _lock: &nagi_learn::FlushLock,
    ) -> std::io::Result<()> {
        if !self.dirty.swap(false, Ordering::Relaxed) {
            return Ok(());
        }
        let prefs = self.lock().clone();
        let result = if prefs.is_empty() {
            match std::fs::remove_file(path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            }
        } else {
            save(path, &prefs)
        };
        if result.is_err() {
            self.dirty.store(true, Ordering::Relaxed);
        }
        result
    }
}

fn save(path: &Path, prefs: &BTreeMap<String, EnglishPreference>) -> std::io::Result<()> {
    let mut text = String::new();
    text.push_str(HEADER);
    text.push('\n');
    for (raw, p) in prefs {
        text.push_str(raw);
        text.push('\t');
        text.push_str(&p.english.to_string());
        text.push('\t');
        text.push_str(&p.japanese.to_string());
        text.push('\n');
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut temp = path.to_path_buf();
    temp.set_extension("tmp");
    std::fs::write(&temp, text)?;
    std::fs::rename(&temp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("nagi-auto-english-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn record_get_and_validation() {
        let s = AutoEnglishStore::new();
        s.record("kubernetes", true);
        s.record("kubernetes", true);
        s.record("kubernetes", false);
        assert_eq!(
            s.get("kubernetes"),
            Some(EnglishPreference {
                english: 2,
                japanese: 1,
            })
        );
        // 3 文字未満・大文字・記号は無視する
        s.record("go", true);
        s.record("GoLang", true);
        s.record("a-b", true);
        assert_eq!(s.len(), 1);
        assert_eq!(s.get("go"), None);
    }

    #[test]
    fn flush_load_and_clear_roundtrip() {
        let dir = temp_dir("roundtrip");
        let path = dir.join(FILE_NAME);
        let s = AutoEnglishStore::new();
        s.record("typescript", false);
        s.record("kubernetes", true);
        s.flush(&path).unwrap();
        assert!(!s.is_dirty());

        let loaded = AutoEnglishStore::new();
        assert!(loaded.load(&path));
        assert_eq!(
            loaded.get("typescript"),
            Some(EnglishPreference {
                english: 0,
                japanese: 1,
            })
        );
        assert_eq!(
            loaded.get("kubernetes"),
            Some(EnglishPreference {
                english: 1,
                japanese: 0,
            })
        );
        loaded.clear();
        loaded.flush(&path).unwrap();
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn evicts_lowest_total_over_limit() {
        let s = AutoEnglishStore::new();
        s.record("keep", true);
        s.record("keep", true);
        for i in 0..MAX_WORDS {
            let w: String = format!("w{i}")
                .chars()
                .map(|c| {
                    if c.is_ascii_digit() {
                        (b'a' + (c as u8 - b'0')) as char
                    } else {
                        c
                    }
                })
                .collect();
            let w = format!("word{w}");
            s.record(&w, true);
        }
        assert_eq!(s.len(), MAX_WORDS);
        assert!(s.get("keep").is_some());
    }
}
