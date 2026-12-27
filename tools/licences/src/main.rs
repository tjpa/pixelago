//! `licences <engine folder> <Rust target> <out folder>`, run from the app's folder: the licence files a package
//! carries.
//!
//! Writes into the folder: Pixelago's own licence (GPL) and credits; the tokenizers', the typefaces' and the ported
//! code's licences; and rust-crates.txt, the licence texts of every crate built into the app, the browser version and
//! the engine, each text once with the crates it covers. The build scripts run it, so a package without them is not
//! made: it stops when a file is missing, or a crate has neither a licence file nor a licence whose text is here.

use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

type Res<T> = Result<T, Box<dyn Error>>;

const WEB: &str = "wasm32-unknown-unknown";
/// Endings of files that are code or data, whatever their names say.
const NOT_TEXT: [&str; 11] = [
    ".rs", ".py", ".c", ".h", ".toml", ".json", ".yml", ".yaml", ".sh", ".html", ".js",
];
/// Licences a crate without a file of its own may have: Apache-2.0's text goes in whole; CC0-1.0 asks for no notice,
/// and BSL-1.0 for none with a compiled program.
const WITHOUT_FILE: [&str; 3] = ["Apache-2.0", "CC0-1.0", "BSL-1.0"];
const APACHE_END: &str = "END OF TERMS AND CONDITIONS";

const README: &str = "\
The licences of Pixelago and of what is built into it.

Pixelago is free software under the GNU General Public License, version 3 or later (Pixelago.txt). Its source code:
  https://github.com/tjpa/pixelago
  https://github.com/tjpa/pixelago-engine

CREDITS.md                  the models, methods and projects the engine follows
Tokenizers.txt              the Qwen tokenizers (Apache-2.0)
Inter.txt, Geist.txt        the typefaces (SIL Open Font License)
PyTorch.txt, Pillow.txt, nvEncodeAPI.txt,
avx_mathfun.txt             code the engine ports
rust-crates.txt             the Rust crates
rust-library.html           Rust's standard library
";

struct Crate {
    licence: String,
    repository: String,
    root: PathBuf,
}

/// Crates by name and version.
type Crates = BTreeMap<(String, String), Crate>;

/// What a command prints.
fn output(cmd: &mut Command) -> Res<String> {
    let out = cmd.stderr(std::process::Stdio::inherit()).output()?;
    if !out.status.success() {
        return Err(format!("{cmd:?} failed").into());
    }
    Ok(String::from_utf8(out.stdout)?)
}

/// Adds the crates.io crates in the folder's build for the target: its dependencies, not its tests' or build scripts'.
fn add_crates(folder: &Path, target: &str, found: &mut Crates) -> Res<()> {
    let args = [
        "metadata",
        "--format-version",
        "1",
        "--locked",
        "--filter-platform",
        target,
    ];
    let m: Value = serde_json::from_str(&output(Command::new("cargo").args(args).current_dir(folder))?)?;
    let by_id = |list: &Value| -> HashMap<String, Value> {
        let all = list.as_array().into_iter().flatten();
        all.map(|p| (p["id"].as_str().unwrap_or_default().to_string(), p.clone()))
            .collect()
    };
    let (packages, nodes) = (by_id(&m["packages"]), by_id(&m["resolve"]["nodes"]));
    let root = m["resolve"]["root"]
        .as_str()
        .ok_or("cargo metadata names no root package")?;
    let (mut seen, mut todo) = (HashSet::new(), vec![root.to_string()]);
    while let Some(id) = todo.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        for d in nodes[&id]["deps"].as_array().into_iter().flatten() {
            // (a normal dependency's kind is null)
            if d["dep_kinds"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|k| k["kind"].is_null())
            {
                todo.push(d["pkg"].as_str().unwrap_or_default().to_string());
            }
        }
        let p = &packages[&id];
        if p["source"].is_null() {
            continue; // (Pixelago's own)
        }
        let text = |k: &str| p[k].as_str().unwrap_or_default().to_string();
        let root = Path::new(p["manifest_path"].as_str().unwrap_or_default()).parent();
        let c = Crate {
            licence: text("license"),
            repository: text("repository"),
            root: root.ok_or("a crate without a folder")?.to_path_buf(),
        };
        found.insert((text("name"), text("version")), c);
    }
    Ok(())
}

fn is_licence(name: &str) -> bool {
    let n = name.to_lowercase();
    let named = ["license", "licence", "copying", "copyright", "notice"]
        .iter()
        .any(|w| n.contains(w));
    // (the fonts' licences, in the interface library's crate)
    let font = ["ofl.txt", "ufl.txt", "hack-regular.txt"].contains(&n.as_str());
    (named || font) && !NOT_TEXT.iter().any(|e| n.ends_with(e))
}

/// A licence file's text: line ends as `\n`, no blank edges.
fn read_text(file: &Path) -> Res<String> {
    let bytes = fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(String::from_utf8_lossy(&bytes).replace("\r\n", "\n").trim().to_string())
}

/// Adds the texts of the licence files in the folder and those below it (a crate's, and those of code it bundles).
fn licence_texts(folder: &Path, texts: &mut Vec<String>) -> Res<()> {
    let mut entries = fs::read_dir(folder)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|e| (e.path().is_dir(), e.file_name()));
    for e in entries {
        if e.path().is_dir() {
            licence_texts(&e.path(), texts)?;
        } else if is_licence(&e.file_name().to_string_lossy()) {
            let text = read_text(&e.path())?;
            if !text.is_empty() {
                texts.push(text);
            }
        }
    }
    Ok(())
}

/// rust-crates.txt, and how many of the crates have no licence file of their own.
fn rust_crates(found: &Crates, apache: &str) -> Res<(String, usize)> {
    // each text with the crates it covers, in the order first met
    let mut texts: Vec<(String, Vec<String>)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut cover = |text: String, name: &str| {
        let i = *at.entry(text).or_insert_with_key(|t| {
            texts.push((t.clone(), Vec::new()));
            texts.len() - 1
        });
        if !texts[i].1.iter().any(|n| n == name) {
            texts[i].1.push(name.to_string());
        }
    };
    let mut list = String::from("The Rust crates built into Pixelago, and their licences.\n\n");
    let mut bare = 0;
    for ((name, version), c) in found {
        let full = format!("{name} {version}");
        let link = if c.repository.is_empty() {
            String::new()
        } else {
            format!(" ({})", c.repository)
        };
        list += &format!("{full}: {}{link}\n", c.licence);
        let mut own = Vec::new();
        licence_texts(&c.root, &mut own)?;
        if own.is_empty() {
            if !WITHOUT_FILE.iter().any(|w| c.licence.contains(w)) {
                return Err(format!("{full} ({}) has no licence file", c.licence).into());
            }
            bare += 1;
            if c.licence.contains("Apache-2.0") {
                own.push(apache.to_string());
            }
        }
        own.into_iter().for_each(|text| cover(text, &full));
    }
    let rule = "=".repeat(80);
    for (text, names) in &texts {
        list += &format!("\n{rule}\n{}\n{rule}\n\n{text}\n", names.join(", "));
    }
    Ok((list, bare))
}

fn run() -> Res<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let [engine, target, out] = args.as_slice() else {
        return Err("usage: licences <engine folder> <Rust target> <out folder>".into());
    };
    let (app, engine, out) = (Path::new("."), Path::new(engine), Path::new(out));
    let windows = target.contains("windows");
    let sysroot = output(Command::new("rustc").args(["--print", "sysroot"]))?;
    let mut files = vec![
        ("Pixelago.txt", app.join("LICENSE")),
        ("CREDITS.md", engine.join("CREDITS.md")),
        ("Tokenizers.txt", engine.join("tokenizers/LICENSE")),
        ("Inter.txt", app.join("assets/fonts/Inter-LICENSE.txt")),
        ("Geist.txt", app.join("assets/fonts/Geist-OFL.txt")),
        ("PyTorch.txt", engine.join("licences/PyTorch.txt")),
        ("Pillow.txt", engine.join("licences/Pillow.txt")),
        ("nvEncodeAPI.txt", engine.join("licences/nvEncodeAPI.txt")),
        ("avx_mathfun.txt", engine.join("licences/avx_mathfun.txt")),
        (
            "rust-library.html",
            Path::new(sysroot.trim()).join("share/doc/rust/COPYRIGHT-library.html"),
        ),
    ];
    let mut readme = README.to_string();
    if windows {
        // MinGW-w64's start-up code and libraries are linked into the programs
        let mingw = env::var("MINGW_LICENCE").unwrap_or_else(|_| "/usr/share/doc/mingw-w64-common/copyright".into());
        if !Path::new(&mingw).is_file() {
            return Err(format!("no {mingw}: set MINGW_LICENCE to MinGW-w64's copyright file").into());
        }
        files.push(("MinGW-w64.txt", mingw.into()));
        readme += "MinGW-w64.txt               the Windows runtime code\n";
    }
    fs::create_dir_all(out)?;
    for (name, source) in &files {
        let bytes = fs::read(source).map_err(|e| format!("{}: {e}", source.display()))?;
        fs::write(out.join(name), bytes)?;
    }
    // (Apache-2.0's text, without the notice the tokenizers' copy ends with)
    let tokenizers = read_text(&out.join("Tokenizers.txt"))?;
    let end = tokenizers
        .find(APACHE_END)
        .ok_or("the tokenizers' licence is not the whole of Apache-2.0")?;
    let apache = tokenizers[..end + APACHE_END.len()].trim();

    let mut found = Crates::new();
    for (folder, t) in [(app, target.as_str()), (app, WEB), (engine, target)] {
        add_crates(folder, t, &mut found)?;
    }
    let (crates, bare) = rust_crates(&found, apache)?;
    for (name, text) in [("rust-crates.txt", crates), ("README.txt", readme)] {
        // (CRLF line ends on Windows, for Notepad)
        let text = if windows { text.replace('\n', "\r\n") } else { text };
        fs::write(out.join(name), text)?;
    }
    println!(
        "licences: {} files, {} crates ({bare} without a licence file of their own)",
        files.len() + 2,
        found.len()
    );
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("licences: {e}");
        std::process::exit(1);
    }
}
