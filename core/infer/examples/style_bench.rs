//! スタイル変換用 GGUF モデルの品質・レイテンシ比較ベンチ。
//!
//! 使い方（`core/` で実行）:
//! ```text
//! LIBCLANG_PATH=/usr/lib cargo run --release -p nagi-infer --features llama --example style_bench -- \
//!     ../data/models/sarashina2.2-0.5b-instruct-v0.1-Q4_K_M.gguf \
//!     ../data/models/qwen2.5-0.5b-instruct-q4_k_m.gguf
//! ```

#[cfg(feature = "llama")]
fn main() {
    use nagi_infer::style::{LlamaStyleBackend, render_prompt};
    use std::path::Path;
    use std::time::{Duration, Instant};

    let models: Vec<String> = std::env::args().skip(1).collect();
    if models.is_empty() {
        eprintln!("使い方: style_bench <model1.gguf> [model2.gguf ...]");
        std::process::exit(2);
    }

    let cases: &[(&str, &str, &str)] = &[
        (
            "敬語化(短文)",
            "次の文を自然な敬語（です・ます調）に書き換えてください。書き換えた文のみを出力してください。\n{text}",
            "明日の会議は3時からに変更になったよ。資料を確認しといて。",
        ),
        (
            "敬語化(依頼)",
            "次の文を丁寧なビジネス敬語に書き換えてください。書き換えた文のみを出力してください。\n{text}",
            "これ急ぎで見てほしい。今日中に返事くれると助かる。",
        ),
        (
            "カジュアル化",
            "次の文を親しい友人向けのカジュアルな表現に書き換えてください。書き換えた文のみを出力してください。\n{text}",
            "本日はお忙しい中、お時間をいただき誠にありがとうございました。",
        ),
        (
            "簡潔化",
            "次の文の意味を保ったまま簡潔な1文にまとめてください。まとめた文のみを出力してください。\n{text}",
            "今朝電車が遅延していた影響で、予定していた時間よりも15分ほど到着が遅れてしまいそうなので先に始めていてください。",
        ),
        (
            "英訳",
            "次の日本語を自然な英語に翻訳してください。翻訳結果のみを出力してください。\n{text}",
            "来週の月曜日に打ち合わせの日程を調整できますか？",
        ),
    ];

    for model_arg in &models {
        let path = Path::new(model_arg);
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(model_arg);
        println!("========================================");
        println!("MODEL: {name}");
        let backend = LlamaStyleBackend::new(128, Duration::ZERO, 0);
        let mut total_ms = 0.0f64;
        for (idx, (label, tmpl, text)) in cases.iter().enumerate() {
            let prompt = render_prompt(tmpl, text, None);
            let t0 = Instant::now();
            match backend.generate(path, &prompt, text, None) {
                Ok(out) => {
                    let ms = t0.elapsed().as_secs_f64() * 1000.0;
                    if idx > 0 {
                        total_ms += ms;
                    }
                    let note = if idx == 0 { " (cold load含む)" } else { "" };
                    println!("[{label}] {ms:.0}ms{note}");
                    println!("  IN : {text}");
                    println!("  OUT: {}", out.replace('\n', " / "));
                }
                Err(e) => {
                    println!("[{label}] ERROR: {e}");
                }
            }
        }
        let warm_n = (cases.len().saturating_sub(1)).max(1) as f64;
        println!("WARM AVG: {:.0}ms", total_ms / warm_n);
    }
}

#[cfg(not(feature = "llama"))]
fn main() {
    eprintln!("--features llama を付けて実行してください");
    std::process::exit(1);
}
