//! A local engine the native app starts (from the command in Settings) and stops when it closes. Its output goes to
//! `~/.config/pixelago/engine.log` (on Windows `%APPDATA%\pixelago\engine.log`), whose last lines explain an engine that ends early. Only an engine this app started
//! is ever stopped.

use std::process::{Child, Command, Stdio};

pub struct Engine {
    child: Child,
    log: std::path::PathBuf,
    /// the file the engine writes its reason into when it stops itself (`PIXELAGO_EXIT_REASON`)
    reason: std::path::PathBuf,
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
        let child = crate::dirs::no_window(&mut Command::new(program))
            .args(args)
            .envs(env.iter().map(|(k, v)| (k, v)))
            .env("PIXELAGO_EXIT_REASON", &reason)
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(err)
            .spawn()
            .map_err(|e| format!("cannot start {program}: {e}"))?;
        Ok(Engine { child, log, reason })
    }

    pub fn state(&mut self) -> State {
        match self.child.try_wait() {
            Ok(None) => State::Running,
            Ok(Some(status)) => State::Ended(self.why_ended(status)),
            Err(e) => State::Ended(e.to_string()),
        }
    }

    /// Why the engine stopped, in a sentence: the reason it wrote as it stopped itself (`engine.reason`); failing that
    /// (an engine from before, or one that crashed), the last thing it said in its log, without its program name; only
    /// the exit status when it said nothing.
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
        let said = text
            .lines()
            .rev()
            .map(str::trim)
            .find(|l| !l.is_empty() && !l.contains("listening on"))
            .map(|l| {
                l.trim_start_matches("pixelago-server:")
                    .trim()
                    .trim_start_matches("error:")
                    .trim()
                    .trim_start_matches("CUDA:")
                    .trim()
                    .to_string()
            });
        match said {
            Some(why) => format!("The engine stopped: {why}"),
            None => format!("The engine stopped ({status}) without saying why."),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_engine_that_ends_reports_its_log() {
        let dir = std::env::temp_dir().join(format!("pixelago-test-{}", std::process::id()));
        // SAFETY: the only test that touches the environment
        unsafe { std::env::set_var(if cfg!(windows) { "APPDATA" } else { "XDG_CONFIG_HOME" }, &dir) };
        let ends = if cfg!(windows) {
            r#"cmd /C "echo no models here& exit 3""#
        } else {
            "sh -c 'echo no models here; exit 3'"
        };
        let mut e = Engine::start(ends).unwrap();
        let why = loop {
            if let State::Ended(why) = e.state() {
                break why;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert_eq!(why, "The engine stopped: no models here");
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
        let _ = std::fs::remove_dir_all(dir);
    }
}
