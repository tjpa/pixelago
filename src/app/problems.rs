//! What is wrong with a workflow, in words for the person building it: what to do rather than what a rule found, with
//! nodes by the names on them and inputs by their labels (never by a node's number), and the card that says why a run
//! did not start.

use pixelago_protocol::{InputKind, InputSpec, NodeTypeSpec, Problem, code};

use super::{App, console::Failure};

/// Problems the card names; the rest are counted.
const NAMED: usize = 4;

/// How the status bar begins when a run did not start.
const CANNOT_RUN: &str = "Can't run yet. ";

/// The status bar's line for a run that did not start: the first of `lines`, and how many more there are.
pub(super) fn cannot_run_line(lines: &[String]) -> String {
    let first = lines.first().map_or("", String::as_str);
    match lines.len().saturating_sub(1) {
        0 => format!("{CANNOT_RUN}{first}"),
        n => format!(
            "{CANNOT_RUN}{first} (and {} on the nodes)",
            crate::words::count(n, "more problem", "more problems")
        ),
    }
}

/// An input's name as its node shows it.
fn label(i: &InputSpec) -> String {
    i.label().replace('_', " ")
}

/// A number as its field shows it (`decimals` of it after the point).
fn shown(v: i64, decimals: u32) -> String {
    format!("{:.*}", decimals as usize, v as f64 / 10f64.powi(decimals as i32))
}

/// What to do about `p`, on a node of type `t`, naming the input where that helps; for a problem the app has no words
/// for, the engine's (its input named first).
fn in_words(p: &Problem, t: Option<&NodeTypeSpec>) -> String {
    let inp = p
        .input
        .as_ref()
        .and_then(|k| t.and_then(|t| t.inputs.iter().find(|i| i.name == *k)));
    let name = inp.map(label).or_else(|| p.input.as_ref().map(|k| k.replace('_', " ")));
    match (p.code.as_deref(), inp) {
        (Some(code::NO_FILE), Some(i)) if i.ui.image => "choose an image, or drop one on the node".into(),
        (Some(code::NO_FILE), Some(i)) if crate::editor::takes_file(i) == Some("audio") => {
            "choose a sound, or drop one on the node".into()
        }
        (Some(code::NO_FILE), Some(i)) if crate::editor::takes_file(i) == Some("video") => {
            "choose a video, or drop one on the node".into()
        }
        (Some(code::NO_FILE), Some(i)) => format!("choose a file for {}", label(i)),
        (Some(code::MISSING_INPUT), Some(i)) if matches!(i.kind, InputKind::Wire { .. }) => {
            format!("connect something to {}", label(i))
        }
        (Some(code::MISSING_INPUT), Some(i)) => format!("{} needs a value", label(i)),
        (Some(code::OUT_OF_RANGE), Some(i)) if i.ui.choices.is_empty() => {
            let InputKind::Num { lo, hi } = i.kind else {
                return format!("{}: {}", label(i), p.message);
            };
            let d = i.ui.decimals;
            format!("{} must be from {} to {}", label(i), shown(lo, d), shown(hi, d))
        }
        (Some(code::MISSING_FILE), Some(i)) if i.ui.image => format!("{}: choose another image", p.message),
        (Some(code::MISSING_FILE), Some(i)) if crate::editor::takes_file(i) == Some("audio") => {
            format!("{}: choose another sound", p.message)
        }
        (Some(code::MISSING_FILE), Some(i)) if crate::editor::takes_file(i) == Some("video") => {
            format!("{}: choose another video", p.message)
        }
        // (these say which file or input themselves)
        (Some(code::MISSING_FILE | code::UNKNOWN_INPUT), _) => p.message.clone(),
        (Some(code::CYCLE), _) => "its wires go round in a loop: delete one of them".into(),
        (Some(code::UNKNOWN_TYPE), _) => "this engine does not have this kind of node".into(),
        (Some(code::NO_OUTPUT), _) => "Add a Save image node: nothing in this workflow makes a result yet.".into(),
        _ => match name {
            Some(n) => format!("{n}: {}", p.message),
            None => p.message.clone(),
        },
    }
}

/// Whether a problem is not one the person made or can mend on the canvas, but the app's or the engine's own (worth a
/// report).
fn ours(p: &Problem) -> bool {
    matches!(
        p.code.as_deref(),
        Some(
            code::DUPLICATE_ID | code::WRONG_INPUTS | code::DANGLING_WIRE | code::NO_SUCH_OUTPUT | code::RESOLVED_TYPE
        )
    )
}

impl App {
    /// Marks `problems` on the nodes of the tab worked on, in place of those marked before. The node the last run
    /// failed at goes on saying why.
    pub(super) fn mark_problems(&mut self, problems: &[Problem]) {
        let t = &mut self.tabs[self.cur];
        t.canvas.problems.clear();
        t.canvas.graph_problems.clear();
        for p in problems {
            let spec = p.node.and_then(|n| t.graph.node(n)).and_then(|n| n.spec(&self.cat));
            let words = in_words(p, spec);
            match p.node {
                Some(n) => t.canvas.problems.entry(n).or_default().push((p.input.clone(), words)),
                None => t.canvas.graph_problems.push(words),
            }
        }
        if let Some((n, why)) = t.canvas.failed.clone() {
            t.canvas.problems.entry(n).or_default().push((None, why));
        }
    }

    /// `problems` in the tab worked on, each a line: its node's name, then what to do.
    pub(super) fn problem_lines(&self, problems: &[Problem]) -> Vec<String> {
        problems
            .iter()
            .map(|p| {
                let n = p.node.and_then(|n| self.tab().graph.node(n));
                let spec = n.and_then(|n| n.spec(&self.cat));
                let words = in_words(p, spec);
                match n {
                    Some(n) => format!("{}: {words}", n.title(spec)),
                    None => words,
                }
            })
            .collect()
    }

    /// The card for a run that did not start because of `problems` (`errors`: as the engine put them, for a report).
    pub(super) fn cannot_run(&self, problems: &[Problem], errors: &[String]) -> Failure {
        let mut lines = self.problem_lines(problems);
        // (an engine that names no problems says what is wrong in its own words)
        if lines.is_empty() {
            lines = errors.to_vec();
        }
        let more = lines.len().saturating_sub(NAMED);
        lines.truncate(NAMED);
        if more > 0 {
            lines.push(format!(
                "And {}, marked on the nodes.",
                crate::words::count(more, "more problem", "more problems")
            ));
        }
        let ours = problems.is_empty() || problems.iter().any(ours);
        Failure {
            title: "This workflow can't run yet".into(),
            reason: lines.join("\n"),
            error: errors.join("\n"),
            at: problems.iter().find_map(|p| p.node).map(|n| (self.here(), n)),
            picture: problems.iter().find_map(|p| {
                let n = p.node?;
                let no_file = matches!(p.code.as_deref(), Some(code::NO_FILE | code::MISSING_FILE));
                let load = self.tab().graph.node(n)?.kind == "LoadImage";
                (no_file && load).then(|| (self.here(), n))
            }),
            to_fix: (!ours).then(|| self.here()),
            report: ours,
            ..Default::default()
        }
    }

    /// The card about what to fix in the tab worked on follows the check: it names what is still wrong, and goes once
    /// nothing is.
    pub(super) fn follow_fixes(&mut self) {
        let Some(f) = self.failure.as_ref().filter(|f| f.to_fix == Some(self.here())) else {
            return;
        };
        // (the engine's words when it refused stay with it, for a report)
        let error = f.error.clone();
        self.failure = (!self.live.problems.is_empty()).then(|| Failure {
            error,
            ..self.cannot_run(&self.live.problems, &[])
        });
        // (the status bar said it too, if nothing was said since; set as it is, not noted in the console again)
        if self.tab().status.starts_with(CANNOT_RUN) {
            let left = !self.live.problems.is_empty();
            let said = if left {
                cannot_run_line(&self.problem_lines(&self.live.problems))
            } else {
                String::new()
            };
            let t = self.tab_mut();
            (t.status, t.error) = (said, left);
        }
    }

    /// Goes to the node a card is about: its tab shown, the node selected and in the middle of the view.
    pub(super) fn go_to(&mut self, (tab, node): (u64, u32)) {
        self.activate(tab);
        if self.here() == tab {
            let t = &mut self.tabs[self.cur];
            t.canvas.show_node(&t.graph, &self.cat, node);
        }
    }

    /// Whether there is still such a node to go to.
    pub(super) fn is_there(&self, (tab, node): (u64, u32)) -> bool {
        self.tab_index(tab)
            .is_some_and(|k| self.tabs[k].graph.node(node).is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{Test, shell::Shell};
    use crate::settings::Settings;

    fn app() -> App {
        let mut a = App::with(
            Shell::with(Settings::default()),
            "ws://127.0.0.1:1".into(),
            Test::default(),
        );
        let catalog: Vec<NodeTypeSpec> = serde_json::from_str(
            r#"[{"type":"LoadImage","title":"Load image","output":false,"outputs":[],
                 "inputs":[{"name":"image","kind":"text","folder":"input","image":true}]},
                {"type":"Sample","title":"Sample","output":false,"outputs":[],
                 "inputs":[{"name":"model","kind":"wire","port":1,"required":true},
                           {"name":"start_at","kind":"num","lo":0,"hi":1000,"decimals":2},
                           {"name":"top_k","kind":"num","lo":1,"hi":9,"label":"top k"}]}]"#,
        )
        .unwrap();
        a.take_catalog(catalog);
        a
    }

    fn add(a: &mut App, kind: &str) -> u32 {
        a.tabs[a.cur].graph.add(kind, egui::pos2(0.0, 0.0), &a.cat)
    }

    fn p(node: Option<u32>, input: Option<&str>, message: &str, code: &str) -> Problem {
        Problem {
            node,
            input: input.map(str::to_string),
            message: message.into(),
            code: Some(code.into()),
        }
    }

    /// Problems name the node as the canvas does and say what to do; no node's number is among them.
    #[test]
    fn problems_name_nodes_and_inputs_as_the_canvas_does() {
        let mut a = app();
        let (pic, smp) = (add(&mut a, "LoadImage"), add(&mut a, "Sample"));
        let ps = [
            p(Some(pic), Some("image"), "choose a file", code::NO_FILE),
            p(
                Some(smp),
                Some("model"),
                "a required input is missing",
                code::MISSING_INPUT,
            ),
            p(
                Some(smp),
                Some("start_at"),
                "a number outside its range",
                code::OUT_OF_RANGE,
            ),
            p(Some(smp), Some("top_k"), "a value of the wrong kind", code::WRONG_VALUE),
            p(None, None, "the workflow has no output node", code::NO_OUTPUT),
        ];
        assert_eq!(
            a.problem_lines(&ps),
            [
                "Load image: choose an image, or drop one on the node",
                "Sample: connect something to model",
                "Sample: start at must be from 0.00 to 10.00",
                "Sample: top k: a value of the wrong kind",
                "Add a Save image node: nothing in this workflow makes a result yet.",
            ]
        );
        a.tabs[a.cur].graph.node_mut(pic).unwrap().title = Some("The fox".into());
        assert!(
            a.problem_lines(&ps)[0].starts_with("The fox: "),
            "the name it was given"
        );
        let f = a.cannot_run(&ps, &[]);
        assert!(
            f.reason.ends_with("\nAnd 1 more problem, marked on the nodes."),
            "{}",
            f.reason
        );
        assert_eq!(f.at, Some((a.here(), pic)));
        assert_eq!(f.picture, Some((a.here(), pic)), "it offers to choose the picture");
        assert_eq!(a.cannot_run(&ps[1..], &[]).picture, None);
        assert!(!f.report, "nothing to report: it is the workflow's to fix");
    }

    /// What only a fault of the app or engine makes can be reported, and is not cleared as something fixed.
    #[test]
    fn a_fault_of_our_own_can_be_reported() {
        let mut a = app();
        let id = add(&mut a, "Sample");
        let f = a.cannot_run(
            &[p(Some(id), None, "a second node with this id", code::DUPLICATE_ID)],
            &[],
        );
        assert!(f.report && f.to_fix.is_none());
        let f = a.cannot_run(&[], &["an older engine's words".into()]);
        assert_eq!((f.reason.as_str(), f.report), ("an older engine's words", true));
    }

    /// The card names what is left as problems are fixed, and goes with the last; a card about something else stays.
    #[test]
    fn the_card_goes_once_the_problems_are_fixed() {
        let mut a = app();
        let (pic, smp) = (add(&mut a, "LoadImage"), add(&mut a, "Sample"));
        let ps = vec![
            p(Some(pic), Some("image"), "choose a file", code::NO_FILE),
            p(
                Some(smp),
                Some("model"),
                "a required input is missing",
                code::MISSING_INPUT,
            ),
        ];
        a.failure = Some(a.cannot_run(&ps, &["as the engine said it".into()]));
        a.set_status(&cannot_run_line(&a.problem_lines(&ps)), true);
        assert!(a.tab().status.ends_with("(and 1 more problem on the nodes)"));
        a.live.problems = ps[1..].to_vec();
        a.follow_fixes();
        assert_eq!(a.failure.as_ref().unwrap().reason, "Sample: connect something to model");
        assert_eq!(a.failure.as_ref().unwrap().error, "as the engine said it");
        a.live.problems.clear();
        a.follow_fixes();
        assert!(a.failure.is_none());
        assert_eq!((a.tab().status.as_str(), a.tab().error), ("", false));
        a.failure = Some(Failure::of("Decode failed".into(), "no", None));
        a.follow_fixes();
        assert!(a.failure.is_some());
    }

    /// The node a run failed at stays marked when the graph is checked again (the engine tells its cache after each
    /// run), until the graph is edited; the nodes that never got to run are not left waiting.
    #[test]
    fn a_failed_run_stays_marked_until_the_graph_is_edited() {
        use crate::canvas::NodeStatus;
        let mut a = app();
        let (pic, smp) = (add(&mut a, "LoadImage"), add(&mut a, "Sample"));
        a.runs.mine.insert(5, [pic, smp].into());
        let here = a.here();
        a.wfs.jobs.insert(5, here);
        a.on_started(5, 2.0);
        let t = a.tab_mut();
        t.canvas.status.insert(pic, NodeStatus::Running);
        t.canvas.status.insert(smp, NodeStatus::Queued);
        a.on_failed(format!("node {pic}: no such picture"), Some(pic), None);
        a.on_ended(Some(5), 3.0);
        a.live.checked = true;
        a.show_live();
        let t = a.tab();
        assert_eq!(t.canvas.problems[&pic].len(), 1);
        assert_eq!(t.canvas.status.get(&pic), Some(&NodeStatus::Failed));
        assert_eq!(t.canvas.status.get(&smp), None);
        // (an edit after its end)
        a.tab_mut().ended = -1.0;
        a.show_live();
        let t = a.tab();
        assert!(t.canvas.problems.is_empty() && t.canvas.status.is_empty() && t.canvas.failed.is_none());
    }

    /// Nor are they left waiting when the connection ends.
    #[test]
    fn a_lost_connection_leaves_no_node_waiting() {
        use crate::canvas::NodeStatus;
        let mut a = app();
        let (pic, smp) = (add(&mut a, "LoadImage"), add(&mut a, "Sample"));
        let t = a.tab_mut();
        t.canvas.status.insert(pic, NodeStatus::Done);
        t.canvas.status.insert(smp, NodeStatus::Running);
        a.forget_jobs();
        assert_eq!(a.tab().canvas.status.len(), 1);
        assert_eq!(a.tab().canvas.status.get(&pic), Some(&NodeStatus::Done));
    }
}
