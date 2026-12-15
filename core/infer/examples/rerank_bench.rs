//! 再ランク用 GGUF（Laya 等）の同音異義語ベンチ。Top-1 改善率・レイテンシ（p50/p95）・
//! ピークメモリ（`/proc/self/status` の `VmHWM`）を計測して Markdown 表で出力する。
//!
//! 使い方（`core/` で実行）:
//! ```text
//! LIBCLANG_PATH=/usr/lib cargo run --release -p nagi-infer --features llama --example rerank_bench -- \
//!     <model.gguf> [--format plain|zenz|chatml] [--gpu-layers N] [--repeat N]
//! ```
//! 「元の順位」は各ケースの候補の並び順（辞書の既定順を想定。正解が先頭とは限らない）。
//! Top-1 改善率 = 再ランクで正解が 1 位になったケース数 − 元の順位で 1 位だったケース数 を全体数で割った値。

/// 同音異義語ケース: (左文脈, 読み, 正解, 候補（辞書の既定順）)
#[allow(dead_code)]
const CASES: &[(&str, &str, &str, &[&str])] = &[
    ("川にかかる", "はし", "橋", &["端", "箸", "橋"]),
    ("ご飯を食べるときに", "はし", "箸", &["橋", "端", "箸"]),
    ("道路の", "はし", "端", &["橋", "箸", "端"]),
    ("明日の", "こうえん", "公園", &["講演", "公演", "公園"]),
    (
        "有名な作家の",
        "こうえん",
        "講演",
        &["公園", "公演", "講演"],
    ),
    ("劇団の", "こうえん", "公演", &["公園", "講演", "公演"]),
    ("夏は", "あつい", "暑い", &["熱い", "厚い", "暑い"]),
    ("この本は", "あつい", "厚い", &["暑い", "熱い", "厚い"]),
    ("お茶が", "あつい", "熱い", &["暑い", "厚い", "熱い"]),
    ("電車の中で", "きく", "聞く", &["効く", "利く", "聞く"]),
    ("この薬は頭痛に", "きく", "効く", &["聞く", "利く", "効く"]),
    ("彼は顔が", "きく", "利く", &["聞く", "効く", "利く"]),
    (
        "会社に",
        "つとめる",
        "勤める",
        &["努める", "務める", "勤める"],
    ),
    (
        "議長を",
        "つとめる",
        "務める",
        &["勤める", "努める", "務める"],
    ),
    (
        "解決に",
        "つとめる",
        "努める",
        &["勤める", "務める", "努める"],
    ),
];

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

/// `/proc/self/status` の `VmHWM`（ピーク RSS。MB）。取れない環境では `None`
fn peak_rss_mb() -> Option<f64> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = s.lines().find(|l| l.starts_with("VmHWM:"))?;
    let kb: f64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024.0)
}

#[cfg(feature = "llama")]
fn main() {
    use nagi_infer::rerank::LlamaReranker;
    use nagi_infer::{CandidateReranker, RerankPromptKind, RerankRequest};
    use std::time::{Duration, Instant};

    let mut args = std::env::args().skip(1);
    let mut model: Option<String> = None;
    let mut kind = RerankPromptKind::Plain;
    let mut gpu_layers = 0u32;
    let mut repeat = 3usize;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--format" => {
                let v = args.next().unwrap_or_default();
                kind = RerankPromptKind::parse(&v).unwrap_or_else(|| {
                    eprintln!("--format は plain / zenz / chatml");
                    std::process::exit(2);
                });
            }
            "--gpu-layers" => gpu_layers = args.next().and_then(|v| v.parse().ok()).unwrap_or(0),
            "--repeat" => repeat = args.next().and_then(|v| v.parse().ok()).unwrap_or(3).max(1),
            _ => model = Some(a),
        }
    }
    let Some(model) = model else {
        eprintln!(
            "使い方: rerank_bench <model.gguf> [--format plain|zenz|chatml] [--gpu-layers N] [--repeat N]"
        );
        std::process::exit(2);
    };
    let path = std::path::Path::new(&model);
    if !path.is_file() {
        eprintln!("モデルが見つかりません: {model}");
        std::process::exit(2);
    }

    let reranker = LlamaReranker::new(path, kind, gpu_layers, Duration::ZERO);
    let rss_before = peak_rss_mb();

    let mut baseline_hits = 0usize;
    let mut reranked_hits = 0usize;
    let mut latencies_ms: Vec<f64> = Vec::new();
    let mut rows: Vec<String> = Vec::new();
    let mut load_ms = 0.0;
    for (i, (left, reading, correct, cands)) in CASES.iter().enumerate() {
        let req = RerankRequest {
            left_context: left.to_string(),
            reading: reading.to_string(),
            candidates: cands.iter().map(|s| s.to_string()).collect(),
            cancel: None,
        };
        let mut scores = Vec::new();
        for r in 0..repeat {
            let t = Instant::now();
            match reranker.score_candidates(&req) {
                Ok(s) => scores = s,
                Err(e) => {
                    eprintln!("採点に失敗しました: {e}");
                    std::process::exit(1);
                }
            }
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            if i == 0 && r == 0 {
                load_ms = ms; // 初回はモデル読み込みを含む。レイテンシの統計からは外す
            } else {
                latencies_ms.push(ms);
            }
        }
        let best = scores
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(i, _)| i)
            .unwrap_or(0);
        let base_ok = cands[0] == *correct;
        let rerank_ok = cands[best] == *correct;
        baseline_hits += usize::from(base_ok);
        reranked_hits += usize::from(rerank_ok);
        rows.push(format!(
            "| {left}〔{reading}〕 | {correct} | {} | {} | {} |",
            cands[0],
            cands[best],
            if rerank_ok { "○" } else { "×" }
        ));
    }
    latencies_ms.sort_by(f64::total_cmp);
    let n = CASES.len() as f64;
    let rss_peak = peak_rss_mb();

    println!("# 再ランクベンチ\n");
    println!("- モデル: `{model}`");
    println!(
        "- 形式: {kind:?} / gpu_layers: {gpu_layers} / ケース数: {} / 反復: {repeat}\n",
        CASES.len()
    );
    println!("| 文脈〔読み〕 | 正解 | 元の 1 位 | 再ランク 1 位 | 正解? |");
    println!("| --- | --- | --- | --- | --- |");
    for r in &rows {
        println!("{r}");
    }
    println!("\n| 指標 | 値 |");
    println!("| --- | --- |");
    println!(
        "| 元の順位 Top-1 | {baseline_hits}/{} ({:.1}%) |",
        CASES.len(),
        100.0 * baseline_hits as f64 / n
    );
    println!(
        "| 再ランク Top-1 | {reranked_hits}/{} ({:.1}%) |",
        CASES.len(),
        100.0 * reranked_hits as f64 / n
    );
    println!(
        "| Top-1 改善率 | {:+.1} pt |",
        100.0 * (reranked_hits as f64 - baseline_hits as f64) / n
    );
    println!("| 初回（モデル読み込み込み） | {load_ms:.0} ms |");
    println!(
        "| レイテンシ p50 / p95（1 要求 = 候補 3 件） | {:.1} / {:.1} ms |",
        percentile(&latencies_ms, 0.50),
        percentile(&latencies_ms, 0.95)
    );
    match (rss_before, rss_peak) {
        (Some(b), Some(p)) => {
            println!("| ピークメモリ VmHWM（読み込み前 → 後） | {b:.0} → {p:.0} MB |")
        }
        _ => println!("| ピークメモリ VmHWM | 取得できません（/proc 無し） |"),
    }
}

#[cfg(not(feature = "llama"))]
fn main() {
    let _ = (percentile(&[], 0.5), peak_rss_mb());
    eprintln!("この例は feature `llama` が必要です（--features llama）");
    std::process::exit(2);
}
