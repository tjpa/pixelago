//! A workflow's variables: `{{name}}` in a text is the variable's value, put in when a run is sent.
//!
//! A variable is kept with the workflow (`EGraph::vars`) and is one of:
//! - a text, put in as it is;
//! - a list, one line picked each run (drawn from the workflow's choices seed, so New picks picks again);
//! - a sequence, its lines in turn: the next one each run, back to the first after the last.
//!
//! A value may hold choices (`{a|b}`, see `choices`); they are picked once a run, like the list's line, so the
//! variable reads the same in every text that names it. What the value holds is put in as written (its `{`, `}` and
//! `|` don't become choices of the text around it), and a value doesn't name other variables.
//!
//! The name is letters, digits, `_`, `-` and `.`; spaces inside the braces are allowed (`{{ subject }}`). `\{` keeps
//! a brace as itself, as in choices.
//!
//! A name is looked up through layers, the first that has it giving its value (`Scope`): a sweep's value for this run,
//! the workflow's own variables, the environment chosen, then the person's global variables (the last two kept by
//! the engine, shared by every workflow: `Library`). Names starting with `$` are built-in values (`BUILTINS`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::choices;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Var {
    pub name: String,
    #[serde(default)]
    pub kind: VarKind,
    /// the text, or (a list or a sequence) one item a line
    #[serde(default)]
    pub value: String,
    /// a sequence's next item
    #[serde(default, skip_serializing_if = "is_zero")]
    pub at: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VarKind {
    #[default]
    Text,
    List,
    Sequence,
}

impl VarKind {
    pub const ALL: [VarKind; 3] = [VarKind::Text, VarKind::List, VarKind::Sequence];

    pub fn label(self) -> &'static str {
        match self {
            VarKind::Text => "Text",
            VarKind::List => "List",
            VarKind::Sequence => "Sequence",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            VarKind::Text => "Put in as it is",
            VarKind::List => "One line picked each run",
            VarKind::Sequence => "The next line each run, in turn",
        }
    }
}

/// The node id a variable's picks are drawn with (no node has it).
const VAR_NODE: u32 = u32::MAX;

impl Var {
    /// A list's or a sequence's items: its lines, trimmed, the empty ones left out.
    pub fn items(&self) -> Vec<&str> {
        self.value.lines().map(str::trim).filter(|l| !l.is_empty()).collect()
    }

    /// Whether a run's value is drawn from the seed (so the seed moving on gives another).
    pub fn is_picked(&self) -> bool {
        match self.kind {
            VarKind::List => self.items().len() > 1 || self.items().iter().any(|i| choices::has_choices(i)),
            VarKind::Text => choices::has_choices(&self.value),
            VarKind::Sequence => self.items().iter().any(|i| choices::has_choices(i)),
        }
    }

    /// The value a run with the choices seed `seed` puts in (its choices picked), as written.
    pub fn value_for_run(&self, seed: u64) -> String {
        let items = self.items();
        let raw = match self.kind {
            VarKind::Text => self.value.as_str(),
            _ if items.is_empty() => "",
            VarKind::List => {
                let k = choices::text_seed(seed, VAR_NODE, &format!("list:{}", self.name));
                items[(k % items.len() as u64) as usize]
            }
            VarKind::Sequence => items[self.at % items.len()],
        };
        choices::resolve(raw, var_seed(seed, &self.name))
    }
}

/// Whether the name is one a variable can have.
pub fn valid_name(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// Whether the name is written as a built-in's: `$`, letters, and (after a `:`) digits and `-` (`$random:1-100`).
fn builtin_name(s: &str) -> bool {
    let Some(rest) = s.strip_prefix('$') else { return false };
    let (word, arg) = rest.split_once(':').unwrap_or((rest, ""));
    !word.is_empty()
        && word.chars().all(|c| c.is_ascii_alphabetic())
        && arg.chars().all(|c| c.is_ascii_digit() || c == '-')
}

/// The built-in values: each name, and what it is.
pub const BUILTINS: [(&str, &str); 6] = [
    (
        "$seed",
        "The first seed among the nodes (by number), or the choices seed when none has one",
    ),
    (
        "$run",
        "This workflow's run number: the runs that used it, counted from 1",
    ),
    ("$date", "Today's date, as 2026-12-09"),
    (
        "$time",
        "The time the run was sent, as 14-05-09 (hours, minutes, seconds)",
    ),
    (
        "$random",
        "A whole number from 0 to 999999; $random:1-100 one from 1 to 100",
    ),
    (
        "$model",
        "The model file the workflow loads, without its folder or extension",
    ),
];

/// The variables kept by the engine for every workflow: the global ones and the environments.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Library {
    #[serde(default)]
    pub global: Vec<Var>,
    #[serde(default)]
    pub environments: Vec<Environment>,
}

/// A named set of variables, chosen for every workflow at once (from the run bar or the Variables tab).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Environment {
    pub name: String,
    #[serde(default)]
    pub vars: Vec<Var>,
}

/// The date and time a run is sent at, written as `$date` and `$time` put them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Now {
    pub date: String,
    pub time: String,
}

/// What a run draws its names from beyond the workflow: a sweep's values for this run, the environment chosen, the
/// global variables, and the time.
#[derive(Clone, Debug, Default)]
pub struct Outer {
    /// a sweep's item for this run, by name (over every layer; its choices still picked)
    pub fixed: BTreeMap<String, String>,
    pub env: Option<Environment>,
    pub global: Vec<Var>,
    pub now: Now,
}

impl Outer {
    /// The layers of `lib`, with the environment named `env` (none when it has no such one).
    pub fn of(lib: &Library, env: &str, now: Now) -> Outer {
        Outer {
            fixed: BTreeMap::new(),
            env: lib.environments.iter().find(|e| e.name == env).cloned(),
            global: lib.global.clone(),
            now,
        }
    }

    /// The same with no date or time: for telling whether a workflow changed, which the clock alone does not do.
    pub fn without_time(self) -> Outer {
        Outer {
            now: Now::default(),
            ..self
        }
    }
}

/// The built-ins a graph gives (`EGraph::builtins`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Builtins {
    /// the first seed among the nodes
    pub seed: Option<i64>,
    /// the model file's name, without its folder or extension
    pub model: String,
    /// the run's number
    pub run: u64,
}

/// Where a name's value came from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Layer {
    Sweep,
    Workflow,
    Environment,
    Global,
    Builtin,
}

impl Layer {
    pub fn label(self) -> &'static str {
        match self {
            Layer::Sweep => "this sweep",
            Layer::Workflow => "this workflow",
            Layer::Environment => "the environment",
            Layer::Global => "global",
            Layer::Builtin => "built in",
        }
    }
}

/// Everything a run's names are looked up in.
pub struct Scope<'a> {
    pub workflow: &'a [Var],
    pub outer: &'a Outer,
    pub builtins: &'a Builtins,
    /// the workflow's choices seed
    pub seed: u64,
}

impl<'a> Scope<'a> {
    /// The same layers, with another choices seed.
    pub fn with_seed(&self, seed: u64) -> Scope<'a> {
        Scope {
            workflow: self.workflow,
            outer: self.outer,
            builtins: self.builtins,
            seed,
        }
    }

    /// The variable a name is, and its layer (the first that has it); a sweep's or a built-in's has no variable.
    pub fn find(&self, name: &str) -> Option<(Layer, Option<&Var>)> {
        if name.starts_with('$') {
            return self.builtin(name).map(|_| (Layer::Builtin, None));
        }
        if self.outer.fixed.contains_key(name) {
            return Some((Layer::Sweep, None));
        }
        let by = |vs: &'_ [Var]| vs.iter().position(|v| v.name == name);
        if let Some(i) = by(self.workflow) {
            return Some((Layer::Workflow, Some(&self.workflow[i])));
        }
        if let Some(e) = &self.outer.env
            && let Some(i) = by(&e.vars)
        {
            return Some((Layer::Environment, Some(&e.vars[i])));
        }
        by(&self.outer.global).map(|i| (Layer::Global, Some(&self.outer.global[i])))
    }

    /// The value a run puts in for a name (its choices picked), as written; None for a name no layer has.
    pub fn value(&self, name: &str) -> Option<String> {
        if name.starts_with('$') {
            return self.builtin(name);
        }
        if let Some(item) = self.outer.fixed.get(name) {
            return Some(choices::resolve(item, var_seed(self.seed, name)));
        }
        match self.find(name)? {
            (_, Some(v)) => Some(v.value_for_run(self.seed)),
            _ => None,
        }
    }

    /// What is wrong with a name a text uses: none, or a sentence.
    pub fn problem(&self, name: &str) -> Option<String> {
        if name.starts_with('$') {
            return self.builtin(name).is_none().then(|| {
                let all: Vec<&str> = BUILTINS.iter().map(|(n, _)| *n).collect();
                format!("{{{{{name}}}}} is not a built-in value: they are {}.", all.join(", "))
            });
        }
        match self.find(name) {
            None => Some(format!(
                "{{{{{name}}}}} is not a variable of this workflow, the environment or the global ones: add it in Variables."
            )),
            Some((_, Some(v))) if v.kind != VarKind::Text && v.items().is_empty() => {
                Some(format!("{{{{{name}}}}} has no items: add some in Variables."))
            }
            _ => None,
        }
    }

    /// Whether a name's value is drawn from the choices seed (so moving the seed on gives another).
    pub fn is_picked(&self, name: &str) -> bool {
        if name.starts_with("$random") {
            return true;
        }
        match self.find(name) {
            Some((Layer::Sweep, _)) => self.outer.fixed.get(name).is_some_and(|i| choices::has_choices(i)),
            Some((_, Some(v))) => v.is_picked(),
            _ => false,
        }
    }

    fn builtin(&self, name: &str) -> Option<String> {
        if !builtin_name(name) {
            return None;
        }
        let (word, arg) = name[1..].split_once(':').unwrap_or((&name[1..], ""));
        Some(match (word, arg) {
            ("seed", "") => self.builtins.seed.unwrap_or(self.seed as i64).to_string(),
            ("run", "") => self.builtins.run.to_string(),
            ("date", "") => self.outer.now.date.clone(),
            ("time", "") => self.outer.now.time.clone(),
            ("model", "") => self.builtins.model.clone(),
            ("random", range) => {
                let (lo, hi) = if range.is_empty() {
                    (0, 999_999)
                } else {
                    let (a, b) = range.split_once('-')?;
                    let (a, b): (i64, i64) = (a.parse().ok()?, b.parse().ok()?);
                    (a.min(b), a.max(b))
                };
                let k = choices::text_seed(self.seed, VAR_NODE, name);
                (lo + (k % (hi - lo + 1) as u64) as i64).to_string()
            }
            _ => return None,
        })
    }
}

/// A variable's own seed for its choices, from the workflow's.
fn var_seed(seed: u64, name: &str) -> u64 {
    choices::text_seed(seed, VAR_NODE, &format!("var:{name}"))
}

/// A reference in a text: where it starts and ends (the braces included), and the name.
struct Ref {
    start: usize,
    end: usize,
    name: String,
}

/// The `{{name}}` in a text, in order (by byte offsets; escapes skipped).
fn refs(s: &str) -> Vec<Ref> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b'{' if b.get(i + 1) == Some(&b'{') => {
                if let Some(len) = s[i + 2..].find("}}") {
                    let name = s[i + 2..i + 2 + len].trim();
                    if valid_name(name) || builtin_name(name) {
                        let end = i + 2 + len + 2;
                        out.push(Ref {
                            start: i,
                            end,
                            name: name.to_string(),
                        });
                        i = end;
                        continue;
                    }
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    out
}

/// Whether the text names any variable.
pub fn has_refs(s: &str) -> bool {
    s.contains("{{") && !refs(s).is_empty()
}

/// The names the text uses, each once, in order.
pub fn names_in(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in refs(s) {
        if !out.contains(&r.name) {
            out.push(r.name);
        }
    }
    out
}

/// The text with each `{{old}}` naming `new` instead; None when it doesn't name `old`.
pub fn rename_refs(text: &str, old: &str, new: &str) -> Option<String> {
    let rs: Vec<Ref> = refs(text).into_iter().filter(|r| r.name == old).collect();
    if rs.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for r in rs {
        out.push_str(&text[last..r.start]);
        out.push_str(&format!("{{{{{new}}}}}"));
        last = r.end;
    }
    out.push_str(&text[last..]);
    Some(out)
}

/// A value written so that choices read it as it is.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | '{' | '}' | '|') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The text a run sends for an input: each name's value put in (one no layer has is left as written), then the
/// choices picked. `node` and `input` are the text's.
pub fn resolve_text(text: &str, scope: &Scope, node: u32, input: &str) -> String {
    let seed = scope.seed;
    let rs = if text.contains("{{") { refs(text) } else { Vec::new() };
    if rs.is_empty() {
        return if choices::has_choices(text) {
            choices::resolve(text, choices::text_seed(seed, node, input))
        } else {
            text.to_string()
        };
    }
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for r in rs {
        out.push_str(&text[last..r.start]);
        match scope.value(&r.name) {
            Some(v) => out.push_str(&escape(&v)),
            None => out.push_str(&escape(&text[r.start..r.end])),
        }
        last = r.end;
    }
    out.push_str(&text[last..]);
    choices::resolve(&out, choices::text_seed(seed, node, input))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// The text sent, with only the workflow's variables.
    fn resolve_text(text: &str, vars: &[Var], seed: u64, node: u32, input: &str) -> String {
        let (outer, b) = (Outer::default(), Builtins::default());
        let scope = Scope {
            workflow: vars,
            outer: &outer,
            builtins: &b,
            seed,
        };
        super::resolve_text(text, &scope, node, input)
    }

    fn var(name: &str, kind: VarKind, value: &str) -> Var {
        Var {
            name: name.into(),
            kind,
            value: value.into(),
            at: 0,
        }
    }

    #[test]
    fn names_are_found() {
        assert_eq!(names_in("a {{x}} and {{ y.z }} and {{x}}"), ["x", "y.z"]);
        assert!(!has_refs("{x} {{}} {{a b}} \\{{x}} {\"a\": {\"b\": 1}}"));
        assert!(has_refs("{{a_1}}"));
    }

    #[test]
    fn a_rename_follows_into_the_texts() {
        assert_eq!(
            rename_refs("{{a}} {{ ab }} {{ a }} \\{{a}}", "a", "b").as_deref(),
            Some("{{b}} {{ ab }} {{b}} \\{{a}}")
        );
        assert_eq!(rename_refs("{{ab}} \\{{a}}", "a", "b"), None);
    }

    #[test]
    fn a_text_is_put_in_as_written() {
        let vars = [var("who", VarKind::Text, "a {cat} | dog \\o/")];
        assert_eq!(
            resolve_text("{{who}} on a mat", &vars, 1, 2, "t"),
            "a {cat} | dog \\o/ on a mat"
        );
        // undefined: left as written
        assert_eq!(resolve_text("{{nobody}} here", &vars, 1, 2, "t"), "{{nobody}} here");
        // a text without variables or choices is sent as it is, escapes and all
        assert_eq!(resolve_text("a \\{ b", &vars, 1, 2, "t"), "a \\{ b");
    }

    #[test]
    fn a_list_picks_one_line_the_same_everywhere() {
        let vars = [var("c", VarKind::List, "red\n\n green \nblue")];
        let seen: BTreeSet<String> = (0..200).map(|k| resolve_text("{{c}}", &vars, k, 1, "t")).collect();
        assert_eq!(seen, ["blue", "green", "red"].map(String::from).into());
        for k in 0..50 {
            let a = resolve_text("{{c}}", &vars, k, 1, "t");
            assert_eq!(resolve_text("{{c}}/{{c}}", &vars, k, 7, "u"), format!("{a}/{a}"));
        }
    }

    #[test]
    fn a_sequence_takes_its_lines_in_turn() {
        let mut v = var("s", VarKind::Sequence, "one\ntwo");
        assert_eq!(v.value_for_run(3), "one");
        v.at = 1;
        assert_eq!(v.value_for_run(3), "two");
        v.at = 2;
        assert_eq!(v.value_for_run(3), "one");
        assert_eq!(var("e", VarKind::Sequence, "").value_for_run(3), "");
    }

    #[test]
    fn choices_in_a_value_are_picked_once_a_run() {
        let vars = [var("c", VarKind::Text, "{red|green|blue}")];
        assert!(vars[0].is_picked());
        for k in 0..50 {
            let r = resolve_text("{{c}} and {{c}}", &vars, k, 1, "t");
            let (a, b) = r.split_once(" and ").unwrap();
            assert_eq!(a, b);
        }
        // the text's own choices are picked too, and can hold a variable
        let r = resolve_text("{a|b} {{{c}}|x}", &vars, 4, 1, "t");
        assert_eq!(r.len(), r.trim().len());
        assert!(!r.contains('{'), "{r}");
    }

    #[test]
    fn layers_and_built_ins() {
        let wf = [var("who", VarKind::Text, "a fox")];
        let outer = Outer {
            fixed: [("style".to_string(), "{oil|ink}".to_string())].into(),
            env: Some(Environment {
                name: "E".into(),
                vars: vec![
                    var("who", VarKind::Text, "a cat"),
                    var("where", VarKind::Text, "a lake"),
                ],
            }),
            global: vec![
                var("where", VarKind::Text, "a sea"),
                var("light", VarKind::Text, "dusk"),
            ],
            now: Now {
                date: "2026-12-09".into(),
                time: "14-05-09".into(),
            },
        };
        let b = Builtins {
            seed: Some(42),
            model: "moss".into(),
            run: 7,
        };
        let scope = Scope {
            workflow: &wf,
            outer: &outer,
            builtins: &b,
            seed: 3,
        };
        // the narrowest layer that has a name wins
        assert_eq!(scope.find("who").map(|f| f.0), Some(Layer::Workflow));
        assert_eq!(scope.value("where").as_deref(), Some("a lake"));
        assert_eq!(scope.find("light").map(|f| f.0), Some(Layer::Global));
        assert_eq!(scope.find("style").map(|f| f.0), Some(Layer::Sweep));
        assert!(["oil", "ink"].contains(&scope.value("style").unwrap().as_str()));
        assert!(scope.is_picked("style"));
        // the built-ins
        assert_eq!(
            super::resolve_text("{{$seed}} {{$run}} {{$date}} {{ $time }} {{$model}}", &scope, 1, "t"),
            "42 7 2026-12-09 14-05-09 moss"
        );
        let r: i64 = scope.value("$random:5-9").unwrap().parse().unwrap();
        assert!((5..=9).contains(&r));
        assert_eq!(scope.value("$random:5-9"), scope.value("$random:5-9"));
        assert!(scope.is_picked("$random"));
        // what is wrong is said; a built-in there is not, a name no layer has
        assert!(scope.problem("$nope").unwrap().contains("$seed"));
        assert!(scope.problem("nobody").is_some());
        assert!(scope.problem("light").is_none() && scope.problem("$random:1-6").is_none());
        // the library keeps its form
        let lib = Library {
            global: vec![var("a", VarKind::List, "x\ny")],
            environments: vec![Environment {
                name: "E".into(),
                vars: vec![],
            }],
        };
        let back: Library = serde_json::from_value(serde_json::to_value(&lib).unwrap()).unwrap();
        assert_eq!(back, lib);
        assert_eq!(serde_json::from_value::<Library>(serde_json::Value::Null).ok(), None);
    }
}
