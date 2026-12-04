//! `nagi-eval`: Mozc の評価データ（`evaluation.tsv`）での変換精度・レイテンシの計測。
//!
//! `cargo xtask fetch-dict` で `data/dict/mozc/evaluation.tsv` を取得しておく。使い方:
//!
//! ```text
//! cargo run --release -p nagi-server --features llama --bin nagi-eval -- \
//!     --data-dir ../data [--no-llm] [--limit N] [--verbose] [--repeat N]
//! ```
//!
//! `--repeat N`（既定 1）: 同じ条件（同じ backend・同じモデル）で N 回繰り返し評価し、
//! 各回の TOTAL 精度・レイテンシのばらつき（平均・標準偏差・最小・最大）を末尾に出す。
//! LLM 併用時は `sync_budget_ms` による打ち切りタイミングがマシン負荷に依存するため、
//! 同じ入力でも回ごとに結果が変わりうる（H-17 の限界点「1 条件 1 回の測定」の解消）。
//!
//! 評価する行（Mozc の `status` 列は使わず、全行を Nagi の変換結果で判定する）:
//! - `Conversion Expected`: 全文の最良変換が期待値と完全一致
//! - `Conversion Expected N`: 読み全体を 1 文節としたときの候補の上位 N 件に期待値がある
//! - `Conversion Match` / `Conversion Not Match`: 全文の最良変換が期待文字列を含む / 含まない
//!
//! `Prediction` / `Suggestion` は対象外（予測変換は Phase 2）。

use nagi_engine::ConversionBackend;
use nagi_server::{ServerOptions, build};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

struct Case {
    reading: String,
    command: String,
    argument: String,
}

fn main() {
    let mut options = ServerOptions::default();
    let mut limit = usize::MAX;
    let mut verbose = false;
    let mut repeat: usize = 1;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--data-dir" => options.data_dir = args.next().map(PathBuf::from),
            "--no-llm" => options.use_llm = false,
            "--user-dir" => options.user_dir = args.next().map(PathBuf::from),
            "--sync-budget-ms" => {
                options.sync_budget_ms = args.next().and_then(|v| v.parse().ok());
            }
            "--limit" => {
                limit = args
                    .next()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(usize::MAX)
            }
            "--repeat" => repeat = args.next().and_then(|v| v.parse().ok()).unwrap_or(1).max(1),
            "--verbose" => verbose = true,
            other => {
                eprintln!("不明な引数: {other}");
                std::process::exit(2);
            }
        }
    }
    let Some(dir) = options.data_dir.clone() else {
        eprintln!("--data-dir が必要です");
        std::process::exit(2);
    };
    let tsv = dir.join("dict/mozc/evaluation.tsv");
    let text = std::fs::read_to_string(&tsv).unwrap_or_else(|e| {
        panic!(
            "{} を読めません（cargo xtask fetch-dict）: {e}",
            tsv.display()
        )
    });
    let cases: Vec<Case> = text
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            (c.len() >= 5 && c[3].starts_with("Conversion")).then(|| Case {
                reading: c[1].to_string(),
                command: c[3].to_string(),
                argument: c[4].to_string(),
            })
        })
        .take(limit)
        .collect();

    let built = build(&options);
    for note in &built.notes {
        eprintln!("{note}");
    }
    let backend = built.pipeline.clone();
    eprintln!(
        "backend={} profile={}",
        backend.name(),
        built.runtime.profile().as_str()
    );

    struct PassResult {
        total_pct: f64,
        p50_ms: f64,
        p95_ms: f64,
        sync_timeout_pct: Option<f64>,
    }

    let run_pass = |verbose: bool| -> PassResult {
        let (attempts_before, timeouts_before) = backend.sync_timeout_stats();
        let mut stats: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        let mut latencies_ms: Vec<f64> = Vec::new();
        for case in &cases {
            let started = Instant::now();
            let segments = backend.convert_sentence(&case.reading, "");
            latencies_ms.push(started.elapsed().as_secs_f64() * 1000.0);
            let top: String = segments.iter().map(|s| s.surface.as_str()).collect();
            let (passed, detail) = match case.command.as_str() {
                "Conversion Expected" => (top == case.argument, format!("top={top}")),
                "Conversion Match" => (top.contains(&case.argument), format!("top={top}")),
                "Conversion Not Match" => (!top.contains(&case.argument), format!("top={top}")),
                c if c.starts_with("Conversion Expected ") => {
                    let n: usize = c["Conversion Expected ".len()..].parse().unwrap_or(1);
                    let candidates = backend.segment_candidates(&case.reading, "", 1000);
                    let rank = candidates.iter().position(|c| c.surface == case.argument);
                    (
                        rank.is_some_and(|r| r < n),
                        format!(
                            "rank={rank:?} top3={:?}",
                            candidates
                                .iter()
                                .take(3)
                                .map(|c| &c.surface)
                                .collect::<Vec<_>>()
                        ),
                    )
                }
                _ => continue,
            };
            let key = if case.command.starts_with("Conversion Expected ") {
                "Conversion Expected N".to_string()
            } else {
                case.command.clone()
            };
            let entry = stats.entry(key).or_default();
            entry.1 += 1;
            entry.0 += usize::from(passed);
            if verbose && !passed {
                println!(
                    "NG [{}] {} -> want {:?}; {detail}",
                    case.command, case.reading, case.argument
                );
            }
        }

        let (mut ok, mut total) = (0, 0);
        for (command, (passed, count)) in &stats {
            println!(
                "{command:<24} {passed:>4} / {count:<4} ({:.1}%)",
                100.0 * *passed as f64 / *count as f64
            );
            ok += passed;
            total += count;
        }
        let total_pct = 100.0 * ok as f64 / total.max(1) as f64;
        println!("{:<24} {ok:>4} / {total:<4} ({total_pct:.1}%)", "TOTAL");
        latencies_ms.sort_by(f64::total_cmp);
        let pct = |p: f64| latencies_ms[((latencies_ms.len() - 1) as f64 * p) as usize];
        let (p50_ms, p95_ms) = (pct(0.5), pct(0.95));
        println!(
            "convert_sentence latency: p50={:.1}ms p95={:.1}ms max={:.1}ms (n={})",
            p50_ms,
            p95_ms,
            latencies_ms.last().copied().unwrap_or(0.0),
            latencies_ms.len()
        );
        let (attempts_after, timeouts_after) = backend.sync_timeout_stats();
        let (attempts, timeouts) = (
            attempts_after - attempts_before,
            timeouts_after - timeouts_before,
        );
        let sync_timeout_pct = (attempts > 0).then(|| 100.0 * timeouts as f64 / attempts as f64);
        if let Some(pct) = sync_timeout_pct {
            println!("sync_budget_ms 打ち切り: {timeouts} / {attempts} ({pct:.1}%)");
        }
        PassResult {
            total_pct,
            p50_ms,
            p95_ms,
            sync_timeout_pct,
        }
    };

    let mut passes = Vec::with_capacity(repeat);
    for i in 0..repeat {
        if repeat > 1 {
            println!("--- repeat {}/{repeat} ---", i + 1);
        }
        passes.push(run_pass(verbose && i == 0));
    }

    if repeat > 1 {
        let mean = |xs: &[f64]| xs.iter().sum::<f64>() / xs.len() as f64;
        let stddev = |xs: &[f64], m: f64| {
            (xs.iter().map(|x| (x - m).powi(2)).sum::<f64>() / xs.len() as f64).sqrt()
        };
        let totals: Vec<f64> = passes.iter().map(|p| p.total_pct).collect();
        let p50s: Vec<f64> = passes.iter().map(|p| p.p50_ms).collect();
        let p95s: Vec<f64> = passes.iter().map(|p| p.p95_ms).collect();
        let total_mean = mean(&totals);
        let p50_mean = mean(&p50s);
        let p95_mean = mean(&p95s);
        println!("=== {repeat} 回のばらつき ===");
        println!(
            "TOTAL%:          mean={:.2} stddev={:.2} min={:.2} max={:.2}",
            total_mean,
            stddev(&totals, total_mean),
            totals.iter().copied().fold(f64::INFINITY, f64::min),
            totals.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        );
        println!(
            "p50 latency(ms): mean={:.2} stddev={:.2} min={:.2} max={:.2}",
            p50_mean,
            stddev(&p50s, p50_mean),
            p50s.iter().copied().fold(f64::INFINITY, f64::min),
            p50s.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        );
        println!(
            "p95 latency(ms): mean={:.2} stddev={:.2} min={:.2} max={:.2}",
            p95_mean,
            stddev(&p95s, p95_mean),
            p95s.iter().copied().fold(f64::INFINITY, f64::min),
            p95s.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        );
        let timeout_pcts: Vec<f64> = passes.iter().filter_map(|p| p.sync_timeout_pct).collect();
        if !timeout_pcts.is_empty() {
            let timeout_mean = mean(&timeout_pcts);
            println!(
                "sync timeout%:   mean={:.2} stddev={:.2} min={:.2} max={:.2}",
                timeout_mean,
                stddev(&timeout_pcts, timeout_mean),
                timeout_pcts.iter().copied().fold(f64::INFINITY, f64::min),
                timeout_pcts
                    .iter()
                    .copied()
                    .fold(f64::NEG_INFINITY, f64::max)
            );
        }
    }
}
