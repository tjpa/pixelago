//! Templates: workflows to start from. Pixelago's own (templates/ in this repository, built into the app, each with
//! the picture it made) and the person's own (saved from a workflow with Save as template…; natively in `templates/`
//! beside the settings, a `<name>.json` and its picture `<name>.png`; in the browser, the local storage's
//! "pixelago.templates"). A template is a graph file with a `"template"` part: its name, the model family it uses,
//! what it is for (its task), a line about it and its technical details. Opening one opens a copy in a new tab; the template itself is not changed.

use serde_json::{Value, json};

/// What a template is for. (Some make a video, the rest pictures: what a template makes would be a choice of its own beside it.)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Task {
    Create,
    Edit,
    Upscale,
}

impl Task {
    pub const ALL: [(Task, &str, &str); 3] = [
        (Task::Create, "create", "Create"),
        (Task::Edit, "edit", "Edit"),
        (Task::Upscale, "upscale", "Upscale"),
    ];

    fn key(self) -> &'static str {
        Task::ALL.iter().find(|t| t.0 == self).map_or("", |t| t.1)
    }

    fn from_key(k: &str) -> Option<Task> {
        Task::ALL.iter().find(|t| t.1 == k).map(|t| t.0)
    }

    /// The task of a graph that does not say (the person's own templates): one that starts from a picture edits it,
    /// or enlarges it with an upscaling model; any other makes one.
    pub fn of(graph: &Value) -> Task {
        let has = |f: &dyn Fn(&str) -> bool| {
            graph
                .get("nodes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .any(|n| n.get("type").and_then(Value::as_str).is_some_and(f))
        };
        if !has(&|t| t == "LoadImage") {
            Task::Create
        } else if has(&|t| t.starts_with("SeedVR2")) {
            Task::Upscale
        } else {
            Task::Edit
        }
    }
}

/// A template: what the Templates window shows, and the graph it opens.
#[derive(Clone)]
pub struct Template {
    pub name: String,
    /// the models it uses, for people ("MOSS-Image")
    pub family: String,
    pub about: String,
    /// the model's variant, its steps, what to set first: for the card's tooltip
    pub details: String,
    pub task: Task,
    /// the graph as a file (without the template part)
    pub graph: Value,
    /// its picture, a PNG
    pub thumb: Option<Vec<u8>>,
    /// the person's own (not Pixelago's)
    pub own: bool,
    /// when it was made or last saved, seconds since 1970 (0: not known)
    pub added: u64,
}

/// Pixelago's templates, the ones to start with first (the window's Recommended order): (the file, its picture).
/// Simple, smaller and freely downloaded ones lead; those needing a file fetched by hand, or a prompt writer, follow.
const BUILT_IN: [(&str, &[u8]); 32] = [
    (
        include_str!("../templates/zimage-text-to-image.json"),
        include_bytes!("../templates/zimage-text-to-image.png"),
    ),
    (
        include_str!("../templates/klein4-text-to-image.json"),
        include_bytes!("../templates/klein4-text-to-image.png"),
    ),
    (
        include_str!("../templates/klein4-edit.json"),
        include_bytes!("../templates/klein4-edit.png"),
    ),
    (
        include_str!("../templates/seedvr2-upscale.json"),
        include_bytes!("../templates/seedvr2-upscale.png"),
    ),
    (
        include_str!("../templates/moss-text-to-image.json"),
        include_bytes!("../templates/moss-text-to-image.png"),
    ),
    (
        include_str!("../templates/moss-edit.json"),
        include_bytes!("../templates/moss-edit.png"),
    ),
    (
        include_str!("../templates/qi21-turbo-text-to-image.json"),
        include_bytes!("../templates/qi21-turbo-text-to-image.png"),
    ),
    (
        include_str!("../templates/qi21-turbo-edit.json"),
        include_bytes!("../templates/qi21-turbo-edit.png"),
    ),
    (
        include_str!("../templates/krea2-text-to-image.json"),
        include_bytes!("../templates/krea2-text-to-image.png"),
    ),
    (
        include_str!("../templates/krea2-style-reference.json"),
        include_bytes!("../templates/krea2-style-reference.png"),
    ),
    (
        include_str!("../templates/zimage-hires-fix.json"),
        include_bytes!("../templates/zimage-hires-fix.png"),
    ),
    (
        include_str!("../templates/qi21-text-to-image.json"),
        include_bytes!("../templates/qi21-text-to-image.png"),
    ),
    (
        include_str!("../templates/klein-text-to-image.json"),
        include_bytes!("../templates/klein-text-to-image.png"),
    ),
    (
        include_str!("../templates/klein-edit.json"),
        include_bytes!("../templates/klein-edit.png"),
    ),
    (
        include_str!("../templates/klein-inpaint.json"),
        include_bytes!("../templates/klein-inpaint.png"),
    ),
    (
        include_str!("../templates/klein-image-to-image.json"),
        include_bytes!("../templates/klein-image-to-image.png"),
    ),
    (
        include_str!("../templates/ideogram46-text-to-image.json"),
        include_bytes!("../templates/ideogram46-text-to-image.png"),
    ),
    (
        include_str!("../templates/ideogram46-edit.json"),
        include_bytes!("../templates/ideogram46-edit.png"),
    ),
    (
        include_str!("../templates/moss-colour-depth.json"),
        include_bytes!("../templates/moss-colour-depth.png"),
    ),
    (
        include_str!("../templates/qi21-turbo-pe-text-to-image.json"),
        include_bytes!("../templates/qi21-turbo-pe-text-to-image.png"),
    ),
    (
        include_str!("../templates/qi21-turbo-pe-edit.json"),
        include_bytes!("../templates/qi21-turbo-pe-edit.png"),
    ),
    (
        include_str!("../templates/ideogram46-magic-prompt.json"),
        include_bytes!("../templates/ideogram46-magic-prompt.png"),
    ),
    (
        include_str!("../templates/ideogram46-magic-edit.json"),
        include_bytes!("../templates/ideogram46-magic-edit.png"),
    ),
    (
        include_str!("../templates/minimax-text-to-image.json"),
        include_bytes!("../templates/minimax-text-to-image.png"),
    ),
    (
        include_str!("../templates/minimax-pe9-text-to-image.json"),
        include_bytes!("../templates/minimax-pe9-text-to-image.png"),
    ),
    (
        include_str!("../templates/minimax-pe-text-to-image.json"),
        include_bytes!("../templates/minimax-pe-text-to-image.png"),
    ),
    (
        include_str!("../templates/minimax-text-to-video.json"),
        include_bytes!("../templates/minimax-text-to-video.png"),
    ),
    (
        include_str!("../templates/minimax-frames-to-video.json"),
        include_bytes!("../templates/minimax-frames-to-video.png"),
    ),
    (
        include_str!("../templates/minimax-references-to-video.json"),
        include_bytes!("../templates/minimax-references-to-video.png"),
    ),
    (
        include_str!("../templates/ltx-text-to-video.json"),
        include_bytes!("../templates/ltx-text-to-video.png"),
    ),
    (
        include_str!("../templates/ltx-image-to-video.json"),
        include_bytes!("../templates/ltx-image-to-video.png"),
    ),
    (
        include_str!("../templates/ltx-frames-to-video.json"),
        include_bytes!("../templates/ltx-frames-to-video.png"),
    ),
];

/// The longer side of a picture kept with a template, px.
const THUMB: u32 = 360;

impl Template {
    /// A template from its file (a graph with a `"template"` part).
    pub fn from_value(mut v: Value, thumb: Option<Vec<u8>>, own: bool) -> Option<Template> {
        let t = v.as_object_mut()?.remove("template")?;
        let s = |k: &str| t.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        let name = s("name");
        if name.trim().is_empty() || !v.get("nodes").is_some_and(Value::is_array) {
            return None;
        }
        Some(Template {
            name,
            family: s("family"),
            about: s("about"),
            details: s("details"),
            task: Task::from_key(&s("task")).unwrap_or_else(|| Task::of(&v)),
            graph: v,
            thumb,
            own,
            added: t.get("added").and_then(Value::as_u64).unwrap_or(0),
        })
    }

    /// Its name with its model family's before it, as people tell templates apart ("Z-Image · Text to image").
    pub fn title(&self) -> String {
        if self.family.is_empty() {
            self.name.clone()
        } else {
            format!("{} · {}", self.family, self.name)
        }
    }

    /// Its file: the graph with the template part.
    pub fn to_value(&self) -> Value {
        let mut v = self.graph.clone();
        if let Some(o) = v.as_object_mut() {
            o.insert(
                "template".into(),
                json!({
                    "name": self.name,
                    "family": self.family,
                    "task": self.task.key(),
                    "about": self.about,
                    "details": self.details,
                    "added": self.added,
                }),
            );
        }
        v
    }

    /// The model files its nodes name ("<folder>/<file>"), each once, in the order they come.
    pub fn models(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for n in self.graph.get("nodes").and_then(Value::as_array).into_iter().flatten() {
            for v in n
                .get("inputs")
                .and_then(Value::as_object)
                .into_iter()
                .flat_map(|o| o.values())
            {
                if let Some(f) = v
                    .as_str()
                    .filter(|f| f.contains('/') && [".safetensors", ".gguf"].iter().any(|e| f.ends_with(e)))
                    && !out.iter().any(|o| o == f)
                {
                    out.push(f.to_string());
                }
            }
        }
        out
    }

    /// The key its picture's texture is kept under.
    pub fn key(&self) -> String {
        format!(
            "{}:{}:{}",
            if self.own { "own" } else { "pixelago" },
            self.family,
            self.name
        )
    }
}

/// Now, in seconds since 1970 (when a template is saved).
pub fn now_secs() -> u64 {
    #[cfg(not(target_arch = "wasm32"))]
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    #[cfg(target_arch = "wasm32")]
    let t = (js_sys::Date::now() / 1000.0) as u64;
    t
}

/// Pixelago's templates.
pub fn built_in() -> Vec<Template> {
    BUILT_IN
        .iter()
        .filter_map(|(json, png)| Template::from_value(serde_json::from_str(json).ok()?, Some(png.to_vec()), false))
        .collect()
}

/// A picture for a template: `png` made smaller (its longer side THUMB px), as a PNG.
pub fn thumbnail(png: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?;
    let small = img.thumbnail(THUMB, THUMB).to_rgb8();
    let mut out = Vec::new();
    let enc = image::codecs::png::PngEncoder::new_with_quality(
        &mut out,
        image::codecs::png::CompressionType::Best,
        image::codecs::png::FilterType::Adaptive,
    );
    small.write_with_encoder(enc).ok()?;
    Some(out)
}

/// A file name for a template's name: letters, digits, spaces, `-` and `_` kept, anything else `_`; never empty, and
/// never a name Windows keeps for a device (`CON`, `NUL`, `COM1`...).
#[cfg(not(target_arch = "wasm32"))]
fn stem(name: &str) -> String {
    let s: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() || pixelago_protocol::reserved_name(&s) {
        format!("template {s}").trim_end().to_string()
    } else {
        s
    }
}

/// The name of the template the file `p` holds, if it holds one.
#[cfg(not(target_arch = "wasm32"))]
fn name_in(p: &std::path::Path) -> Option<String> {
    let j: Value = serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()?;
    Some(j.pointer("/template/name")?.as_str()?.to_string())
}

/// The file a template named `name` is kept in, in `dir`: the one that holds it now; else one named for it that no
/// other template has. Two names may come to one file name (`a/b` and `a_b`; `Fox` and `fox` where letters' case
/// does not tell files apart), and a template is never written over another's file: the later one's gets a number.
#[cfg(not(target_arch = "wasm32"))]
fn file_for(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let files: Vec<(std::path::PathBuf, Option<String>)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .map(|p| {
            let name = name_in(&p);
            (p, name)
        })
        .collect();
    if let Some((p, _)) = files.iter().find(|(_, n)| n.as_deref() == Some(name)) {
        return p.clone();
    }
    let taken = |stem: &str| {
        files.iter().any(|(p, _)| {
            p.file_stem()
                .is_some_and(|s| s.to_string_lossy().to_lowercase() == stem.to_lowercase())
        })
    };
    let base = stem(name);
    let stem = std::iter::once(base.clone())
        .chain((2..).map(|k| format!("{base} {k}")))
        .find(|s| !taken(s))
        .unwrap_or(base);
    dir.join(format!("{stem}.json"))
}

#[cfg(not(target_arch = "wasm32"))]
fn own_dir() -> std::path::PathBuf {
    crate::settings::dir().join("templates")
}

/// The person's own templates, by name.
pub fn load_own() -> Vec<Template> {
    #[cfg(not(target_arch = "wasm32"))]
    return load_in(&own_dir());
    #[cfg(target_arch = "wasm32")]
    {
        let mut v: Vec<Template> = Vec::new();
        for e in web_store().as_array().into_iter().flatten() {
            let thumb = e.get("thumb").and_then(Value::as_str).and_then(b64::decode);
            if let Some(t) = e
                .get("file")
                .cloned()
                .and_then(|f| Template::from_value(f, thumb, true))
            {
                v.push(t);
            }
        }
        v.sort_by_key(|t| t.name.to_lowercase());
        v
    }
}

/// The templates kept in `dir`, by name.
#[cfg(not(target_arch = "wasm32"))]
fn load_in(dir: &std::path::Path) -> Vec<Template> {
    let mut v: Vec<Template> = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "json")
            && let Some(t) = std::fs::read_to_string(&p)
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .and_then(|j| Template::from_value(j, std::fs::read(p.with_extension("png")).ok(), true))
        {
            // (one kept before templates said when: its file's time)
            let mut t = t;
            if t.added == 0 {
                t.added = std::fs::metadata(&p)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs());
            }
            v.push(t);
        }
    }
    v.sort_by_key(|t| t.name.to_lowercase());
    v
}

/// Keeps `t` in `dir` (replacing the template of its name, and no other: `file_for`), its picture beside it; a
/// template kept without a picture has none left from the one it replaces. Each file is written whole, then put in
/// place.
#[cfg(not(target_arch = "wasm32"))]
fn save_in(dir: &std::path::Path, t: &Template) -> Result<(), String> {
    let text = serde_json::to_string_pretty(&t.to_value()).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let p = file_for(dir, &t.name);
    let put = |to: &std::path::Path, bytes: &[u8]| -> Result<(), String> {
        let part = to.with_extension("part");
        std::fs::write(&part, bytes)
            .and_then(|_| std::fs::rename(&part, to))
            .map_err(|e| format!("{}: {e}", to.display()))
    };
    match &t.thumb {
        Some(png) => put(&p.with_extension("png"), png)?,
        None => {
            let _ = std::fs::remove_file(p.with_extension("png"));
        }
    }
    put(&p, text.as_bytes())
}

/// Removes the template named `name` from `dir` (nothing when there is none).
#[cfg(not(target_arch = "wasm32"))]
fn delete_in(dir: &std::path::Path, name: &str) -> Result<(), String> {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "json") && name_in(&p).as_deref() == Some(name) {
            std::fs::remove_file(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            let _ = std::fs::remove_file(p.with_extension("png"));
        }
    }
    Ok(())
}

/// Keeps `t` as one of the person's own (replacing one of the same name).
pub fn save_own(t: &Template) -> Result<(), String> {
    #[cfg(not(target_arch = "wasm32"))]
    return save_in(&own_dir(), t);
    #[cfg(target_arch = "wasm32")]
    {
        let mut all: Vec<Value> = web_store().as_array().cloned().unwrap_or_default();
        all.retain(|e| e.pointer("/file/template/name").and_then(Value::as_str) != Some(t.name.as_str()));
        all.push(json!({"file": t.to_value(), "thumb": t.thumb.as_deref().map(b64::encode)}));
        web_put(&Value::Array(all))
    }
}

/// Removes the person's template named `name` (nothing when there is none).
pub fn delete_own(name: &str) -> Result<(), String> {
    #[cfg(not(target_arch = "wasm32"))]
    return delete_in(&own_dir(), name);
    #[cfg(target_arch = "wasm32")]
    {
        let mut all: Vec<Value> = web_store().as_array().cloned().unwrap_or_default();
        all.retain(|e| e.pointer("/file/template/name").and_then(Value::as_str) != Some(name));
        web_put(&Value::Array(all))
    }
}

#[cfg(target_arch = "wasm32")]
fn web_store() -> Value {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item("pixelago.templates").ok().flatten())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Array(vec![]))
}

#[cfg(target_arch = "wasm32")]
fn web_put(v: &Value) -> Result<(), String> {
    let st = web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .ok_or("no local storage")?;
    st.set_item("pixelago.templates", &v.to_string())
        .map_err(|_| "the browser refused to store it (its storage may be full)".to_string())
}

/// Base64 for pictures in the browser's storage.
#[cfg(any(target_arch = "wasm32", test))]
mod b64 {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    pub fn encode(b: &[u8]) -> String {
        let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
        for c in b.chunks(3) {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            for k in 0..4 {
                s.push(if k <= c.len() {
                    A[(n >> (18 - 6 * k) & 63) as usize] as char
                } else {
                    '='
                });
            }
        }
        s
    }

    pub fn decode(s: &str) -> Option<Vec<u8>> {
        let v: Vec<u32> = s
            .bytes()
            .filter(|&c| c != b'=')
            .map(|c| A.iter().position(|&a| a == c).map(|p| p as u32))
            .collect::<Option<_>>()?;
        let mut out = Vec::with_capacity(v.len() * 3 / 4);
        for c in v.chunks(4) {
            let n = c.iter().enumerate().fold(0u32, |n, (k, &x)| n | x << (18 - 6 * k));
            for k in 0..c.len().saturating_sub(1) {
                out.push((n >> (16 - 8 * k)) as u8);
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_templates_read_with_their_pictures() {
        let t = built_in();
        assert_eq!(t.len(), BUILT_IN.len());
        assert!(
            t.iter()
                .all(|t| t.thumb.as_ref().is_some_and(|p| p.starts_with(b"\x89PNG"))
                    && !t.about.is_empty()
                    && !t.family.is_empty()
                    && !t.details.is_empty()
                    && t.added > 0)
        );
        // the graph opened has no template part, and the file written has it again
        assert!(t[0].graph.get("template").is_none());
        assert_eq!(
            Template::from_value(t[0].to_value(), None, true).unwrap().name,
            t[0].name
        );
        let moss = t.iter().find(|t| t.title() == "MOSS-Image · Text to image").unwrap();
        assert!(moss.models().contains(&"vae/flux2-vae_small.safetensors".to_string()));
        // every task has some, and its file keeps what the template says
        for (task, _, _) in Task::ALL {
            let some = t.iter().find(|t| t.task == task).unwrap();
            let again = Template::from_value(some.to_value(), None, true).unwrap();
            assert_eq!((again.task, &again.details), (task, &some.details));
        }
    }

    /// The first ones recommended can all be downloaded by Pixelago, the very first making a picture from a prompt.
    #[test]
    fn the_first_recommended_need_nothing_by_hand() {
        let t = built_in();
        assert_eq!(t[0].task, Task::Create);
        for t in &t[..8] {
            for f in t.models() {
                assert!(pixelago_protocol::models::fetchable(&f).is_some(), "{}: {f}", t.title());
            }
        }
    }

    #[test]
    fn a_graph_that_does_not_say_its_task_is_told_by_its_nodes() {
        let g = |types: &[&str]| json!({"nodes": types.iter().map(|t| json!({"type": t})).collect::<Vec<_>>()});
        assert_eq!(Task::of(&g(&["Sample"])), Task::Create);
        assert_eq!(Task::of(&g(&["LoadImage", "Sample"])), Task::Edit);
        assert_eq!(Task::of(&g(&["LoadImage", "SeedVR2Conditioning"])), Task::Upscale);
    }

    #[test]
    fn a_picture_is_made_smaller() {
        let big = image::RgbImage::from_fn(1024, 768, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 90]));
        let mut png = Vec::new();
        big.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let small = image::load_from_memory(&thumbnail(&png).unwrap()).unwrap();
        assert_eq!((small.width(), small.height()), (THUMB, 270));
    }

    #[test]
    fn base64_goes_there_and_back() {
        for n in 0..8 {
            let b: Vec<u8> = (0..n).map(|i| (i * 37 + 5) as u8).collect();
            assert_eq!(b64::decode(&b64::encode(&b)).unwrap(), b);
        }
        assert_eq!(b64::encode(b"Man"), "TWFu");
        assert_eq!(b64::encode(b"Ma"), "TWE=");
    }

    /// Two templates never share a file: names that come to one file name each keep their own, saving one again
    /// replaces only that one, and a template kept without a picture does not show another's.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn templates_whose_names_come_to_one_file_name_are_both_kept() {
        let dir = std::env::temp_dir().join(format!("pixelago-templates-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let t = |name: &str, about: &str, thumb: Option<&[u8]>| Template {
            name: name.into(),
            family: "MOSS-Image".into(),
            about: about.into(),
            details: String::new(),
            task: Task::Create,
            graph: json!({"nodes": []}),
            thumb: thumb.map(<[u8]>::to_vec),
            own: true,
            added: 0,
        };
        let names = |dir: &std::path::Path| -> Vec<(String, String, bool)> {
            load_in(dir)
                .into_iter()
                .map(|t| (t.name, t.about, t.thumb.is_some()))
                .collect()
        };
        // `a/b` and `a_b` both come to a_b; `Fox` and `fox` differ only in case; `CON` is a device on Windows
        for (name, about) in [
            ("a/b", "1"),
            ("a_b", "2"),
            ("Fox", "3"),
            ("fox", "4"),
            ("CON", "5"),
            ("?", "6"),
        ] {
            save_in(&dir, &t(name, about, Some(b"png"))).unwrap();
        }
        let all = names(&dir);
        assert_eq!(all.len(), 6, "{all:?}");
        for (name, about) in [
            ("a/b", "1"),
            ("a_b", "2"),
            ("Fox", "3"),
            ("fox", "4"),
            ("CON", "5"),
            ("?", "6"),
        ] {
            assert!(all.contains(&(name.into(), about.into(), true)), "{name}: {all:?}");
        }
        let files = |dir: &std::path::Path| {
            let mut v: Vec<String> = std::fs::read_dir(dir)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
                .collect();
            v.sort();
            v
        };
        let before = files(&dir);
        assert_eq!(
            before.len(),
            12,
            "a file and a picture each, and nothing left half-written: {before:?}"
        );
        assert!(
            !before.iter().any(|f| f.to_lowercase().starts_with("con.")),
            "{before:?}"
        );
        // saved again: the same file, the others as they were
        save_in(&dir, &t("a_b", "2 again", Some(b"png"))).unwrap();
        assert_eq!(files(&dir), before);
        let all = names(&dir);
        assert!(
            all.contains(&("a_b".into(), "2 again".into(), true)) && all.contains(&("a/b".into(), "1".into(), true))
        );
        // saved without a picture: the old one does not stay beside it
        save_in(&dir, &t("a/b", "1", None)).unwrap();
        assert!(names(&dir).contains(&("a/b".into(), "1".into(), false)));
        // deleted: only that one, and a later one of its name takes the free file again
        delete_in(&dir, "a/b").unwrap();
        let all = names(&dir);
        assert!(all.len() == 5 && !all.iter().any(|(n, _, _)| n == "a/b"), "{all:?}");
        delete_in(&dir, "no such template").unwrap();
        assert_eq!(names(&dir).len(), 5);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
