//! Which engines this app works with: the protocol range, and what to do with an engine's `Hello`.
//!
//! The oldest is the protocol of request ids: the app matches the engine's answers (a save's, a job's number, an
//! upload's name, an error) to what it sent by number, and an engine that sends none would leave them waiting.
//! The newest is the protocol this app was built with. A newer engine is used anyway, with the features this app
//! knows: each protocol only adds to the last (new fields optional, new messages new types, sent when asked for or
//! about a job), so what this app sends and reads still means the same. The person is told to update the app, and a
//! message it cannot read says why.

use pixelago_protocol::{Feature, PROTOCOL};

/// The oldest engine protocol this app works with.
pub const OLDEST: u32 = Feature::RequestIds.since();
/// The newest engine protocol this app knows.
pub const NEWEST: u32 = PROTOCOL;

/// How an engine's protocol fits this app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    /// Within the range.
    Known,
    /// Older than `OLDEST`: not used.
    TooOld,
    /// Newer than `NEWEST`: used, with the features this app knows.
    Newer,
}

pub fn fit(protocol: u32) -> Fit {
    if protocol < OLDEST {
        Fit::TooOld
    } else if protocol > NEWEST {
        Fit::Newer
    } else {
        Fit::Known
    }
}

/// What to do with an engine that announced `protocol`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verdict {
    /// Whether to use the engine (else disconnect).
    pub connect: bool,
    /// What to tell the person (as an error: in the status bar and the console), if anything.
    pub message: Option<String>,
}

pub fn on_hello(protocol: u32) -> Verdict {
    match fit(protocol) {
        Fit::Known => Verdict {
            connect: true,
            message: None,
        },
        Fit::TooOld => Verdict {
            connect: false,
            message: Some(format!(
                "This engine is too old: it speaks protocol {protocol}, and this app needs {OLDEST} to {NEWEST}. \
                 Update the engine."
            )),
        },
        Fit::Newer => Verdict {
            connect: true,
            message: Some(format!(
                "This engine is newer than this app: it speaks protocol {protocol}, and this app knows up to \
                 {NEWEST}, whose features it uses. Update the app."
            )),
        },
    }
}

/// The text for a message from the engine this app cannot read (`error`: why), naming the protocols when they
/// differ. `engine`: the protocol the engine announced, if known.
pub fn unreadable(engine: Option<u32>, error: &str) -> String {
    // (serde lists every message type this app knows after an unknown one: the status bar has no room for them)
    let error = error.split(", expected one of").next().unwrap_or(error);
    match engine {
        Some(p) if p > NEWEST => format!(
            "Unreadable message from the engine: it speaks protocol {p}, newer than this app knows ({NEWEST}); \
             update the app. ({error})"
        ),
        Some(p) if p < NEWEST => format!(
            "Unreadable message from the engine: it speaks protocol {p}, older than this app's {NEWEST}; update the \
             engine. ({error})"
        ),
        _ => format!("Unreadable message from the engine: {error}"),
    }
}

/// The protocol a hello announces, from its raw JSON, when the hello as a whole cannot be read (an engine far
/// older or newer than this app may send a catalog this app does not understand).
pub fn hello_protocol(json: &str) -> Option<u32> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    if v.get("type")?.as_str()? != "hello" {
        return None;
    }
    u32::try_from(v.get("protocol")?.as_u64()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelago_protocol::supports;

    #[test]
    fn the_range_runs_from_request_ids_to_the_crates_protocol() {
        assert_eq!((OLDEST, NEWEST), (13, PROTOCOL));
        assert_eq!(fit(0), Fit::TooOld);
        assert_eq!(fit(OLDEST - 1), Fit::TooOld);
        assert_eq!(fit(OLDEST), Fit::Known);
        assert_eq!(fit(NEWEST), Fit::Known);
        assert_eq!(fit(NEWEST + 1), Fit::Newer);
        assert_eq!(fit(u32::MAX), Fit::Newer);
    }

    #[test]
    fn an_engine_this_app_uses_has_every_feature() {
        // (the oldest engine used has every feature but those the app asks the engine about before it uses them:
        // chat, protocol 14, the variables library, protocol 15, managing files, protocol 16, large files,
        // protocol 17, fetching, protocol 18, the token for any use, protocol 19, which an engine at 13 does not have;
        // and error codes, protocol 20, and marked error lines, protocol 21, which are read where they come;
        // and replacing the token, protocol 22, offered where the engine says it may be; and images shown and not
        // saved, protocol 23, sent only by a node such an engine lists; and an image's own size, protocol 24, shown where it comes; and
        // videos, protocol 25, saved only by a node such an engine lists; pausing the queue, protocol 26, and sounds and
        // texts saved, protocol 27, by nodes such an engine lists; and large files for nodes, protocol 28, said to need it)
        let asked = [
            Feature::Chat,
            Feature::VariablesLibrary,
            Feature::Files,
            Feature::Transfers,
            Feature::Fetch,
            Feature::TokenForAll,
            Feature::ErrorCodes,
            Feature::ErrorLines,
            Feature::NewToken,
            Feature::ShownImages,
            Feature::ImageSizes,
            Feature::Videos,
            Feature::PauseQueue,
            Feature::OutputFiles,
            Feature::PutBeside,
        ];
        for f in Feature::ALL.into_iter().filter(|f| !asked.contains(f)) {
            assert!(supports(OLDEST, f), "{f:?}");
        }
        assert!(asked.iter().all(|f| !supports(OLDEST, *f)));
        assert!(!supports(OLDEST - 1, Feature::RequestIds));
    }

    #[test]
    fn an_engine_at_this_apps_protocol_connects_without_a_word() {
        for p in OLDEST..=NEWEST {
            assert_eq!(
                on_hello(p),
                Verdict {
                    connect: true,
                    message: None
                }
            );
        }
    }

    #[test]
    fn an_older_engine_is_refused_naming_both_versions_and_the_fix() {
        let v = on_hello(2);
        assert!(!v.connect);
        let m = v.message.unwrap();
        assert!(
            m.contains("protocol 2") && m.contains(&format!("needs {OLDEST} to {NEWEST}")),
            "{m}"
        );
        assert!(m.contains("Update the engine"), "{m}");
    }

    #[test]
    fn a_newer_engine_is_used_with_a_word_to_update_the_app() {
        let v = on_hello(NEWEST + 1);
        assert!(v.connect);
        let m = v.message.unwrap();
        assert!(
            m.contains(&format!("protocol {}", NEWEST + 1)) && m.contains(&format!("{NEWEST}")),
            "{m}"
        );
        assert!(m.contains("Update the app"), "{m}");
    }

    #[test]
    fn an_unreadable_message_names_the_mismatch_only_when_there_is_one() {
        let e = "unknown variant `teleport`";
        assert_eq!(unreadable(None, e), format!("Unreadable message from the engine: {e}"));
        assert_eq!(
            unreadable(Some(NEWEST), e),
            format!("Unreadable message from the engine: {e}")
        );
        let newer = unreadable(Some(NEWEST + 1), e);
        assert!(newer.contains(&format!("protocol {}", NEWEST + 1)) && newer.contains("update the app"));
        assert!(newer.contains(e));
        let long = unreadable(
            Some(NEWEST),
            "unknown variant `teleport`, expected one of `hello`, `queued` at line 1",
        );
        assert_eq!(long, "Unreadable message from the engine: unknown variant `teleport`");
        let older = unreadable(Some(OLDEST - 1), e);
        assert!(older.contains(&format!("protocol {}", OLDEST - 1)) && older.contains("update the engine"));
    }

    #[test]
    fn a_hellos_protocol_reads_even_when_its_catalog_does_not() {
        assert_eq!(
            hello_protocol(r#"{"type":"hello","protocol":40,"catalog":"???"}"#),
            Some(40)
        );
        assert_eq!(hello_protocol(r#"{"type":"queued","protocol":40}"#), None);
        assert_eq!(hello_protocol("not json"), None);
    }
}
