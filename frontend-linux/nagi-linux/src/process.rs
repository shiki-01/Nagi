//! `imserver` 子プロセスとの通信路（`engine::Link` の実体）と、アドオン側の入力（stdin）の合流。

use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use crate::engine::{Link, Recv};

/// `imserver` の探索順: `NAGI_IMSERVER` → `~/.local/bin/nagi-imserver` →
/// `/usr/local/bin/nagi-imserver` → `PATH` 上の `imserver`（見つからなければ `imserver` のまま）
pub fn locate_imserver(
    env: &dyn Fn(&str) -> Option<String>,
    exists: &dyn Fn(&Path) -> bool,
) -> PathBuf {
    if let Some(p) = env("NAGI_IMSERVER").filter(|p| !p.is_empty()) {
        return PathBuf::from(p);
    }
    let mut candidates = Vec::new();
    if let Some(home) = env("HOME").filter(|h| !h.is_empty()) {
        candidates.push(PathBuf::from(home).join(".local/bin/nagi-imserver"));
    }
    candidates.push(PathBuf::from("/usr/local/bin/nagi-imserver"));
    if let Some(path) = env("PATH") {
        candidates.extend(
            path.split(':')
                .filter(|d| !d.is_empty())
                .map(|d| Path::new(d).join("imserver")),
        );
    }
    candidates
        .into_iter()
        .find(|p| exists(p))
        .unwrap_or_else(|| PathBuf::from("imserver"))
}

/// 子プロセスの出力、またはアドオンからの入力
enum Input {
    Server(u64, String),
    ServerClosed(u64),
    Command(String),
    CommandClosed,
}

/// `next_input` の結果
pub enum Next {
    Command(String),
    Server(String),
    ServerClosed,
    CommandClosed,
    Timeout,
}

pub struct ProcessLink {
    program: PathBuf,
    args: Vec<String>,
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    /// 世代。再起動前の子プロセスの遅れて届いた出力を捨てるための番号
    generation: u64,
    tx: Sender<Input>,
    rx: Receiver<Input>,
    /// 応答待ち中に先に届いたアドオンの入力
    pending_commands: VecDeque<Option<String>>,
}

impl ProcessLink {
    pub fn new(program: PathBuf, args: Vec<String>) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            program,
            args,
            child: None,
            stdin: None,
            generation: 0,
            tx,
            rx,
            pending_commands: VecDeque::new(),
        }
    }

    /// アドオンからの入力（stdin）を読むスレッドを起動する
    pub fn spawn_command_reader<R: io::Read + Send + 'static>(&self, reader: R) {
        let tx = self.tx.clone();
        thread::spawn(move || {
            for line in BufReader::new(reader).lines() {
                match line {
                    Ok(l) if !l.trim().is_empty() => {
                        if tx.send(Input::Command(l)).is_err() {
                            return;
                        }
                    }
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
            let _ = tx.send(Input::CommandClosed);
        });
    }

    /// 次の入力（アドオンの要求 / エンジンの行 / 切断）を待つ
    pub fn next_input(&mut self, timeout: Duration) -> Next {
        if let Some(c) = self.pending_commands.pop_front() {
            return c.map_or(Next::CommandClosed, Next::Command);
        }
        match self.rx.recv_timeout(timeout) {
            Ok(Input::Command(l)) => Next::Command(l),
            Ok(Input::CommandClosed) => Next::CommandClosed,
            Ok(Input::Server(g, l)) if g == self.generation => Next::Server(l),
            Ok(Input::ServerClosed(g)) if g == self.generation => Next::ServerClosed,
            Ok(_) => Next::Timeout, // 古い世代の出力
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => Next::Timeout,
        }
    }
}

impl Link for ProcessLink {
    fn spawn(&mut self) -> io::Result<()> {
        self.kill();
        let mut child = Command::new(&self.program)
            .args(&self.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("imserver の stdout を取得できません"))?;
        self.stdin = child.stdin.take();
        self.child = Some(child);
        self.generation += 1;
        let (g, tx) = (self.generation, self.tx.clone());
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                match line {
                    Ok(l) => {
                        if tx.send(Input::Server(g, l)).is_err() {
                            return;
                        }
                    }
                    Err(_) => break,
                }
            }
            let _ = tx.send(Input::ServerClosed(g));
        });
        Ok(())
    }

    fn kill(&mut self) {
        self.stdin = None;
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        self.generation += 1;
    }

    fn send(&mut self, line: &str) -> io::Result<()> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| io::Error::from(io::ErrorKind::BrokenPipe))?;
        stdin.write_all(line.as_bytes())?;
        stdin.write_all(b"\n")?;
        stdin.flush()
    }

    /// エンジンの行だけを返す。待っている間に届いたアドオンの入力は保留する
    fn recv(&mut self, timeout: Duration) -> Recv {
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(remaining) {
                Ok(Input::Server(g, l)) if g == self.generation => return Recv::Line(l),
                Ok(Input::ServerClosed(g)) if g == self.generation => return Recv::Closed,
                Ok(Input::Command(l)) => self.pending_commands.push_back(Some(l)),
                Ok(Input::CommandClosed) => self.pending_commands.push_back(None),
                Ok(_) => {}
                Err(_) => return Recv::Timeout,
            }
        }
    }

    fn now(&self) -> Instant {
        Instant::now()
    }
}

impl Drop for ProcessLink {
    fn drop(&mut self) {
        self.kill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let m: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect();
        move |k| m.get(k).cloned()
    }

    #[test]
    fn env_override_wins_even_if_missing() {
        let env = env_of(&[("NAGI_IMSERVER", "/opt/x/imserver"), ("HOME", "/h")]);
        assert_eq!(
            locate_imserver(&env, &|_| true),
            PathBuf::from("/opt/x/imserver")
        );
    }

    #[test]
    fn search_order_home_then_usr_local_then_path() {
        let env = env_of(&[("HOME", "/h"), ("PATH", "/a:/b")]);
        let all = |p: &Path| {
            [
                "/h/.local/bin/nagi-imserver",
                "/usr/local/bin/nagi-imserver",
                "/b/imserver",
            ]
            .contains(&p.to_str().unwrap())
        };
        assert_eq!(
            locate_imserver(&env, &all),
            PathBuf::from("/h/.local/bin/nagi-imserver")
        );
        let no_home = |p: &Path| p.to_str().unwrap() != "/h/.local/bin/nagi-imserver" && all(p);
        assert_eq!(
            locate_imserver(&env, &no_home),
            PathBuf::from("/usr/local/bin/nagi-imserver")
        );
        let only_path = |p: &Path| p.to_str() == Some("/b/imserver");
        assert_eq!(
            locate_imserver(&env, &only_path),
            PathBuf::from("/b/imserver")
        );
    }

    #[test]
    fn falls_back_to_bare_name() {
        let env = env_of(&[("PATH", "/a")]);
        assert_eq!(locate_imserver(&env, &|_| false), PathBuf::from("imserver"));
    }

    #[test]
    fn spawn_failure_is_reported() {
        let mut l = ProcessLink::new(PathBuf::from("/nonexistent/imserver"), vec![]);
        assert!(l.spawn().is_err());
    }
}
