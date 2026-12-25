//! A child process that talks in lines, and never outlives its owner.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use crate::error::{Error, Result};

/// How often a process that closed its output is asked whether it ended.
const POLL: Duration = Duration::from_millis(2);
/// How long a killed process gets to disappear.
const REAP: Duration = Duration::from_secs(2);

/// What arrives while a reply is awaited.
pub enum Event {
    Line(String),
    /// The process closed its output, normally because it ended.
    Eof,
    /// The owner wants the process gone, whatever it is doing.
    Closed,
}

pub struct Process {
    child: Child,
    input: Sender<String>,
    events: Receiver<Event>,
    /// Keeps the queue open once the output ended, while the exit is awaited.
    _report: Sender<Event>,
    at_eof: bool,
}

impl Process {
    /// Starts `path`. Its output is reported to `events`, whose sending half,
    /// `report`, the caller may keep to interrupt a wait.
    pub fn spawn(
        path: &str,
        args: &[String],
        report: Sender<Event>,
        events: Receiver<Event>,
    ) -> Result<Process> {
        let mut command = Command::new(program(path));
        command.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn().map_err(spawn_error)?;
        let (stdin, stdout) = (child.stdin.take(), child.stdout.take());
        let (input, lines) = mpsc::channel();
        // From here on dropping `process` ends the child, also on an error.
        let process = Process { child, input, events, _report: report.clone(), at_eof: false };
        if let Some(stdout) = stdout {
            start_thread("engine output", move || read_lines(stdout, &report))?;
        }
        if let Some(stdin) = stdin {
            // On its own thread because a hung process stops emptying the pipe.
            start_thread("engine input", move || write_lines(stdin, &lines))?;
        }
        Ok(process)
    }

    /// Sends a line. A process that is gone shows in the next reply awaited.
    pub fn send(&self, line: &str) {
        let _ = self.input.send(format!("{line}\n"));
    }

    /// The next line, by `deadline` if there is one.
    pub fn line(&mut self, deadline: Option<Instant>) -> Result<String> {
        loop {
            let left = deadline.map(|end| end.saturating_duration_since(Instant::now()));
            if left.is_some_and(|left| left.is_zero()) {
                return Err(Error::new("TimeoutError", ""));
            }
            let wait =
                if self.at_eof { Some(left.map_or(POLL, |left| left.min(POLL))) } else { left };
            let event = match wait {
                Some(wait) => self.events.recv_timeout(wait),
                None => self.events.recv().map_err(RecvTimeoutError::from),
            };
            match event {
                Ok(Event::Line(line)) => return Ok(line),
                Ok(Event::Eof) => self.at_eof = true,
                Ok(Event::Closed) | Err(RecvTimeoutError::Disconnected) => return Err(gone()),
                Err(RecvTimeoutError::Timeout) => {}
            }
            if self.at_eof
                && let Some(code) = self.exit_code()
            {
                return Err(died(code));
            }
        }
    }

    /// Forgets what was said since the last reply, and fails if the process
    /// ended meanwhile.
    pub fn settle(&mut self) -> Result<()> {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Line(_) => {}
                Event::Eof => self.at_eof = true,
                Event::Closed => return Err(gone()),
            }
        }
        if self.at_eof && self.exit_code().is_some() { Err(gone()) } else { Ok(()) }
    }

    /// Waits for the process to end by itself. False if it did not.
    pub fn wait(&mut self, patience: Duration) -> bool {
        let start = Instant::now();
        while matches!(self.child.try_wait(), Ok(None)) {
            if start.elapsed() >= patience {
                return false;
            }
            thread::sleep(POLL);
        }
        true
    }

    fn exit_code(&mut self) -> Option<i64> {
        self.child.try_wait().ok().flatten().map(code_of)
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
            self.wait(REAP);
        }
    }
}

fn start_thread(name: &str, run: impl FnOnce() + Send + 'static) -> Result<()> {
    thread::Builder::new().name(name.into()).spawn(run)?;
    Ok(())
}

/// Lines end in `\n` or `\r\n`; one that is not UTF-8 is skipped.
fn read_lines(output: impl Read, report: &Sender<Event>) {
    let mut output = BufReader::new(output);
    let mut buffer = Vec::new();
    while output.read_until(b'\n', &mut buffer).is_ok() && buffer.pop() == Some(b'\n') {
        if buffer.last() == Some(&b'\r') {
            buffer.pop();
        }
        if let Ok(line) = std::str::from_utf8(&buffer)
            && report.send(Event::Line(line.into())).is_err()
        {
            return;
        }
        buffer.clear();
    }
    let _ = report.send(Event::Eof);
}

fn write_lines(mut input: ChildStdin, lines: &Receiver<String>) {
    for line in lines {
        if input.write_all(line.as_bytes()).and_then(|()| input.flush()).is_err() {
            return;
        }
    }
}

/// Windows looks for a bare name in the current folder before `PATH`, and the
/// standard library does not.
fn program(path: &str) -> std::path::PathBuf {
    let here = std::path::Path::new(".").join(path);
    if cfg!(windows) && !path.contains(['/', '\\', ':']) && here.is_file() {
        return here;
    }
    path.into()
}

fn gone() -> Error {
    Error::new("EngineTerminatedError", "engine event loop dead")
}

fn died(code: i64) -> Error {
    // Illegal instruction, as a signal and as a Windows status.
    let hint =
        if matches!(code, -4 | 0xc000_001d) { ", binary not compatible with cpu?" } else { "" };
    Error::new(
        "EngineTerminatedError",
        format!("engine process died unexpectedly (exit code: {code}{hint})"),
    )
}

/// The exit code; minus the signal for a process that one ended.
fn code_of(status: ExitStatus) -> i64 {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return -i64::from(signal);
        }
    }
    let code = status.code().unwrap_or(-1);
    // Windows codes are unsigned, and are looked up in that form.
    if cfg!(windows) { i64::from(code as u32) } else { i64::from(code) }
}

/// Why a program could not be started, in the words the user knows from
/// elsewhere: `[WinError 193] %1 is not a valid Win32 application`.
fn spawn_error(error: io::Error) -> Error {
    if error.kind() == io::ErrorKind::InvalidInput && error.raw_os_error().is_none() {
        return Error::value("embedded null character");
    }
    let code = error.raw_os_error().unwrap_or(2);
    let text = io::Error::from_raw_os_error(code).to_string();
    let text = text.strip_suffix(&format!(" (os error {code})")).unwrap_or(&text);
    let text = text.trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    let kind = match (cfg!(windows), code) {
        (true, 2 | 3 | 161 | 206) | (false, 2) => "FileNotFoundError",
        (true, 5 | 32 | 33) | (false, 1 | 13) => "PermissionError",
        _ => "OSError",
    };
    let label = if cfg!(windows) { "WinError" } else { "Errno" };
    Error::new(kind, format!("[{label} {code}] {text}"))
}
