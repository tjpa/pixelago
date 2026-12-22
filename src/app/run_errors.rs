//! Why a run failed, in words for the person who ran it: what happened and what to do, for the failures the app can tell
//! by the engine's code (protocol 20) and what its message holds. Any other is said in the engine's own words. The
//! console and a report keep those words whatever is said here.

use pixelago_protocol::code;

pub struct Words {
    pub reason: String,
    pub hint: Option<&'static str>,
    /// whether it is worth a report (a full disk is not)
    pub report: bool,
}

/// The model file `error` names, without its folders.
fn file_in(error: &str) -> Option<&str> {
    let end = [".safetensors", ".gguf"]
        .iter()
        .filter_map(|e| error.find(e).map(|i| i + e.len()))
        .min()?;
    let from = error[..end].rfind(['/', '\\']).map_or(0, |i| i + 1);
    let name = &error[from..end];
    // (with no folder before it, the words before the name are not part of it)
    Some(if from == 0 {
        name.rsplit(": ").next().unwrap_or(name)
    } else {
        name
    })
}

/// The system's number for a failed read or write ("... (os error 28)").
fn os_error(error: &str) -> Option<u32> {
    let (_, after) = error.rsplit_once("(os error ")?;
    after.split(')').next()?.parse().ok()
}

/// `error` with its first letter a capital, and a full stop, without the engine's word for its kind.
fn sentence(error: &str) -> String {
    let error = ["io: ", "checkpoint: "]
        .iter()
        .find_map(|p| error.strip_prefix(p))
        .unwrap_or(error);
    let mut c = error.chars();
    let mut s: String = c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect());
    if s.ends_with(|c: char| c.is_alphanumeric() || c == ')') {
        s.push('.');
    }
    s
}

/// What to say of `error`, which the engine gave `code`.
pub fn in_words(error: &str, code: Option<&str>) -> Words {
    let say = |reason: &str, hint: &'static str, report: bool| Words {
        reason: reason.into(),
        hint: Some(hint),
        report,
    };
    // (whatever the engine was doing: loading, streaming a model's layers, saving)
    match os_error(error) {
        // Linux's and Windows' numbers for a full disk
        Some(28 | 112) => {
            return say(
                "The engine's disk is full.",
                "Free some space on the computer the engine runs on, then run again.",
                false,
            );
        }
        // for no permission (Windows' 5 is an unreadable disk on Linux)
        Some(n) if n == 13 || n == 5 && error.contains("denied") => {
            return say(
                "The engine isn't allowed to use a file or folder it needs.",
                "Check the permissions of the models, input and output folders, then run again.",
                false,
            );
        }
        _ => {}
    }
    let file = file_in(error);
    match code {
        Some(code::OUT_OF_MEMORY) => say(
            "The GPU ran out of memory.",
            "Close other programs that use the GPU, then run again. If it keeps happening, these models need more GPU memory than this card has free.",
            true,
        ),
        Some(code::GPU) => say(
            "The GPU reported an error.",
            "Run again. If it keeps happening, restart the engine; if that doesn't help, update the NVIDIA driver.",
            true,
        ),
        Some(code::MODEL_FILE) if error.contains("LoRA target") => say(
            "The LoRA doesn't fit the model it is used with.",
            "Choose a LoRA made for this model.",
            true,
        ),
        // (its header, which every whole file has)
        Some(code::MODEL_FILE) if file.is_some() && error.contains(": header") => say(
            &format!(
                "{} is damaged, or did not finish downloading.",
                file.unwrap_or_default()
            ),
            "Delete the file and download it again.",
            false,
        ),
        Some(code::MODEL_FILE) if file.is_some() && error.contains(": no tensor") => say(
            &format!("{} lacks a part this node needs.", file.unwrap_or_default()),
            "It may be for another kind of model: choose another file, or download it again.",
            true,
        ),
        // (reading past a file's end: no other file is read by its length)
        Some(code::FILE) if error.contains("failed to fill whole buffer") => say(
            "A model file ends too soon: it may not have finished downloading.",
            "Download this workflow's models again.",
            false,
        ),
        Some(code::INTERNAL) => say(
            "Something went wrong inside Pixelago.",
            "The fault is Pixelago's, not your workflow's. Running again may work.",
            true,
        ),
        _ => Words {
            reason: sentence(error),
            hint: None,
            report: true,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_disk_is_said_whatever_the_engine_was_doing() {
        for (e, c) in [
            ("io: No space left on device (os error 28)", code::FILE),
            ("io: There is not enough space on the disk. (os error 112)", code::FILE),
            (
                "checkpoint: the weight store has stopped: No space left on device (os error 28)",
                code::MODEL_FILE,
            ),
        ] {
            let w = in_words(e, Some(c));
            assert_eq!(
                (w.reason.as_str(), w.report),
                ("The engine's disk is full.", false),
                "{e}"
            );
        }
    }

    #[test]
    fn permission_is_told_from_an_unreadable_disk() {
        let said = |e| in_words(e, Some(code::FILE)).reason;
        let no = "The engine isn't allowed to use a file or folder it needs.";
        assert_eq!(said("io: Permission denied (os error 13)"), no);
        assert_eq!(said("io: Access is denied. (os error 5)"), no);
        assert_eq!(
            said("io: Input/output error (os error 5)"),
            "Input/output error (os error 5)."
        );
    }

    #[test]
    fn a_model_file_is_named_without_its_folders() {
        let said = |e| in_words(e, Some(code::MODEL_FILE)).reason;
        let damaged = "my model.safetensors is damaged, or did not finish downloading.";
        assert_eq!(
            said("checkpoint: /m/vae/my model.safetensors: header length past the end of the file"),
            damaged
        );
        assert_eq!(
            said("checkpoint: C:\\m\\vae\\my model.safetensors: header JSON: EOF"),
            damaged
        );
        assert_eq!(
            said("checkpoint: a.safetensors: no tensor x.weight"),
            "a.safetensors lacks a part this node needs."
        );
        assert_eq!(
            said("checkpoint: LoRA target blocks.0: not a layer"),
            "The LoRA doesn't fit the model it is used with."
        );
    }

    /// What the app has no words for keeps the engine's, from an engine that sends no code too.
    #[test]
    fn other_failures_keep_the_engines_words() {
        let w = in_words("a system message after the first", Some(code::NODE));
        assert_eq!(
            (w.reason.as_str(), w.hint, w.report),
            ("A system message after the first.", None, true)
        );
        assert_eq!(in_words("no luck", None).reason, "No luck.");
        assert_eq!(in_words("", None).reason, "");
    }
}
