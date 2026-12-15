//! `nagi-linux-bridge`: C++ アドオン（Fcitx5）と `imserver` の間に立つ stdio ブリッジ。
//!
//! stdin から改行区切りの要求（`wire::Request`）を読み、stdout へ `wire::Event` を書く。
//! 環境変数: `NAGI_IMSERVER`（imserver のパス）、`NAGI_DATA_DIR`（`--data-dir`。未設定なら
//! `$XDG_DATA_HOME/nagi` か `~/.local/share/nagi` が存在するときそれを使う）、
//! `NAGI_USER_DIR`（`--user-dir`）。

#![forbid(unsafe_code)]

use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Duration;

use nagi_linux::engine::Engine;
use nagi_linux::process::{Next, ProcessLink, locate_imserver};
use nagi_linux::wire::{Command, Request};

fn main() {
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let program = locate_imserver(&env, &|p| p.is_file());
    let default_data = env("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| env("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .map(|d| d.join("nagi"))
        .filter(|d| d.is_dir())
        .map(|d| d.to_string_lossy().into_owned());
    let mut args = Vec::new();
    for (value, flag) in [
        (env("NAGI_DATA_DIR").or(default_data), "--data-dir"),
        (env("NAGI_USER_DIR"), "--user-dir"),
    ] {
        if let Some(v) = value {
            args.push(flag.to_string());
            args.push(v);
        }
    }
    let link = ProcessLink::new(program, args);
    link.spawn_command_reader(io::stdin());
    let mut engine = Engine::new(link);
    let mut stdout = io::stdout().lock();

    loop {
        let next = engine.link_mut().next_input(Duration::from_millis(200));
        match next {
            Next::Command(line) => match serde_json::from_str::<Request>(&line) {
                Ok(req) => {
                    let shutdown = matches!(req.cmd, Command::Shutdown);
                    engine.handle(req);
                    if shutdown {
                        break;
                    }
                }
                Err(e) => eprintln!("nagi-linux-bridge: 不正な要求を無視しました: {e}"),
            },
            Next::Server(line) => engine.on_server_line(&line),
            Next::ServerClosed => engine.on_server_closed(),
            Next::CommandClosed => {
                engine.handle(Request {
                    id: 0,
                    cmd: Command::Shutdown,
                });
                break;
            }
            Next::Timeout => engine.tick(),
        }
        let mut broken = false;
        for ev in engine.drain() {
            let Ok(s) = serde_json::to_string(&ev) else {
                continue;
            };
            if writeln!(stdout, "{s}")
                .and_then(|()| stdout.flush())
                .is_err()
            {
                broken = true;
            }
        }
        if broken {
            break;
        }
    }
}
