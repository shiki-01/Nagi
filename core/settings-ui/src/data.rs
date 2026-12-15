//! 辞書・モデルの配置状況と、アプリ内の取得（`imserver --install-data` を別プロセスで起動する）。
//! HTTP クライアントは持たず、取得はコアの `install_data` に任せる。パス・引数はクライアントから受け取らない
//! （取得するモデルは固定の選択肢だけ）。

use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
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

/// 辞書・モデルの配置状況
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct DataStatus {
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
        "error" => "失敗しました",
        _ => "取得しています",
    };
    Some(label.to_owned())
}

/// 取得の起動と状態。同時には 1 つだけ走る
pub struct DataInstaller {
    exe: PathBuf,
    data_dir: Option<PathBuf>,
    state: Arc<Mutex<InstallState>>,
}

impl DataInstaller {
    /// `exe` は `imserver`、`data_dir` は取得先
    pub fn new(exe: PathBuf, data_dir: Option<PathBuf>) -> Self {
        Self {
            exe,
            data_dir: data_dir.or_else(|| std::env::var_os("NAGI_DATA_DIR").map(PathBuf::from)),
            state: Arc::new(Mutex::new(InstallState::Idle)),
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

    /// 取得を始める。実行中・置き場が未定ならエラー（画面に出す文言）
    pub fn start(&self, model: &str) -> Result<(), String> {
        let model = model_arg(model).ok_or("取得するモデルの指定が正しくありません")?;
        let dir = self
            .data_dir
            .clone()
            .ok_or("データの置き場が決まっていません（--data-dir か NAGI_DATA_DIR）")?;
        {
            let mut state = self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if matches!(*state, InstallState::Running { .. }) {
                return Err("すでに取得しています".to_owned());
            }
            *state = InstallState::Running {
                message: "準備しています".to_owned(),
            };
        }
        let mut command = Command::new(&self.exe);
        command
            .args(["--install-data", "--data-dir"])
            .arg(&dir)
            .args(["--model", model])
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
                return Err(message);
            }
        };
        let stdout = child.stdout.take();
        let progress = self.state.clone();
        std::thread::spawn(move || {
            if let Some(out) = stdout {
                for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                    if let Some(message) = progress_message(&line) {
                        *progress
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner) =
                            InstallState::Running { message };
                    }
                }
            }
            match child.wait() {
                Ok(s) if s.success() => set(InstallState::Done),
                Ok(_) => set(InstallState::Failed {
                    message: "取得に失敗しました。ネットワークとディスクの空きを確認してください"
                        .to_owned(),
                }),
                Err(_) => set(InstallState::Failed {
                    message: "取得の終了を確認できませんでした".to_owned(),
                }),
            }
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_choices_are_a_fixed_set() {
        assert_eq!(model_arg("small"), Some("small"));
        assert_eq!(model_arg("none"), Some("none"));
        assert_eq!(model_arg("../x"), None);
        assert_eq!(model_arg(""), None);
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
        assert_eq!(progress_message("not json"), None);
    }

    #[test]
    fn start_rejects_unknown_models_and_missing_dir() {
        let i = DataInstaller::new(PathBuf::from("/nonexistent"), None);
        assert!(i.start("bogus").is_err());
        assert!(i.start("small").is_err());
        let j = DataInstaller::new(PathBuf::from("/nonexistent/imserver"), Some("/tmp".into()));
        assert!(j.start("small").is_err());
        assert!(matches!(j.state(), InstallState::Failed { .. }));
    }
}
