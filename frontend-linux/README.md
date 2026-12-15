# Nagi for Linux（Fcitx5）

Nagi の Linux フロントエンド。コアエンジン（`imserver`）はそのまま使い、OS 側は次の 2 層だけを持つ。

```
Fcitx5 ── fcitx5-nagi (C++ アドオン, nagi.so)
              │  改行区切り JSON（UNIX ソケットペア）
          nagi-linux-bridge (Rust, 共通基盤 nagi-linux)
              │  JSON-RPC 2.0（stdin/stdout）
          imserver (core/server)
```

- `nagi-linux/` … Fcitx5 / 将来の IBus で共用する Rust 基盤。XKB キー正規化、JSON-RPC、`imserver` の指数バックオフ再起動と `restore_session`、`revision` による古い通知の破棄、プリエディット（UTF-8 位置・注目文節）と候補ページの整形。`nagi-linux-bridge` バイナリを含む。
- `fcitx5-nagi/` … Fcitx5 の `InputMethodEngineV2` アドオン。ロジックは持たず、キー・コンテキストを渡して描画差分を InputContext に反映するだけ。外部の JSON ライブラリは使わない。

## 依存パッケージ

Rust 1.89（`frontend-linux/rust-toolchain.toml` で固定）、CMake 3.16+、C++ コンパイラ、Fcitx5 の開発ファイル。

| ディストロ | コマンド |
| --- | --- |
| Ubuntu / Debian | `sudo apt install cmake g++ pkg-config libfcitx5core-dev libfcitx5utils-dev extra-cmake-modules` |
| Arch | `sudo pacman -S cmake gcc pkgconf fcitx5 extra-cmake-modules` |
| Fedora | `sudo dnf install cmake gcc-c++ pkgconf-pkg-config fcitx5-devel extra-cmake-modules` |

## ビルドとインストール

```sh
# 1. ブリッジ（Rust）
cd frontend-linux
cargo build --release -p nagi-linux
install -Dm755 target/release/nagi-linux-bridge ~/.local/bin/nagi-linux-bridge

# 2. アドオン（C++）。Fcitx5 の標準の場所（/usr/lib/fcitx5 など）に入れるので root が要る
cd fcitx5-nagi
cmake -B build -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr
cmake --build build
ctest --test-dir build            # JSON ヘルパーの単体テスト
sudo cmake --install build
```

Fcitx5 のヘッダが C++20 を要求する版では既定のまま（`CMAKE_CXX_STANDARD=20`）、古い版では `-DCMAKE_CXX_STANDARD=17` を付ける。

## imserver と辞書

`imserver` はリポジトリルートの `core/` でビルドし、辞書とモデルを取得する。

```sh
cd core
cargo xtask fetch-dict && cargo xtask build-dict      # data/dict/nagi-dict.bin
cargo xtask fetch-model                               # data/models/（LLM 変換。省略可）
cargo build --release -p nagi-server --features llama --bin imserver   # LLM 無しなら --features を外す
install -Dm755 target/release/imserver ~/.local/bin/nagi-imserver
mkdir -p ~/.local/share/nagi && cp -r ../data/* ~/.local/share/nagi/
```

ブリッジは次の順で実行ファイルを探す。

| 対象 | 探索順 |
| --- | --- |
| `imserver` | `NAGI_IMSERVER` → `~/.local/bin/nagi-imserver` → `/usr/local/bin/nagi-imserver` → `PATH` 上の `imserver` |
| `nagi-linux-bridge`（アドオンが起動） | `NAGI_BRIDGE` → `~/.local/bin/nagi-linux-bridge` → `/usr/local/bin/nagi-linux-bridge` → `PATH` |

`NAGI_DATA_DIR` / `NAGI_USER_DIR` を設定すると、それぞれ `imserver` の `--data-dir` / `--user-dir` に渡す。`NAGI_DATA_DIR` が未設定のときは `$XDG_DATA_HOME/nagi`（無ければ `~/.local/share/nagi`）があればそれを `--data-dir` にする。Fcitx5 は systemd や IM の起動経路で環境変数が引き継がれないことがあるので、`~/.config/environment.d/nagi.conf`（`KEY=value` 形式）などで設定する。

## 有効化と動作確認

1. `fcitx5 -rd`（または再ログイン）でアドオンを読み込み直す。
2. `fcitx5-configtool` →「入力メソッド」で **Nagi**（日本語）を追加する。
3. テキスト欄で Nagi に切り替え、`nihongo` と打つ。ひらがなが下線付きで出て、Space で変換候補が出れば成功。
4. 確認項目:
   - 変換中の注目文節が強調され、候補ウィンドウがページ単位で出る（候補のマウス・番号選択で確定）
   - パスワード欄では学習・周囲のテキスト取得が止まる（`secure_input`）
   - `pkill imserver` した後も、次の入力で自動的に再接続し入力中の文字列が復元される
   - スタイル変換の進行（`style_pending` / `style_error`）が入力パネルの上部に出る
5. うまくいかないとき: `fcitx5 -rd` の出力、`pgrep -a nagi-linux-bridge`、`NAGI_IMSERVER` のパスを確認する。ブリッジ単体の確認は次のとおり。

```sh
echo '{"id":1,"cmd":"key","session":"t","keysym":97}' | nagi-linux-bridge
```

## 開発

```sh
cd frontend-linux
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```

Fcitx5 アドオンのビルドとリンクは CI（`.github/workflows/linux-frontend.yml`）で検証する。

## 既知の制限

- 入力モード（ひらがな／半角英数など）の表示は未対応（`mode` はブリッジまで届くが UI に出していない）。
- 確定取消・遡及修正の削除長は UTF-16 単位で渡るため、BMP 外の文字を含む場合は Surrounding Text の対応状況に依存する。
- IBus は未対応（`nagi-linux` は共用できる構成にしてある）。
