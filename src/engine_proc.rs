//! A local engine the native app starts (from the command in Settings) and stops when it closes. Its output goes to
//! `~/.config/pixelago/engine.log` (on Windows `%APPDATA%\pixelago\engine.log`), whose last lines explain an engine that ends early. Only an engine this app started
//! is ever stopped. It also ends when the app is killed or crashes, which stops nothing itself: the system sees to it (Linux, Windows), whatever
//! the command is.

use std::process::{Child, Command, Stdio};

pub struct Engine {
    child: Child,
    log: std::path::PathBuf,
    /// the file the engine writes its reason into when it stops itself (`PIXELAGO_EXIT_REASON`)
    reason: std::path::PathBuf,
    /// ends the engine once the app no longer holds it
    #[cfg(windows)]
    _job: Option<job::Job>,
}

/// What the engine is doing, as the app shows it.
pub enum State {
    Running,
    /// Ended by itself: its exit status and the log's last lines.
    Ended(String),
}

impl Engine {
    /// Starts the engine from a command line (split as a shell would).
    pub fn start(command: &str) -> Result<Engine, String> {
        let words = crate::settings::split_command(command);
        let Some((program, args)) = words.split_first() else {
            return Err("no engine command is set (Preferences)".into());
        };
        Engine::start_with(program, args, &[])
    }

    /// Starts `program` with `args`, and `env` added to its environment.
    pub fn start_with(program: &str, args: &[String], env: &[(String, String)]) -> Result<Engine, String> {
        let dir = crate::settings::dir();
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let log = dir.join("engine.log");
        let out = std::fs::File::create(&log).map_err(|e| format!("{}: {e}", log.display()))?;
        let err = out.try_clone().map_err(|e| e.to_string())?;
        // (none from an engine before: a reason there is this one's)
        let reason = dir.join("engine.reason");
        let _ = std::fs::remove_file(&reason);
        // (on Windows without a console window of its own: its output goes to the log)
        let mut c = Command::new(program);
        #[cfg(target_os = "linux")]
        end_with_app(&mut c);
        let child = crate::dirs::no_window(&mut c)
            .args(args)
            .envs(env.iter().map(|(k, v)| (k, v)))
            .env("PIXELAGO_EXIT_REASON", &reason)
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(err)
            .spawn()
            .map_err(|e| format!("cannot start {program}: {e}"))?;
        Ok(Engine {
            #[cfg(windows)]
            _job: job::Job::of(&child),
            child,
            log,
            reason,
        })
    }

    pub fn state(&mut self) -> State {
        match self.child.try_wait() {
            Ok(None) => State::Running,
            Ok(Some(status)) => State::Ended(self.why_ended(status)),
            Err(e) => State::Ended(e.to_string()),
        }
    }

    /// Why the engine stopped, in a sentence: the reason it wrote as it stopped itself (`engine.reason`), or the error its
    /// log ends with. Failing both (it crashed, or something else ended it) the log's last line is told as no more than
    /// that, for it may be of a run that went well; only the exit status when the log is empty.
    fn why_ended(&self, status: std::process::ExitStatus) -> String {
        // killed by the system: on Linux, nearly always for want of memory (RAM), and the engine had no chance to say
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt;
            if status.signal() == Some(9) {
                return "The engine was stopped by the system, most likely because the computer ran out of memory (RAM). Close other programs, or use smaller model files.".into();
            }
        }
        if let Some(why) = std::fs::read_to_string(&self.reason)
            .ok()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
        {
            return format!("The engine stopped: {why}");
        }
        let text = std::fs::read_to_string(&self.log).unwrap_or_default();
        let last = text
            .lines()
            .rev()
            .map(str::trim)
            .find(|l| !l.is_empty() && !l.contains("listening on"));
        let Some(last) = last else {
            return format!("The engine stopped ({status}) without saying why.");
        };
        let said = last.trim_start_matches("pixelago-server:").trim();
        match said.strip_prefix("error:") {
            Some(why) => format!("The engine stopped: {}", why.trim().trim_start_matches("CUDA:").trim()),
            None => format!("The engine stopped unexpectedly. The last line of its log: {said}"),
        }
    }

    pub fn log_path(&self) -> &std::path::Path {
        &self.log
    }

    /// Stops the engine (and waits for it, so its GPU memory is freed before the app exits).
    pub fn stop(&mut self) {
        if let Ok(None) = self.child.try_wait() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Has the system end the program `c` starts when the thread that starts it ends, as when the app is killed. (Engines are started on
/// the app's main thread, which lasts as long as the app.)
#[cfg(target_os = "linux")]
fn end_with_app(c: &mut Command) {
    use std::os::unix::process::CommandExt;
    let app = std::process::id() as libc::pid_t;
    // SAFETY: between fork and exec, only calls that are safe there, and nothing is allocated
    unsafe {
        c.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL as libc::c_ulong) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            // (the app ended just before: no signal comes any more)
            if libc::getppid() != app {
                return Err(std::io::Error::from_raw_os_error(libc::ESRCH));
            }
            Ok(())
        });
    }
}

/// A Windows job whose processes end when its last handle is closed, which Windows does for an app that is killed.
#[cfg(windows)]
mod job {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;

    /// JOBOBJECT_EXTENDED_LIMIT_INFORMATION, with the basic limits and the I/O counters in it
    #[repr(C)]
    #[derive(Default)]
    struct Limits {
        per_process_time: i64,
        per_job_time: i64,
        flags: u32,
        min_working_set: usize,
        max_working_set: usize,
        active_processes: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
        io: [u64; 6],
        process_memory: usize,
        job_memory: usize,
        peak_process_memory: usize,
        peak_job_memory: usize,
    }
    const EXTENDED_LIMITS: i32 = 9;
    const KILL_ON_JOB_CLOSE: u32 = 0x2000;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateJobObjectW(security: *const c_void, name: *const u16) -> *mut c_void;
        fn SetInformationJobObject(job: *mut c_void, class: i32, info: *const c_void, size: u32) -> i32;
        fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
        fn CloseHandle(h: *mut c_void) -> i32;
    }

    pub struct Job(*mut c_void);

    impl Job {
        /// A job with `child` in it; None when Windows refuses (the engine then outlives an app that is killed).
        pub fn of(child: &std::process::Child) -> Option<Job> {
            let limits = Limits {
                flags: KILL_ON_JOB_CLOSE,
                ..Limits::default()
            };
            // SAFETY: the handles are the job's own and the child's, which is held; `limits` is as large as is said
            unsafe {
                let h = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if h.is_null() {
                    return None;
                }
                let job = Job(h);
                let size = size_of::<Limits>() as u32;
                let ok = SetInformationJobObject(h, EXTENDED_LIMITS, (&raw const limits).cast(), size) != 0
                    && AssignProcessToJobObject(h, child.as_raw_handle().cast()) != 0;
                ok.then_some(job)
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: the handle is this job's, closed once
            unsafe { CloseHandle(self.0) };
        }
    }

    // (the size Windows checks it by)
    #[cfg(target_pointer_width = "64")]
    const _: () = assert!(size_of::<Limits>() == 144);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_engine_that_ends_reports_its_log() {
        let dir = std::env::temp_dir().join(format!("pixelago-test-{}", std::process::id()));
        // SAFETY: the only test that touches the environment
        unsafe { std::env::set_var(if cfg!(windows) { "APPDATA" } else { "XDG_CONFIG_HOME" }, &dir) };
        // an error it ended with is why; any other last line is told as what it is
        for (line, told) in [
            (
                "pixelago-server: error: no models here",
                "The engine stopped: no models here",
            ),
            (
                "pixelago-server: job 1: done in 84.58 s",
                "The engine stopped unexpectedly. The last line of its log: job 1: done in 84.58 s",
            ),
        ] {
            let ends = if cfg!(windows) {
                format!(r#"cmd /C "echo {line}& exit 3""#)
            } else {
                format!("sh -c 'echo {line}; exit 3'")
            };
            let mut e = Engine::start(&ends).unwrap();
            let why = loop {
                if let State::Ended(why) = e.state() {
                    break why;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            };
            assert_eq!(why, told);
        }
        // the reason the engine wrote as it stopped is said as it is, whatever its log says last
        let says = if cfg!(windows) {
            r#"cmd /C "echo the port is taken> %PIXELAGO_EXIT_REASON%& echo pixelago-server: something else& exit 1""#
        } else {
            r#"sh -c 'echo "the port is taken" > "$PIXELAGO_EXIT_REASON"; echo "pixelago-server: something else"; exit 1'"#
        };
        let mut e = Engine::start(says).unwrap();
        let why = loop {
            if let State::Ended(why) = e.state() {
                break why;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert_eq!(why, "The engine stopped: the port is taken");
        assert!(Engine::start("   ").is_err());
        assert!(
            Engine::start("/no/such/program")
                .err()
                .is_some_and(|m| m.contains("/no/such/program"))
        );
        // an engine whose app is killed ends too (for the system, the thread that started it is the app)
        #[cfg(target_os = "linux")]
        {
            let t = std::thread::spawn(|| std::mem::ManuallyDrop::new(Engine::start("sleep 60").unwrap()));
            let mut e = t.join().unwrap();
            let ended = (0..250).any(|_| {
                std::thread::sleep(std::time::Duration::from_millis(20));
                matches!(e.state(), State::Ended(_))
            });
            e.stop();
            assert!(ended, "the engine outlived its app");
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
