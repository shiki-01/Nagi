//! `imserver --install-data`: 辞書とモデルを利用者の手元で取得して組み立てる。
//!
//! `<data_dir>/dict/mozc/` へ Mozc OSS 辞書を取得し、`<data_dir>/dict/nagi-dict.bin` を組み立て、
//! `<data_dir>/models/` へ zenz モデルを取得し、`<data_dir>/english/words.fst`（英語の自動判定の語彙。
//! SCOWL から組み立て）と `<data_dir>/loanword/loanword.fst`（カタカナ語の原語。JMdict から組み立て。
//! 失敗しても警告だけ）を取得する。SHA-256 が一致する取得済みファイルはスキップする。
//! 進捗は標準出力に 1 行 1 JSON で出す（フロントがパースする）。人向けのログは標準エラー。
//!
//! 取得処理は feature `data-install`（`nagi-datafetch`）が必要。引数解析は feature によらず行い、
//! 無効なビルドでは [`run`] がエラーを返す。

use std::path::PathBuf;

/// 取得するモデルの選択
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelChoice {
    /// zenz-v3.1-small（既定）
    Small,
    /// zenz-v3.1-xsmall
    Xsmall,
    /// モデルを取得しない
    None,
}

/// `--install-data` の引数
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallArgs {
    /// データディレクトリ（`--data-dir` または `NAGI_DATA_DIR`）
    pub data_dir: PathBuf,
    /// 取得するモデル（`--model`。既定 small）
    pub model: ModelChoice,
}

/// スタイル変換モデルのプリセット（`--preset`）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StylePresetChoice {
    /// Qwen2.5-1.5B-Instruct Q4_K_M（既定）
    Standard,
    /// Qwen2.5-0.5B-Instruct Q4_K_M
    Light,
}

/// `--install-style-model` の引数
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleInstallArgs {
    /// データディレクトリ（`--data-dir` または `NAGI_DATA_DIR`）
    pub data_dir: PathBuf,
    /// 取得するスタイル変換モデルのプリセット（`--preset`。既定 standard）
    pub preset: StylePresetChoice,
}

/// 引数に `--install-data` があれば [`InstallArgs`] を返す（無ければ `None`）。
/// 受け付ける引数は `--install-data` `--data-dir` `--model small|xsmall|none` のみ。
/// `--data-dir` が無ければ環境変数 `NAGI_DATA_DIR` を使う
pub fn parse_install_args<I: Iterator<Item = String>>(
    args: I,
) -> Result<Option<InstallArgs>, String> {
    parse_install_args_with_env(args, std::env::var_os("NAGI_DATA_DIR").map(PathBuf::from))
}

/// [`parse_install_args`] の環境変数を引数で与える版（テスト用）
pub fn parse_install_args_with_env<I: Iterator<Item = String>>(
    args: I,
    env_data_dir: Option<PathBuf>,
) -> Result<Option<InstallArgs>, String> {
    let args: Vec<String> = args.collect();
    if !args.iter().any(|a| a == "--install-data") {
        return Ok(None);
    }
    let mut data_dir = env_data_dir;
    let mut model = ModelChoice::Small;
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--install-data" => {}
            "--data-dir" => {
                data_dir = Some(PathBuf::from(
                    it.next()
                        .ok_or_else(|| "--data-dir に値がありません".to_string())?,
                ));
            }
            "--model" => {
                let v = it
                    .next()
                    .ok_or_else(|| "--model に値がありません".to_string())?;
                model = match v.as_str() {
                    "small" => ModelChoice::Small,
                    "xsmall" => ModelChoice::Xsmall,
                    "none" => ModelChoice::None,
                    _ => return Err(format!("--model は small / xsmall / none のいずれか: {v}")),
                };
            }
            other => return Err(format!("--install-data と併用できない引数: {other}")),
        }
    }
    let data_dir = data_dir.ok_or_else(|| {
        "--install-data には --data-dir（または NAGI_DATA_DIR）が必要です".to_string()
    })?;
    Ok(Some(InstallArgs { data_dir, model }))
}

/// 引数に `--install-style-model` があれば [`StyleInstallArgs`] を返す（無ければ `None`）。
/// 受け付ける引数は `--install-style-model` `--data-dir` `--preset standard|light` のみ。
/// `--data-dir` が無ければ環境変数 `NAGI_DATA_DIR` を使う
pub fn parse_style_install_args<I: Iterator<Item = String>>(
    args: I,
) -> Result<Option<StyleInstallArgs>, String> {
    parse_style_install_args_with_env(args, std::env::var_os("NAGI_DATA_DIR").map(PathBuf::from))
}

/// [`parse_style_install_args`] の環境変数を引数で与える版（テスト用）
pub fn parse_style_install_args_with_env<I: Iterator<Item = String>>(
    args: I,
    env_data_dir: Option<PathBuf>,
) -> Result<Option<StyleInstallArgs>, String> {
    let args: Vec<String> = args.collect();
    if !args.iter().any(|a| a == "--install-style-model") {
        return Ok(None);
    }
    let mut data_dir = env_data_dir;
    let mut preset = StylePresetChoice::Standard;
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--install-style-model" => {}
            "--data-dir" => {
                data_dir = Some(PathBuf::from(
                    it.next()
                        .ok_or_else(|| "--data-dir に値がありません".to_string())?,
                ));
            }
            "--preset" => {
                let v = it
                    .next()
                    .ok_or_else(|| "--preset に値がありません".to_string())?;
                preset = match v.as_str() {
                    "standard" => StylePresetChoice::Standard,
                    "light" => StylePresetChoice::Light,
                    _ => return Err(format!("--preset は standard / light のいずれか: {v}")),
                };
            }
            other => {
                return Err(format!("--install-style-model と併用できない引数: {other}"));
            }
        }
    }
    let data_dir = data_dir.ok_or_else(|| {
        "--install-style-model には --data-dir（または NAGI_DATA_DIR）が必要です".to_string()
    })?;
    Ok(Some(StyleInstallArgs { data_dir, preset }))
}

#[cfg(feature = "data-install")]
mod runner {
    use super::*;
    use nagi_datafetch::{ModelKind, Progress, StyleModelPreset};
    use serde_json::json;
    use std::io::Write;

    /// バイト進捗を間引く間隔
    const BYTES_STEP: u64 = 1_000_000;

    fn emit(value: serde_json::Value) {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{value}");
        let _ = out.flush();
    }

    fn emit_gguf_progress(
        stage: &str,
        default_total: u64,
        last_emitted: &mut u64,
        changed: &mut bool,
        p: Progress,
    ) {
        match p {
            Progress::Skipped { file, .. } => {
                crate::elog!("imserver: スキップ: {file} (SHA-256 一致)");
                emit(
                    json!({"stage": stage, "bytes": default_total, "total": default_total, "skipped": true}),
                );
            }
            Progress::Mismatched { file } => {
                crate::elog!("imserver: {file} は SHA-256 が不一致のため再取得します");
            }
            Progress::Download { file, .. } => {
                *changed = true;
                crate::elog!("imserver: ダウンロード中: {file}");
                *last_emitted = 0;
                emit(json!({"stage": stage, "bytes": 0, "total": default_total}));
            }
            Progress::Bytes { done, total, .. } => {
                let total = total.unwrap_or(default_total);
                if done == total || done - *last_emitted >= BYTES_STEP {
                    *last_emitted = done;
                    emit(json!({"stage": stage, "bytes": done, "total": total}));
                }
            }
            _ => {}
        }
    }

    /// 任意データ（語彙・原語）の進捗。段階名は `<prefix>_fetch` / `<prefix>_build`
    fn optional_progress(prefix: &str, last: &mut u64, p: Progress) {
        let fetch = format!("{prefix}_fetch");
        match p {
            Progress::Skipped { file, .. } => {
                crate::elog!("imserver: スキップ: {file} (SHA-256 一致)");
                emit(json!({"stage": fetch, "skipped": true}));
            }
            Progress::Download { file, .. } => {
                crate::elog!("imserver: ダウンロード中: {file}");
                *last = 0;
                emit(json!({"stage": fetch, "bytes": 0}));
            }
            Progress::Bytes { done, total, .. } => {
                if Some(done) == total || done - *last >= BYTES_STEP {
                    *last = done;
                    emit(json!({"stage": fetch, "bytes": done, "total": total}));
                }
            }
            Progress::BuildStart => emit(json!({"stage": format!("{prefix}_build")})),
            Progress::BuildDone { bytes, seconds, .. } => {
                crate::elog!(
                    "imserver: {prefix} の索引を組み立てました ({bytes} bytes, {seconds:.1}s)"
                );
            }
            _ => {}
        }
    }

    pub(super) fn run(args: &InstallArgs) -> Result<(), String> {
        let result = (|| {
            let dict_dir = args.data_dir.join("dict");
            let mozc_dir = dict_dir.join("mozc");
            let dict_path = dict_dir.join("nagi-dict.bin");

            // 1. Mozc 辞書の取得
            let mut downloaded = false;
            nagi_datafetch::fetch_mozc(&mozc_dir, &mut |p| match p {
                Progress::Skipped { file, index, count } => {
                    crate::elog!("imserver: スキップ: {file} (SHA-256 一致)");
                    emit(
                        json!({"stage": "dict_fetch", "file": file, "index": index, "count": count, "skipped": true}),
                    );
                }
                Progress::Download {
                    file, index, count, ..
                } => {
                    downloaded = true;
                    crate::elog!("imserver: ダウンロード中: {file} ({index}/{count})");
                    emit(
                        json!({"stage": "dict_fetch", "file": file, "index": index, "count": count}),
                    );
                }
                _ => {}
            })?;

            // 2. 辞書の組み立て（新しく取得した、または nagi-dict.bin が無いとき）
            let mut changed = downloaded;
            if downloaded || !dict_path.is_file() {
                changed = true;
                emit(json!({"stage": "dict_build"}));
                nagi_datafetch::build_mozc_dict(&mozc_dir, &dict_path, &mut |p| {
                    if let Progress::BuildDone { bytes, seconds, .. } = p {
                        crate::elog!(
                            "imserver: 辞書を組み立てました ({bytes} bytes, {seconds:.1}s)"
                        );
                    }
                })?;
            } else {
                crate::elog!("imserver: 辞書は最新のため組み立てをスキップ");
            }

            // 3. モデルの取得
            let kind = match args.model {
                ModelChoice::Small => Some(ModelKind::Small),
                ModelChoice::Xsmall => Some(ModelKind::Xsmall),
                ModelChoice::None => None,
            };
            if let Some(kind) = kind {
                let mut last_emitted = 0u64;
                let total = kind.info().size;
                nagi_datafetch::fetch_model(kind, &args.data_dir.join("models"), &mut |p| {
                    emit_gguf_progress("model_fetch", total, &mut last_emitted, &mut changed, p);
                })?;
            }

            // 4. 英語の語彙（SCOWL → words.fst）。取得済みで索引もあれば何もしない
            let mut last = 0u64;
            changed |= nagi_datafetch::install_english(&args.data_dir.join("english"), &mut |p| {
                optional_progress("english", &mut last, p);
            })?;

            // 5. カタカナ語の原語データ（JMdict → loanword.fst）。任意のデータなので、失敗しても
            // 辞書とモデルの導入は成功として扱い、警告だけ出す（原語候補が出ないだけで変換は動く）
            let mut last = 0u64;
            match nagi_datafetch::install_loanword(&args.data_dir.join("loanword"), &mut |p| {
                optional_progress("loanword", &mut last, p);
            }) {
                Ok(c) => changed |= c,
                Err(message) => {
                    crate::elog!("imserver: 警告: 原語データを入れられませんでした: {message}");
                    emit(json!({"stage": "warning", "message": message}));
                }
            }
            Ok::<bool, String>(changed)
        })();

        match result {
            Ok(changed) => {
                // changed: 取得・組み立てを 1 つでも行ったか（false ならすべて取得済みだった）
                emit(json!({"stage": "done", "changed": changed}));
                Ok(())
            }
            Err(message) => {
                emit(json!({"stage": "error", "message": message}));
                Err(message)
            }
        }
    }

    pub(super) fn run_style(args: &StyleInstallArgs) -> Result<(), String> {
        let preset = match args.preset {
            StylePresetChoice::Standard => StyleModelPreset::Standard,
            StylePresetChoice::Light => StyleModelPreset::Light,
        };
        let total = preset.info().size;
        let mut changed = false;
        let mut last_emitted = 0u64;
        let result =
            nagi_datafetch::fetch_style_model(preset, &args.data_dir.join("models"), &mut |p| {
                emit_gguf_progress(
                    "style_model_fetch",
                    total,
                    &mut last_emitted,
                    &mut changed,
                    p,
                );
            });
        match result {
            Ok(()) => {
                emit(json!({"stage": "done", "changed": changed}));
                Ok(())
            }
            Err(message) => {
                emit(json!({"stage": "error", "message": message}));
                Err(message)
            }
        }
    }
}

/// 取得・組み立てを実行する。進捗 JSON は標準出力、失敗時は `error` を出して `Err`
#[cfg(feature = "data-install")]
pub fn run(args: &InstallArgs) -> Result<(), String> {
    runner::run(args)
}

/// スタイル変換モデルを取得する。進捗 JSON は標準出力、失敗時は `error` を出して `Err`
#[cfg(feature = "data-install")]
pub fn run_style(args: &StyleInstallArgs) -> Result<(), String> {
    runner::run_style(args)
}

/// feature `data-install` が無効なビルドでは常にエラー
#[cfg(not(feature = "data-install"))]
pub fn run(_args: &InstallArgs) -> Result<(), String> {
    Err("このビルドは --install-data に対応していません（feature data-install が無効）".to_string())
}

/// feature `data-install` が無効なビルドでは常にエラー
#[cfg(not(feature = "data-install"))]
pub fn run_style(_args: &StyleInstallArgs) -> Result<(), String> {
    Err(
        "このビルドは --install-style-model に対応していません（feature data-install が無効）"
            .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str], env: Option<&str>) -> Result<Option<InstallArgs>, String> {
        parse_install_args_with_env(args.iter().map(|s| s.to_string()), env.map(PathBuf::from))
    }

    #[test]
    fn without_flag_is_none() {
        assert_eq!(parse(&["--data-dir", "d", "--no-llm"], None), Ok(None));
    }

    #[test]
    fn defaults_to_small() {
        let a = parse(&["--install-data", "--data-dir", "/x"], None)
            .unwrap()
            .unwrap();
        assert_eq!(a.data_dir, PathBuf::from("/x"));
        assert_eq!(a.model, ModelChoice::Small);
    }

    #[test]
    fn model_choices() {
        for (v, m) in [
            ("small", ModelChoice::Small),
            ("xsmall", ModelChoice::Xsmall),
            ("none", ModelChoice::None),
        ] {
            let a = parse(&["--model", v, "--install-data", "--data-dir", "d"], None)
                .unwrap()
                .unwrap();
            assert_eq!(a.model, m);
        }
        assert!(
            parse(
                &["--install-data", "--data-dir", "d", "--model", "big"],
                None
            )
            .is_err()
        );
        assert!(parse(&["--install-data", "--data-dir", "d", "--model"], None).is_err());
    }

    #[test]
    fn data_dir_falls_back_to_env() {
        let a = parse(&["--install-data"], Some("/env")).unwrap().unwrap();
        assert_eq!(a.data_dir, PathBuf::from("/env"));
        // 引数が優先
        let a = parse(&["--install-data", "--data-dir", "/arg"], Some("/env"))
            .unwrap()
            .unwrap();
        assert_eq!(a.data_dir, PathBuf::from("/arg"));
        assert!(parse(&["--install-data"], None).is_err());
    }

    #[test]
    fn rejects_unrelated_args() {
        assert!(parse(&["--install-data", "--data-dir", "d", "--no-llm"], None).is_err());
        assert!(
            parse(
                &["--install-data", "--data-dir", "d", "--install-style-model"],
                None
            )
            .is_err()
        );
    }

    fn parse_style(args: &[&str], env: Option<&str>) -> Result<Option<StyleInstallArgs>, String> {
        parse_style_install_args_with_env(
            args.iter().map(|s| s.to_string()),
            env.map(PathBuf::from),
        )
    }

    #[test]
    fn style_without_flag_is_none() {
        assert_eq!(parse_style(&["--data-dir", "d"], None), Ok(None));
    }

    #[test]
    fn style_defaults_to_standard_and_parses_presets() {
        let a = parse_style(&["--install-style-model", "--data-dir", "/x"], None)
            .unwrap()
            .unwrap();
        assert_eq!(a.data_dir, PathBuf::from("/x"));
        assert_eq!(a.preset, StylePresetChoice::Standard);

        for (v, preset) in [
            ("standard", StylePresetChoice::Standard),
            ("light", StylePresetChoice::Light),
        ] {
            let a = parse_style(&["--preset", v, "--install-style-model"], Some("/env"))
                .unwrap()
                .unwrap();
            assert_eq!(a.data_dir, PathBuf::from("/env"));
            assert_eq!(a.preset, preset);
        }
        assert!(
            parse_style(
                &[
                    "--install-style-model",
                    "--data-dir",
                    "d",
                    "--preset",
                    "huge"
                ],
                None
            )
            .is_err()
        );
        assert!(
            parse_style(
                &["--install-style-model", "--data-dir", "d", "--preset"],
                None
            )
            .is_err()
        );
        assert!(parse_style(&["--install-style-model"], None).is_err());
        assert!(
            parse_style(
                &[
                    "--install-style-model",
                    "--data-dir",
                    "d",
                    "--model",
                    "small"
                ],
                None
            )
            .is_err()
        );
    }
}
