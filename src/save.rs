//! Saving an image out of the app: natively into a folder (Preferences, Files; the Downloads folder unless set),
//! under a free name there, never overwriting; in the browser as a download.

/// Saves a picture (`png`: a PNG's or a JPEG's bytes) as `name` in `dir` (natively; empty: the Downloads folder),
/// with its kind's extension; answers where it went.
pub fn save_png(name: &str, png: &[u8], dir: &str) -> Result<String, String> {
    let ext = crate::picture::ext(png);
    let lower = name.to_lowercase();
    let name = if lower.ends_with(&format!(".{ext}")) || ext == "jpg" && lower.ends_with(".jpeg") {
        name.to_string()
    } else {
        format!("{name}.{ext}")
    };
    imp::save(&name, png, dir)
}

/// Standard base64 (the browser's download is a data: URL).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= c.len() {
                s.push(A[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod imp {
    use std::path::PathBuf;

    /// The Downloads folder: the desktop's own (XDG_DOWNLOAD_DIR, or Windows' known folder), else ~/Downloads, else
    /// home.
    pub fn downloads() -> PathBuf {
        crate::dirs::downloads()
    }

    /// The folder Save copy uses: `dir`, else the Downloads folder.
    pub fn save_dir(dir: &str) -> PathBuf {
        if dir.trim().is_empty() {
            downloads()
        } else {
            PathBuf::from(dir.trim())
        }
    }

    pub fn save(name: &str, png: &[u8], dir: &str) -> Result<String, String> {
        let dir = save_dir(dir);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let (stem, ext) = name.rsplit_once('.').unwrap_or((name, "png"));
        let mut path = dir.join(name);
        let mut k = 1;
        while path.exists() {
            path = dir.join(format!("{stem}-{k}.{ext}"));
            k += 1;
        }
        std::fs::write(&path, png).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(path.display().to_string())
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) mod imp {
    use wasm_bindgen::JsCast;

    pub fn save(name: &str, png: &[u8], _dir: &str) -> Result<String, String> {
        let doc = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
        let a = doc.create_element("a").map_err(|_| "cannot make a link")?;
        a.set_attribute("href", &format!("data:image/png;base64,{}", super::base64(png)))
            .map_err(|_| "cannot set the link")?;
        a.set_attribute("download", name).map_err(|_| "cannot set the link")?;
        a.dyn_into::<web_sys::HtmlElement>()
            .map_err(|_| "not an element")?
            .click();
        Ok(format!("downloaded as {name}"))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_matches_known_values() {
        for (raw, enc) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foobar", "Zm9vYmFy"),
            ("\u{ff}\u{fe}", "w7/Dvg=="),
        ] {
            assert_eq!(super::base64(raw.as_bytes()), enc, "{raw:?}");
        }
    }

    // (Unix: Windows takes Downloads from the shell, not from HOME)
    #[cfg(unix)]
    #[test]
    fn saves_never_overwrite() {
        let home = std::env::temp_dir().join(format!("pixelago-save-test-{}", std::process::id()));
        std::fs::create_dir_all(home.join("Downloads")).unwrap();
        // SAFETY: the only test that reads HOME
        unsafe { std::env::set_var("HOME", &home) };
        let a = super::save_png("out", b"one", "").unwrap();
        let b = super::save_png("out.png", b"two", "").unwrap();
        // a folder of the user's choosing, made if missing
        let c = super::save_png("out", b"three", &home.join("picked").display().to_string()).unwrap();
        assert_eq!(c, home.join("picked/out.png").display().to_string());
        assert_eq!(a, home.join("Downloads/out.png").display().to_string());
        assert_eq!(b, home.join("Downloads/out-1.png").display().to_string());
        assert_eq!(std::fs::read(&a).unwrap(), b"one");
        std::fs::remove_dir_all(&home).unwrap();
    }
}
