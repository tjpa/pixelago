//! Reports of failures (native), sent only when the person asks, after seeing exactly what is sent. A report holds the
//! configuration (versions, system, GPU, CUDA), what failed, the graph's node types, and the end of the engine's log;
//! never images, prompts, model file names or anything identifying: paths in the home folder become `~`, model file
//! names `<model>`. It goes to Pixelago's report receiver, which answers the report's id.

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

/// Where reports go (PIXELAGO_REPORTS_URL overrides it, for testing).
pub const REPORTS_URL: &str = "https://pixelago.com/reports";

/// How much of the engine's log a report carries.
const LOG_LINES: usize = 120;

/// What the app knows when a report is made.
pub struct Facts {
    pub engine: String,
    pub engine_started_here: bool,
    pub gpu: String,
    pub gpu_driver: String,
    pub renderer: String,
    pub vram_total: Option<u64>,
    pub ram_total: Option<u64>,
    pub cuda: String,
    pub failure_title: String,
    pub failure_error: String,
    pub failure_node: Option<String>,
    pub engine_ended: bool,
    pub nodes: Vec<String>,
    pub log: Vec<String>,
}

/// `text` with the home folder written as `~` and model file names as `<model>`.
pub fn scrub(text: &str, home: Option<&str>) -> String {
    let mut t = text.to_string();
    if let Some(h) = home.filter(|h| h.len() > 1) {
        t = t.replace(h, "~");
    }
    // a word naming a model file (".safetensors", ".gguf", ".ckpt") keeps only its extension
    let mut out = String::with_capacity(t.len());
    for (i, word) in t.split(' ').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let ext = [".safetensors", ".gguf", ".ckpt", ".pt"]
            .into_iter()
            .find(|e| word.contains(e));
        match ext {
            Some(e) => {
                // (punctuation around the name stays: quotes, a closing bracket, a colon)
                let start = word
                    .find(|c: char| c.is_alphanumeric() || c == '/' || c == '~' || c == '_' || c == '.')
                    .unwrap_or(0);
                let end = word.find(e).map_or(word.len(), |k| k + e.len());
                out.push_str(&word[..start]);
                out.push_str("<model>");
                out.push_str(e);
                out.push_str(&word[end..]);
            }
            None => out.push_str(word),
        }
    }
    out
}

/// The system's name (`PRETTY_NAME` from os-release), its desktop and session type.
fn system() -> (String, String) {
    #[cfg(windows)]
    let os = {
        let key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        windows_name(
            &registry_text(key, "CurrentBuild"),
            &registry_text(key, "DisplayVersion"),
        )
    };
    #[cfg(not(windows))]
    let os = {
        std::fs::read_to_string("/etc/os-release")
            .ok()
            .and_then(|t| {
                t.lines()
                    .find_map(|l| l.strip_prefix("PRETTY_NAME=").map(|v| v.trim_matches('"').to_string()))
            })
            .unwrap_or_else(|| std::env::consts::OS.to_string())
    };
    let desktop = match (std::env::var("XDG_CURRENT_DESKTOP"), std::env::var("XDG_SESSION_TYPE")) {
        (Ok(d), Ok(s)) => format!("{d} ({s})"),
        (Ok(d), Err(_)) => d,
        (Err(_), Ok(s)) => s,
        _ => String::new(),
    };
    (os, desktop)
}

/// Windows by its build: 11 still calls itself 10 in the registry.
#[cfg(any(windows, test))]
fn windows_name(build: &str, version: &str) -> String {
    let Ok(n) = build.parse::<u32>() else {
        return "Windows".into();
    };
    let name = if n >= 22000 { "Windows 11" } else { "Windows 10" };
    match version {
        "" => format!("{name} (build {build})"),
        v => format!("{name} {v} (build {build})"),
    }
}

/// A text from the registry's part for the whole computer; empty when there is none.
#[cfg(windows)]
fn registry_text(key: &str, name: &str) -> String {
    use std::ffi::c_void;
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(
            root: *mut c_void,
            key: *const u16,
            name: *const u16,
            kinds: u32,
            kind: *mut u32,
            out: *mut c_void,
            size: *mut u32,
        ) -> i32;
    }
    const LOCAL_MACHINE: usize = 0x8000_0002u32 as i32 as isize as usize;
    const TEXT_ONLY: u32 = 2;
    let wide = |t: &str| t.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, name) = (wide(key), wide(name));
    let mut out = [0u16; 256];
    let mut size = size_of_val(&out) as u32;
    // SAFETY: both names end with a zero, and `size` is the room in `out`, in bytes
    let status = unsafe {
        RegGetValueW(
            LOCAL_MACHINE as *mut c_void,
            key.as_ptr(),
            name.as_ptr(),
            TEXT_ONLY,
            std::ptr::null_mut(),
            out.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != 0 {
        return String::new();
    }
    let len = out.iter().position(|&c| c == 0).unwrap_or(out.len());
    String::from_utf16_lossy(&out[..len])
}

/// The report for `f`, with the person's `note` (sent as written), as JSON.
pub fn build(f: &Facts, note: &str) -> Value {
    let home = Some(crate::dirs::home().to_string_lossy().into_owned());
    let s = |t: &str| scrub(t, home.as_deref());
    let (os, desktop) = system();
    let gb = |b: Option<u64>| b.map(|b| format!("{:.1} GB", b as f64 / (1u64 << 30) as f64));
    json!({
        "app_version": crate::update::VERSION,
        "package": crate::update::kind(),
        "engine": f.engine,
        "engine_started_here": f.engine_started_here,
        "os": os,
        "desktop": desktop,
        "arch": std::env::consts::ARCH,
        "gpu": f.gpu,
        "gpu_driver": f.gpu_driver,
        "renderer": f.renderer,
        "vram": gb(f.vram_total),
        "ram": gb(f.ram_total),
        "cuda": s(&f.cuda),
        "failure": {
            "title": f.failure_title,
            "error": s(&f.failure_error),
            "node": f.failure_node,
            "engine_stopped": f.engine_ended,
        },
        "graph_nodes": f.nodes,
        "log": f.log.iter().rev().take(LOG_LINES).rev().map(|l| s(l)).collect::<Vec<_>>(),
        "note": note.trim(),
    })
}

/// Sending a report (on its own thread): Ok with the report's id, or why it was not sent.
pub struct Send {
    result: Arc<Mutex<Option<Result<String, String>>>>,
}

impl Send {
    pub fn start(report: &Value) -> Send {
        let result = Arc::new(Mutex::new(None));
        let r = result.clone();
        let body = report.to_string();
        let url = std::env::var("PIXELAGO_REPORTS_URL").unwrap_or_else(|_| REPORTS_URL.to_string());
        std::thread::spawn(move || {
            let got = (|| {
                let mut resp = ureq::post(&url)
                    .config()
                    .http_status_as_error(false)
                    .build()
                    .header("Content-Type", "application/json")
                    .send(body.as_bytes())
                    .map_err(|e| format!("pixelago.com could not be reached ({e})"))?;
                let status = resp.status().as_u16();
                let v: Value = resp
                    .body_mut()
                    .read_to_string()
                    .ok()
                    .and_then(|t| serde_json::from_str(&t).ok())
                    .unwrap_or(Value::Null);
                match (
                    status,
                    v.get("id").and_then(Value::as_str),
                    v.get("error").and_then(Value::as_str),
                ) {
                    (201, Some(id), _) => Ok(id.to_string()),
                    (_, _, Some(e)) => Err(format!("pixelago.com did not take it ({e})")),
                    _ => Err(format!("pixelago.com did not take it (HTTP {status})")),
                }
            })();
            *r.lock().unwrap() = Some(got);
        });
        Send { result }
    }

    pub fn poll(&self) -> Option<Result<String, String>> {
        self.result.lock().unwrap().take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_is_named_by_its_build() {
        assert_eq!(windows_name("26100", "24H2"), "Windows 11 24H2 (build 26100)");
        assert_eq!(windows_name("19045", ""), "Windows 10 (build 19045)");
        assert_eq!(windows_name("", ""), "Windows");
        #[cfg(windows)]
        assert!(system().0.contains("(build "), "{}", system().0);
    }

    #[test]
    fn home_and_model_names_are_scrubbed() {
        let home = Some("/home/sam");
        assert_eq!(
            scrub("cannot open /home/sam/models/x.bin", home),
            "cannot open ~/models/x.bin"
        );
        assert_eq!(
            scrub(
                "LoadDiffusionModel: \"diffusion_models/my_secret_finetune.safetensors\" is not a format",
                home
            ),
            "LoadDiffusionModel: \"<model>.safetensors\" is not a format"
        );
        assert_eq!(
            scrub("file /home/sam/a b.gguf: bad", home),
            "file ~/a <model>.gguf: bad"
        );
        assert_eq!(scrub("nothing to hide", home), "nothing to hide");
    }

    #[test]
    fn a_report_carries_the_failure_and_no_prompt() {
        let f = Facts {
            engine: "pixelago-engine 0.2.3".into(),
            engine_started_here: true,
            gpu: "NVIDIA GeForce RTX 4070".into(),
            gpu_driver: "580.95".into(),
            renderer: "Vulkan".into(),
            vram_total: Some(12 << 30),
            ram_total: Some(32 << 30),
            cuda: "fetched".into(),
            failure_title: "Encode text failed".into(),
            failure_error: "CUDA: out of memory".into(),
            failure_node: Some("EncodeTextMOSS".into()),
            engine_ended: false,
            nodes: vec!["LoadDiffusionModel".into(), "EncodeTextMOSS".into()],
            log: (0..200).map(|i| format!("line {i}")).collect(),
        };
        let r = build(&f, "  ran the preset  ");
        assert_eq!(r["failure"]["node"], "EncodeTextMOSS");
        assert_eq!(r["vram"], "12.0 GB");
        assert_eq!(r["note"], "ran the preset");
        let log = r["log"].as_array().unwrap();
        assert_eq!(
            (log.len(), log[0].as_str(), log[119].as_str()),
            (120, Some("line 80"), Some("line 199"))
        );
        assert!(r["app_version"].is_string());
    }
}
