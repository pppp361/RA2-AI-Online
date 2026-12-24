//! Windows desktop entry for a local Harness installation. The native process
//! owns the game window. Its hidden helper owns only the room and chat bridge.

use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

#[derive(Deserialize)]
#[serde(untagged)]
enum Greeting {
    Ready {
        human: PathBuf,
        lobby: PathBuf,
        retail: PathBuf,
        transcript: PathBuf,
    },
    Refused {
        error: String,
    },
}

struct Lobby(Child);

impl Drop for Lobby {
    fn drop(&mut self) {
        // The helper sees EOF even if Windows tears down the game unexpectedly.
        drop(self.0.stdin.take());
        let _ = self.0.wait();
    }
}

/// Run once, before the worker pool. Only a double-click on an installed copy
/// opts in. CLI invocations, in particular --harness-peer, keep their own paths.
pub fn open_desktop_lobby() -> Result<Option<impl Drop>> {
    if env::args_os().len() != 1 {
        return Ok(None);
    }
    let exe = env::current_exe()?;
    let root = exe.parent().context("找不到游戏目录")?;
    if exe.file_stem() != Some(std::ffi::OsStr::new("RA2 AI Online"))
        && !root.join("runtime/harness/launcher.py").is_file()
    {
        return Ok(None);
    }
    start(root).map(Some).inspect_err(|error| {
        crate::app::system_dialog::enable_fatal_messages();
        crate::app::system_dialog::report_startup_failure(error);
    })
}

fn start(root: &Path) -> Result<Lobby> {
    // Use only the shipped interpreter, independent of PATH and the current directory.
    let python = root.join("runtime/python/python.exe");
    let script = root.join("runtime/harness/launcher.py");
    ensure!(
        script.is_file() && python.is_file(),
        "未找到内置运行环境。请先完整解压游戏，保留 EXE 旁的 runtime 文件夹。"
    );
    let data = PathBuf::from(env::var_os("LOCALAPPDATA").context("找不到本地应用数据目录")?)
        .join("RA2AI/1.0");
    fs::create_dir_all(&data)?;
    let log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(data.join("desktop.log"))?;
    let mut child = Lobby(
        Command::new(&python)
            .args(["-E", "-s", "-B", "-X", "utf8"])
            .arg(script)
            .arg("--desktop-lobby")
            .current_dir(root)
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(log)
            .spawn()
            .with_context(|| format!("无法启动大厅，请检查 {}", python.display()))?,
    );
    let pipe = child.0.stdout.take().context("无法连接本地大厅")?;
    let mut line = String::new();
    BufReader::new(pipe).take(64 * 1024).read_line(&mut line)?;
    let greeting: Greeting = serde_json::from_str(&line).with_context(|| {
        format!(
            "大厅未能启动，请检查 {}",
            data.join("desktop.log").display()
        )
    })?;
    match greeting {
        Greeting::Refused { error } => bail!("无法打开本地大厅。{error}"),
        Greeting::Ready {
            human,
            lobby,
            retail,
            transcript,
        } => {
            env::set_current_dir(&human)
                .with_context(|| format!("无法进入玩家目录 {}", human.display()))?;
            // SAFETY: this Windows-only setup runs before the worker pool or
            // event loop. The Python helper runs in a separate process.
            unsafe {
                for (key, _) in env::vars_os() {
                    if key
                        .to_string_lossy()
                        .to_ascii_uppercase()
                        .starts_with("VERA20K_")
                    {
                        env::remove_var(key);
                    }
                }
                env::remove_var("RA2_QUICKPLAY");
                env::set_var("RA2_DIR", retail);
                env::set_var("VERA20K_HARNESS_LOBBY", lobby);
                env::set_var("VERA20K_HARNESS_TRANSCRIPT", transcript);
            }
            Ok(child)
        }
    }
}
