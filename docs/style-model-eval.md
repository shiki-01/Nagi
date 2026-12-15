# スタイル変換用 GGUF モデル選定・実測評価（Phase 4）

- 実施日: 2026-12-15
- 測定環境: Linux x86_64 WSL、CPU 推論（`gpu_layers = 0`）、`release` ビルド、`core/infer/examples/style_bench.rs`（`LlamaStyleBackend`、貪欲デコード、`max_tokens = 128`）
- 選定基準（`CLAUDE.md` 準拠）: **無料・再配布制約が小さいライセンス（Apache 2.0 / MIT） → 指示追従・出力形式の安定性 → 日本語品質 → 速度（目標 `< 1.5s`）・サイズ**

## 1. 候補モデル一覧

| モデル | 配布元 | ライセンス | 量子化ファイル | サイズ | SHA-256 |
| --- | --- | --- | --- | --- | --- |
| **Qwen2.5-1.5B-Instruct** | `Qwen/Qwen2.5-1.5B-Instruct-GGUF`（公式） | Apache-2.0 | `qwen2.5-1.5b-instruct-q4_k_m.gguf` | 1.04 GiB (1,117 MB) | `6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e` |
| **Qwen2.5-0.5B-Instruct** | `Qwen/Qwen2.5-0.5B-Instruct-GGUF`（公式） | Apache-2.0 | `qwen2.5-0.5b-instruct-q4_k_m.gguf` | 468.6 MiB (491 MB) | `74a4da8c9fdbcd15bd1f6d01d621410d31c6fc00986f5eb687824e7b93d7a9db` |
| **Sarashina2.2-0.5B-Instruct** | `mmnga/sarashina2.2-0.5b-instruct-v0.1-gguf` | MIT | `sarashina2.2-0.5b-instruct-v0.1-Q4_K_M.gguf` | 503.7 MiB (528 MB) | `bb03044eff8f15f6517c568312ee4b6b84945e3bd177e81beb4e2d4baa83cdff` |
| **Sarashina2.2-1B-Instruct** | `mmnga/sarashina2.2-1b-instruct-v0.1-gguf` | MIT | `sarashina2.2-1b-instruct-v0.1-Q4_K_M.gguf` | 888.0 MiB (931 MB) | `750b883784931cb65c8cf4ce105e78629a906e10ba6dc6eccc5c96999221d0c2` |

※ Gemma 3 系は独自利用規約（Gemma Terms of Use）のため、Apache-2.0 / MIT 候補を優先し対象外とした。

## 2. 実測結果（5 タスク: 敬語化(短文) / 敬語化(依頼) / カジュアル化 / 簡潔化 / 英訳）

| モデル | 初回（cold load 込） | Warm 平均（4 件） | 出力形式遵守（「文のみ出力」） | 所見 |
| --- | ---: | ---: | :---: | --- |
| **Qwen2.5-1.5B-Instruct** | 3,483 ms | **984 ms** | **5 / 5** | 目標 `< 1.5s` 以内。余計な前置き・解説混入ゼロ。敬語化（依頼）・短文敬語・英訳が安定 |
| **Qwen2.5-0.5B-Instruct** | 1,208 ms | **424 ms** | **5 / 5** | 非常に高速・省メモリで形式遵守も 5/5。ただし敬語化（依頼）で砕けた語尾が残ることがある |
| **Sarashina2.2-0.5B-Instruct** | 1,185 ms | **470 ms** | 2 / 5 | 短文敬語の日本語は自然だが、英訳の前置き混入（`Sure, I can help...`）・不要な追記や括弧が混ざる |
| **Sarashina2.2-1B-Instruct** | 2,645 ms | 1,736 ms | 0 / 5 | 目標 `< 1.5s` 超過。解説文・箇条書き・英語混入（`attribution` 等）が発生し IME 用途に不適 |

### 代表出力の比較（敬語化・依頼）
- 入力: `これ急ぎで見てほしい。今日中に返事くれると助かる。`
- **Qwen2.5-1.5B-Instruct**（1,080 ms）: `この件は急いでおり、お手数をおかけしますが、今日中に返事をお願いいたします。`
- **Qwen2.5-0.5B-Instruct**（409 ms）: `これ急いで見てほしい。今日中に返事してくれれば助かる。`
- **Sarashina2.2-0.5B-Instruct**（326 ms）: `これ急ぎで見られますか？今日中に返事いただけると助かります。`
- **Sarashina2.2-1B-Instruct**（1,019 ms）: `与えられた文章を丁寧なビジネス敬語に書き換てみましょう。 / / いただいた資料を確認いたしました。本日中に回答いただけると助かります。何卒よろしくお願いいたします。`

## 3. 選定結論

1. **デスクトップ標準推奨**: **`Qwen2.5-1.5B-Instruct`（`qwen2.5-1.5b-instruct-q4_k_m.gguf`、Apache-2.0）**
   - IME のスタイル変換は出力をそのまま `Styled` セグメントとして本文へ置換するため、**前置きや解説を混ぜない指示追従の安定性（5/5）**が最重要。
   - 公式配布（Apache-2.0）・CPU のみでも Warm 984 ms（目標 `< 1.5s` クリア、Metal/GPU オフロードでさらに高速化可能）・使用後 `unload_after_sec` で解放するため常駐アイドルメモリへの影響なし。
2. **軽量・省メモリ推奨**: **`Qwen2.5-0.5B-Instruct`（`qwen2.5-0.5b-instruct-q4_k_m.gguf`、Apache-2.0）**
   - 491 MB・Warm 424 ms・形式遵守 5/5。メモリに制約のある環境や低スペック機向け。
3. **今後の課題**:
   - プロンプトチューニング（カジュアル化・簡潔化の few-shot 例追加）による品質向上
   - Apple Silicon（Metal）実機での GPU オフロード時のレイテンシ実測
