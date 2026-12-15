//! 辞書・モデルの配置状況と、アプリ内の取得（`imserver --install-data` を別プロセスで起動する）。
//! HTTP クライアントは持たず、取得はコアの `install_data` に任せる。パス・引数はクライアントから受け取らない
//! （取得するモデルは固定の選択肢だけ）。

use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use serde::Serialize;

/// 取得できるモデル（`--model`）
pub fn model_arg(choice: &str) -> Option<&'static str> {
    match choice {
        "small" => Some("small"),
        "xsmall" => Some("xsmall"),
        "none" => Some("none"),
        _ => None,
    }
}

/// 取得できるスタイル変換モデル（`--preset`）
pub fn style_preset_arg(choice: &str) -> Option<&'static str> {
    match choice {
        "style-standard" => Some("standard"),
        "style-light" => Some("light"),
        _ => None,
    }
}

enum InstallTarget {
    Data(&'static str),
    Style(&'static str),
}

fn install_target(choice: &str) -> Option<InstallTarget> {
    model_arg(choice)
        .map(InstallTarget::Data)
        .or_else(|| style_preset_arg(choice).map(InstallTarget::Style))
}

/// ファイル名から種類を決める（変換モデル `zenz-*` / スタイル変換モデル `Qwen*` / その他）
fn model_kind(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("zenz") {
        "convert"
    } else if lower.starts_with("qwen") {
        "style"
    } else {
        "other"
    }
}

/// 置き場にあるモデル 1 つ
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct ModelFile {
    /// ファイル名
    pub name: String,
    /// `convert`（変換）/ `style`（スタイル変換）/ `other`
    pub kind: &'static str,
    /// 大きさ（バイト）
    pub bytes: u64,
}

/// 取得できるモデルの配布情報（画面の「直接ダウンロード」「配布ページ」リンク用）。
/// URL・ファイル名・SHA-256 の正は `core/datafetch/src/model.rs`（取得自体は `imserver` が行う）
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct ModelLink {
    /// 取得ボタンの選択肢（`model_arg` / `style_preset_arg` が受ける値）
    pub choice: &'static str,
    /// `convert`（変換モデル）/ `style`（スタイル変換モデル）
    pub kind: &'static str,
    /// 表示名
    pub name: &'static str,
    /// 配置先のファイル名
    pub file: &'static str,
    /// 大きさの目安（表示用）
    pub size: &'static str,
    /// ライセンス表記
    pub license: &'static str,
    /// 直接ダウンロードの URL
    pub download_url: &'static str,
    /// 配布ページ（Hugging Face）の URL
    pub page_url: &'static str,
    /// 配置後のファイルの SHA-256
    pub sha256: &'static str,
}

/// 取得できる 4 モデルの配布情報
pub const MODEL_LINKS: &[ModelLink] = &[
    ModelLink {
        choice: "small",
        kind: "convert",
        name: "zenz-v3.1-small（標準）",
        file: "zenz-v3.1-small-Q5_K_M.gguf",
        size: "約 70 MB",
        license: "CC BY-SA 4.0",
        download_url: "https://huggingface.co/Miwa-Keita/zenz-v3.1-small-gguf/resolve/ddf6e44b2e05ab7ea9a3e31559c5e7948761365c/ggml-model-Q5_K_M.gguf",
        page_url: "https://huggingface.co/Miwa-Keita/zenz-v3.1-small-gguf",
        sha256: "4de930c06bef8c263aa1aa40684af206db4ce1b96375b3b8ed0ea508e0b14f6c",
    },
    ModelLink {
        choice: "xsmall",
        kind: "convert",
        name: "zenz-v3.1-xsmall（軽量）",
        file: "zenz-v3.1-xsmall-Q5_K_M.gguf",
        size: "約 20 MB",
        license: "CC BY-SA 4.0",
        download_url: "https://huggingface.co/Miwa-Keita/zenz-v3.1-xsmall-gguf/resolve/5c0c4db8c8cc66a6ef01520475bebd56b41f6236/ggml-model-Q5_K_M.gguf",
        page_url: "https://huggingface.co/Miwa-Keita/zenz-v3.1-xsmall-gguf",
        sha256: "189638370c43292fd54ba5e83854b24887ddd57e8914e19095514e663f60c7f5",
    },
    ModelLink {
        choice: "style-standard",
        kind: "style",
        name: "Qwen2.5-1.5B-Instruct（標準）",
        file: "qwen2.5-1.5b-instruct-q4_k_m.gguf",
        size: "約 1.04 GB",
        license: "Apache-2.0",
        download_url: "https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF/resolve/main/qwen2.5-1.5b-instruct-q4_k_m.gguf",
        page_url: "https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF",
        sha256: "6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e",
    },
    ModelLink {
        choice: "style-light",
        kind: "style",
        name: "Qwen2.5-0.5B-Instruct（軽量）",
        file: "qwen2.5-0.5b-instruct-q4_k_m.gguf",
        size: "約 469 MB",
        license: "Apache-2.0",
        download_url: "https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct-GGUF/resolve/main/qwen2.5-0.5b-instruct-q4_k_m.gguf",
        page_url: "https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct-GGUF",
        sha256: "74a4da8c9fdbcd15bd1f6d01d621410d31c6fc00986f5eb687824e7b93d7a9db",
    },
];

/// 辞書・モデルの配置状況
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct DataStatus {
    /// 取得できるモデルの配布情報
    pub catalog: &'static [ModelLink],
    /// 置き場（決まらないときは `None`）
    pub data_dir: Option<String>,
    /// 辞書 `dict/nagi-dict.bin` の大きさ（無ければ `None`）
    pub dict_bytes: Option<u64>,
    /// `models/` の `.gguf`
    pub models: Vec<ModelFile>,
}

/// 置き場の中身を調べる
pub fn scan(data_dir: Option<&Path>) -> DataStatus {
    let Some(dir) = data_dir else {
        return DataStatus {
            catalog: MODEL_LINKS,
            data_dir: None,
            dict_bytes: None,
            models: Vec::new(),
        };
    };
    let dict_bytes = std::fs::metadata(dir.join("dict").join("nagi-dict.bin"))
        .ok()
        .map(|m| m.len())
        .filter(|n| *n > 0);
    let mut models: Vec<ModelFile> = std::fs::read_dir(dir.join("models"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.ends_with(".gguf").then(|| ModelFile {
                kind: model_kind(&name),
                bytes: e.metadata().map_or(0, |m| m.len()),
                name,
            })
        })
        .collect();
    models.sort_by(|a, b| a.name.cmp(&b.name));
    DataStatus {
        catalog: MODEL_LINKS,
        data_dir: Some(dir.to_string_lossy().into_owned()),
        dict_bytes,
        models,
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
/// 取得の状態
#[serde(tag = "state", rename_all = "snake_case")]
pub enum InstallState {
    /// 未実行
    Idle,
    /// 実行中（`message` は画面に出す進捗）
    Running {
        /// 進捗の説明
        message: String,
    },
    /// 成功
    Done,
    /// 失敗
    Failed {
        /// 画面に出す理由
        message: String,
    },
}

/// 進捗行（`imserver` の標準出力の JSON）から、画面に出す短い説明を作る。入力内容は含まれない
pub fn progress_message(line: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    let stage = v.get("stage")?.as_str()?;
    let label = match stage {
        "dict_fetch" => "辞書を取得しています",
        "dict_build" => "辞書を組み立てています",
        "model_fetch" | "model" => "モデルを取得しています",
        "style_model_fetch" => "スタイル変換モデルを取得しています",
        "error" => "失敗しました",
        _ => "取得しています",
    };
    Some(label.to_owned())
}

/// 取得を始められなかった理由
#[derive(Debug, PartialEq, Eq)]
pub enum StartError {
    /// モデルの指定が選択肢にない（要求が不正）
    InvalidModel,
    /// いまは始められない（実行中・置き場が未定・起動に失敗）。画面に出す文言
    Unavailable(String),
}

impl StartError {
    /// 画面に出す文言
    pub fn message(&self) -> &str {
        match self {
            StartError::InvalidModel => "取得するモデルの指定が正しくありません",
            StartError::Unavailable(m) => m,
        }
    }
}

/// 取得の起動と状態。同時には 1 つだけ走る
pub struct DataInstaller {
    exe: PathBuf,
    data_dir: Option<PathBuf>,
    state: Arc<Mutex<InstallState>>,
    /// 実行中の取得プロセス（終了時に止めるため、待つスレッドと共有する）
    child: Arc<Mutex<Option<Child>>>,
    /// 出力を読んで終了を待つスレッド
    worker: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl DataInstaller {
    /// `exe` は `imserver`、`data_dir` は取得先
    pub fn new(exe: PathBuf, data_dir: Option<PathBuf>) -> Self {
        Self {
            exe,
            data_dir: resolve_data_dir(data_dir, std::env::var_os("NAGI_DATA_DIR")),
            state: Arc::new(Mutex::new(InstallState::Idle)),
            child: Arc::new(Mutex::new(None)),
            worker: Mutex::new(None),
        }
    }

    /// 置き場の中身
    pub fn status(&self) -> DataStatus {
        scan(self.data_dir.as_deref())
    }

    /// 取得の状態
    pub fn state(&self) -> InstallState {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// 取得を始める。指定が不正なら [`StartError::InvalidModel`]、実行中・置き場が未定・起動できないなら
    /// [`StartError::Unavailable`]（どちらも画面に出す文言つき）
    pub fn start(&self, model: &str) -> Result<(), StartError> {
        let target = install_target(model).ok_or(StartError::InvalidModel)?;
        let dir = self.data_dir.clone().ok_or_else(|| {
            StartError::Unavailable(
                "データの置き場が決まっていません（--data-dir か NAGI_DATA_DIR）".to_owned(),
            )
        })?;
        {
            let mut state = self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if matches!(*state, InstallState::Running { .. }) {
                return Err(StartError::Unavailable("すでに取得しています".to_owned()));
            }
            *state = InstallState::Running {
                message: "準備しています".to_owned(),
            };
        }
        let mut command = Command::new(&self.exe);
        match target {
            InstallTarget::Data(m) => {
                command
                    .args(["--install-data", "--data-dir"])
                    .arg(&dir)
                    .args(["--model", m]);
            }
            InstallTarget::Style(preset) => {
                command
                    .args(["--install-style-model", "--data-dir"])
                    .arg(&dir)
                    .args(["--preset", preset]);
            }
        }
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        crate::backend::no_window(&mut command);
        let state = self.state.clone();
        let set = move |s: InstallState| {
            *state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = s;
        };
        let mut child = match command.spawn() {
            Ok(c) => c,
            Err(e) => {
                let message = format!("取得を始められません（{}）", e.kind());
                set(InstallState::Failed {
                    message: message.clone(),
                });
                return Err(StartError::Unavailable(message));
            }
        };
        let stdout = child.stdout.take();
        *lock(&self.child) = Some(child);
        let progress = self.state.clone();
        let child_slot = self.child.clone();
        let handle = std::thread::spawn(move || {
            if let Some(out) = stdout {
                for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                    if let Some(message) = progress_message(&line) {
                        *lock(&progress) = InstallState::Running { message };
                    }
                }
            }
            // 出力が閉じた（終了した、または Drop で止められた）。止められていれば `child` は既に無い
            let child = lock(&child_slot).take();
            let status = child.map(|mut c| c.wait());
            match status {
                Some(Ok(s)) if s.success() => set(InstallState::Done),
                Some(Ok(_)) => set(InstallState::Failed {
                    message: "取得に失敗しました。ネットワークとディスクの空きを確認してください"
                        .to_owned(),
                }),
                Some(Err(_)) => set(InstallState::Failed {
                    message: "取得の終了を確認できませんでした".to_owned(),
                }),
                None => set(InstallState::Failed {
                    message: "取得を中断しました".to_owned(),
                }),
            }
        });
        *lock(&self.worker) = Some(handle);
        Ok(())
    }
}

impl Drop for DataInstaller {
    /// 設定画面の終了時に、実行中の取得（`imserver --install-data`）を止めて孤児にしない
    fn drop(&mut self) {
        let child = lock(&self.child).take();
        if let Some(mut child) = child {
            let _ = child.kill();
            let _ = child.wait();
        }
        let handle = lock(&self.worker).take();
        if let Some(handle) = handle {
            let _ = handle.join();
        }
    }
}

fn resolve_data_dir(
    explicit: Option<PathBuf>,
    env_value: Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    explicit.or_else(|| env_value.filter(|v| !v.is_empty()).map(PathBuf::from))
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_choices_are_a_fixed_set() {
        assert_eq!(model_arg("small"), Some("small"));
        assert_eq!(model_arg("none"), Some("none"));
        assert_eq!(style_preset_arg("style-standard"), Some("standard"));
        assert_eq!(style_preset_arg("style-light"), Some("light"));
        assert_eq!(style_preset_arg("small"), None);
        assert_eq!(model_arg("../x"), None);
        assert_eq!(model_arg(""), None);
    }

    #[test]
    fn model_links_match_install_choices_and_are_https_hf() {
        for l in MODEL_LINKS {
            let known = match l.kind {
                "convert" => model_arg(l.choice).is_some(),
                _ => style_preset_arg(l.choice).is_some(),
            };
            assert!(known, "{}", l.choice);
            assert_eq!(model_kind(l.file), l.kind, "{}", l.file);
            assert!(l.download_url.starts_with(l.page_url), "{}", l.choice);
            assert!(l.page_url.starts_with("https://huggingface.co/"));
            assert_eq!(l.sha256.len(), 64);
        }
        assert_eq!(MODEL_LINKS.len(), 4);
    }

    #[test]
    fn models_are_classified_by_name() {
        assert_eq!(model_kind("zenz-v3.1-small-Q5_K_M.gguf"), "convert");
        assert_eq!(model_kind("Qwen2.5-1.5B-Instruct-Q4_K_M.gguf"), "style");
        assert_eq!(model_kind("other.gguf"), "other");
    }

    #[test]
    fn scan_reports_dict_and_models() {
        let dir = std::env::temp_dir().join(format!("nagi-data-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("dict")).unwrap();
        std::fs::create_dir_all(dir.join("models")).unwrap();
        std::fs::write(dir.join("dict").join("nagi-dict.bin"), b"abc").unwrap();
        std::fs::write(dir.join("models").join("zenz-x.gguf"), b"12").unwrap();
        std::fs::write(dir.join("models").join("readme.txt"), b"1").unwrap();
        let s = scan(Some(&dir));
        assert_eq!(s.dict_bytes, Some(3));
        assert_eq!(
            s.models,
            vec![ModelFile {
                name: "zenz-x.gguf".into(),
                kind: "convert",
                bytes: 2
            }]
        );
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(scan(None).data_dir, None);
        assert_eq!(scan(Some(&dir)).dict_bytes, None);
    }

    #[test]
    fn progress_lines_become_short_messages() {
        assert_eq!(
            progress_message(r#"{"stage":"dict_fetch","file":"a"}"#).as_deref(),
            Some("辞書を取得しています")
        );
        assert_eq!(
            progress_message(r#"{"stage":"style_model_fetch","bytes":0,"total":100}"#).as_deref(),
            Some("スタイル変換モデルを取得しています")
        );
        assert_eq!(progress_message("not json"), None);
    }

    #[test]
    fn start_rejects_unknown_models_and_missing_dir() {
        let i = DataInstaller::new(PathBuf::from("/nonexistent"), None);
        assert_eq!(i.start("bogus"), Err(StartError::InvalidModel));
        assert!(matches!(i.start("small"), Err(StartError::Unavailable(_))));
        let j = DataInstaller::new(PathBuf::from("/nonexistent/imserver"), Some("/tmp".into()));
        assert!(matches!(j.start("small"), Err(StartError::Unavailable(_))));
        assert!(matches!(j.state(), InstallState::Failed { .. }));
    }

    #[cfg(unix)]
    #[test]
    fn dropping_the_installer_kills_a_running_child() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("nagi-data-drop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("fake-imserver");
        let pidfile = dir.join("pid");
        let pidtmp = dir.join("pid.tmp");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\necho $$ > '{}' && mv '{}' '{}'\nexec sleep 30\n",
                pidtmp.display(),
                pidtmp.display(),
                pidfile.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let installer = DataInstaller::new(script, Some(dir.clone()));
        installer.start("none").unwrap();
        assert!(matches!(installer.state(), InstallState::Running { .. }));
        for _ in 0..100 {
            if pidfile.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let pid: u32 = std::fs::read_to_string(&pidfile)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        drop(installer);
        let alive = if cfg!(target_os = "linux") {
            std::path::Path::new(&format!("/proc/{pid}")).exists()
                && !std::fs::read_to_string(format!("/proc/{pid}/stat"))
                    .is_ok_and(|s| s.contains(") Z"))
        } else {
            std::process::Command::new("ps")
                .args(["-p", &pid.to_string()])
                .output()
                .is_ok_and(|o| o.status.success())
        };
        assert!(!alive, "child {pid} is still running");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_data_dir_env_is_ignored() {
        // NAGI_DATA_DIR が空文字列でも、置き場は「未定」のまま（カレントディレクトリにしない）
        assert_eq!(
            resolve_data_dir(None, Some(std::ffi::OsString::new())),
            None
        );
        assert_eq!(resolve_data_dir(None, None), None);
        assert_eq!(
            resolve_data_dir(None, Some(std::ffi::OsString::from("/d"))),
            Some(PathBuf::from("/d"))
        );
        assert_eq!(
            resolve_data_dir(
                Some(PathBuf::from("/explicit")),
                Some(std::ffi::OsString::from("/d"))
            ),
            Some(PathBuf::from("/explicit"))
        );
    }

    #[cfg(unix)]
    #[test]
    fn style_model_install_invokes_imserver_with_preset() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("nagi-data-style-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("fake-imserver");
        let args_log = dir.join("args.txt");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\nprintf '%s\n' \"$@\" > '{}'\nprintf '{{\"stage\":\"style_model_fetch\",\"bytes\":0,\"total\":10}}\n'\nprintf '{{\"stage\":\"done\",\"changed\":true}}\n'\n",
                args_log.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

        let installer = DataInstaller::new(script, Some(dir.clone()));
        installer.start("style-light").unwrap();
        for _ in 0..100 {
            if matches!(installer.state(), InstallState::Done) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(installer.state(), InstallState::Done);
        let logged = std::fs::read_to_string(&args_log).unwrap();
        let lines: Vec<&str> = logged.lines().collect();
        assert_eq!(
            lines,
            [
                "--install-style-model",
                "--data-dir",
                dir.to_str().unwrap(),
                "--preset",
                "light",
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
