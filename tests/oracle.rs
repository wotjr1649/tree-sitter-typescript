//! Replays the committed tsc verdicts (oracle/verdicts.json) against both grammars through the tree-sitter API,
//! and self-tests the judging logic. See oracle/README.md for the rules this file implements.
//!
//! ORACLE_TREE=1 with --nocapture also prints every case's tree with byte ranges.

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::path::Path;
use tree_sitter::{Node as TsNode, Parser};

// The oracle the replay accepts, written down here and not read back from the files under test: oracle/run.mjs pins the
// same values, and changing the tool means changing both (see oracle/README.md).
const TOOL_PACKAGE: &str = "typescript";
const TOOL_VERSION: &str = "7.0.2";
const TOOL_INTEGRITY: &str =
    "sha512-8FYau96o3NKOhbjKi/qNvG/W5jhzxkbdm5sj9AbZ/5T5sWqn3hJgLfGx27sRKZWTvyzCP8dLRBTf5tBTSRVUNA==";
const TOOL_ARGUMENTS: [&str; 8] = [
    "--noEmit", "--noCheck", "--pretty", "false", "--target", "esnext", "--jsx", "preserve",
];

/// One record of oracle/cases.jsonl.
#[derive(Debug, Default, Clone)]
struct Case {
    id: String,
    sha256: String,
    source: String,
    grammar: String,
    /// accept cases: "s-e:kind", the deepest node covering bytes [s,e) has this kind
    expect: Vec<String>,
    /// syntax cases: the decided error position, a UTF-8 byte offset
    error_at: Option<i64>,
    /// syntax cases whose errorAt is not tsc's first position: why
    reason: String,
}

struct Verdict {
    sha256: String,
    grammar: String,
    verdict: String,
    codes: Vec<i64>,
    at: Option<i64>,
}

/// One tree node in document (preorder) order.
struct N {
    kind: String,
    start: usize,
    end: usize,
    depth: usize,
    leaf: bool,
    err: bool,
    missing: bool,
}

/// The tree-sitter API's judgement of one parse.
#[derive(Debug)]
struct Report {
    root_has_error: bool,
    errors: usize,
    missing: usize,
    zero_width: usize,
    first_uncovered: Option<usize>,
    first: String,
}

impl Report {
    fn clean(&self) -> bool {
        !self.has_error() && self.zero_width == 0 && self.first_uncovered.is_none()
    }
    fn has_error(&self) -> bool {
        self.root_has_error || self.errors > 0 || self.missing > 0
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.clean() {
            write!(f, "clean")
        } else if self.has_error() {
            write!(f, "error {}", self.first)
        } else {
            write!(f, "defect {}", self.first)
        }
    }
}

fn flatten(n: TsNode, depth: usize, out: &mut Vec<N>) {
    out.push(N {
        kind: n.kind().to_string(),
        start: n.start_byte(),
        end: n.end_byte(),
        depth,
        leaf: n.child_count() == 0,
        err: n.is_error(),
        missing: n.is_missing(),
    });
    for i in 0..n.child_count() {
        flatten(n.child(i).unwrap(), depth + 1, out);
    }
}

/// Unicode White_Space plus the zero-width characters of the grammar's extras (U+FEFF, U+200B, U+2060).
fn is_gap(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{feff}' | '\u{200b}' | '\u{2060}')
}

fn only_gap(b: &[u8]) -> bool {
    std::str::from_utf8(b).is_ok_and(|s| s.chars().all(is_gap))
}

/// The first byte outside every leaf (MISSING leaves cover nothing) that is not a gap character.
fn first_uncovered(nodes: &[N], src: &[u8]) -> Option<usize> {
    let gap = |from: usize, to: usize| -> Option<usize> { // first non-gap byte of src[from..to]
        let b = &src[from..to];
        let (ok, bad) = match std::str::from_utf8(b) {
            Ok(s) => (s, false),
            Err(e) => (std::str::from_utf8(&b[..e.valid_up_to()]).unwrap(), true),
        };
        ok.char_indices()
            .find(|&(_, c)| !is_gap(c))
            .map(|(i, _)| from + i)
            .or(bad.then_some(from + ok.len()))
    };
    let mut pos = 0;
    for n in nodes {
        if !n.leaf || n.missing || n.start == n.end {
            continue;
        }
        if n.start < pos {
            return Some(n.start); // leaves overlap: the tree is not a partition of the input
        }
        if let Some(i) = gap(pos, n.start) {
            return Some(i);
        }
        pos = n.end;
    }
    gap(pos, src.len())
}

/// The CLI's parse summary is never used: it can call a tree with ERROR or only zero-width nodes a success.
fn analyze(nodes: &[N], root_has_error: bool, src: &[u8]) -> Report {
    let mut r = Report {
        root_has_error,
        errors: 0,
        missing: 0,
        zero_width: 0,
        first_uncovered: first_uncovered(nodes, src),
        first: String::new(),
    };
    for n in nodes {
        let what = if n.err {
            r.errors += 1;
            "ERROR"
        } else if n.missing {
            r.missing += 1;
            "MISSING"
        } else if n.start == n.end && n.depth > 0 {
            r.zero_width += 1; // an empty program is a zero-width root, not a defect
            "zero-width"
        } else {
            continue;
        };
        if r.first.is_empty() {
            r.first = format!("{what} {} [{},{})", n.kind, n.start, n.end);
        }
    }
    if r.first.is_empty() && root_has_error {
        r.first = "root has_error without an ERROR or MISSING node".into();
    }
    if let (true, Some(i)) = (r.first.is_empty(), r.first_uncovered) {
        r.first = format!("uncovered byte {i}");
    }
    r
}

/// Splits "s-e:kind". The kind may be an anonymous node's text (for example "out" or "&").
fn parse_expect(e: &str) -> Result<(usize, usize, String), String> {
    let bad = || format!("bad expect entry {e:?} (want s-e:kind)");
    let (span, kind) = e.split_once(':').ok_or_else(bad)?;
    let (a, b) = span.split_once('-').ok_or_else(bad)?;
    let (start, end) = (a.parse::<usize>().map_err(|_| bad())?, b.parse::<usize>().map_err(|_| bad())?);
    if kind.is_empty() || end < start {
        return Err(bad());
    }
    Ok((start, end, kind.to_string()))
}

/// The kind of the deepest node covering bytes [start,end), the first one in document order among equals.
fn deepest(nodes: &[N], start: usize, end: usize) -> &str {
    let (mut best, mut kind) = (None, "");
    for n in nodes {
        if n.start <= start && n.end >= end && best.is_none_or(|b| n.depth > b) {
            best = Some(n.depth);
            kind = &n.kind;
        }
    }
    kind
}

/// The "decided position" rule for a syntax case: an ERROR or MISSING node holds the byte offset when it starts at or
/// before it and either contains it or ends before it with only gap characters in between, and the offset does not lie
/// inside a token the parser read well that is only a part of the node (see oracle/README.md).
fn error_at_holds(nodes: &[N], src: &[u8], at: usize) -> bool {
    nodes.iter().enumerate().any(|(i, n)| {
        (n.err || n.missing)
            && n.start <= at
            && (at <= n.end || only_gap(&src[n.end..at]))
            && !inside_well_formed_part(nodes, i, at)
    })
}

/// Whether the offset lies inside a leaf below nodes[i] that is not a problem node and does not span the whole of it.
fn inside_well_formed_part(nodes: &[N], i: usize, at: usize) -> bool {
    let n = &nodes[i];
    nodes[i + 1..].iter().take_while(|d| d.depth > n.depth).any(|d| {
        d.leaf && !d.err && !d.missing && d.start <= at && at < d.end && (d.start != n.start || d.end != n.end)
    })
}

/// "ERROR" is an ERROR node with exactly the range, "MISSING:kind" a MISSING node of that kind with exactly the range.
fn has_problem(nodes: &[N], start: usize, end: usize, kind: &str) -> bool {
    let missing = kind.strip_prefix("MISSING:");
    nodes.iter().any(|n| {
        n.start == start
            && n.end == end
            && (kind == "ERROR" && n.err || missing.is_some_and(|m| n.missing && n.kind == m))
    })
}

fn problem_expect(kind: &str) -> bool {
    kind == "ERROR" || kind.strip_prefix("MISSING:").is_some_and(|k| !k.is_empty())
}

/// Compares one tree with the verdict (accept or syntax). Returns the differences, empty when the case is consistent.
fn check(c: &Case, verdict: &str, nodes: &[N], r: &Report) -> Vec<String> {
    let mut diffs = vec![];
    match verdict {
        "accept" => {
            if r.has_error() {
                diffs.push(format!("accepted by tsc but the tree has an error: {r}"));
            } else if !r.clean() {
                diffs.push(format!("accepted by tsc but the tree is not faithful: {r}"));
            }
            for e in &c.expect {
                let (s, en, kind) = parse_expect(e).unwrap();
                let got = deepest(nodes, s, en);
                if got != kind {
                    diffs.push(format!("expect {e}: deepest node is {got:?}"));
                }
            }
        }
        "syntax" => {
            let at = c.error_at.unwrap() as usize;
            if !r.has_error() {
                diffs.push(format!("rejected by tsc as syntax but the tree is {r}"));
            } else if !error_at_holds(nodes, c.source.as_bytes(), at) {
                diffs.push(format!("no ERROR or MISSING node holds byte {at} (first problem: {})", r.first));
            }
            for e in &c.expect {
                let (s, en, kind) = parse_expect(e).unwrap();
                if !has_problem(nodes, s, en, &kind) {
                    diffs.push(format!("expect {e}: the tree has no such problem node (first problem: {})", r.first));
                }
            }
        }
        _ => {}
    }
    diffs
}

fn judge(grammar: &str, source: &str) -> (Vec<N>, Report) {
    let language = match grammar {
        "typescript" => tree_sitter_typescript::LANGUAGE_TYPESCRIPT,
        "tsx" => tree_sitter_typescript::LANGUAGE_TSX,
        _ => panic!("unknown grammar {grammar:?}"),
    };
    let mut parser = Parser::new();
    parser.set_language(&language.into()).expect("cannot load the grammar");
    let tree = parser.parse(source, None).expect("parse returned no tree");
    let mut nodes = vec![];
    flatten(tree.root_node(), 0, &mut nodes);
    let report = analyze(&nodes, tree.root_node().has_error(), source.as_bytes());
    (nodes, report)
}

// ---- inputs ----

fn sum(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}

/// Parses cases.jsonl with the same rules as run.mjs (a malformed file is refused in both tools): lines are split at \n
/// only; a line of only space, tab and CR is blank; line numbers count every physical line; every other line is exactly
/// one JSON object; field names are exact; id, sha256, source and grammar are strings and not null; source has no
/// unpaired surrogate (serde_json refuses it) and no leading U+FEFF; expect is an array of strings; errorAt an integer
/// written as plain digits; reason a string.
fn parse_cases(b: &[u8]) -> Result<Vec<Case>, String> {
    // Invalid UTF-8 would be turned into U+FFFD by a lossy decoder, changing the bytes that are judged.
    let text = std::str::from_utf8(b).map_err(|_| "cases.jsonl is not valid UTF-8".to_string())?;
    let mut cases = vec![];
    for (n, line) in text.split('\n').enumerate() {
        if line.trim_matches([' ', '\t', '\r']).is_empty() {
            continue;
        }
        cases.push(parse_case(line).map_err(|e| format!("cases.jsonl line {}: {e}", n + 1))?);
    }
    Ok(cases)
}

fn parse_case(line: &str) -> Result<Case, String> {
    let v: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
    let obj = v.as_object().ok_or("a record must be a JSON object")?;
    if let Some(k) = obj.keys().find(|k| !["id", "sha256", "source", "grammar", "expect", "errorAt", "reason"].contains(&k.as_str())) {
        return Err(format!("unknown field {k}"));
    }
    let string = |k: &str| obj.get(k).and_then(Value::as_str).map(str::to_string).ok_or(format!("{k} must be a string"));
    let mut c = Case { id: string("id")?, sha256: string("sha256")?, source: string("source")?, grammar: string("grammar")?, ..Case::default() };
    if c.source.starts_with('\u{feff}') {
        return Err("source must not start with a BOM (tsc strips it and the offsets would shift)".into());
    }
    if obj.contains_key("reason") {
        c.reason = string("reason")?;
    }
    if let Some(e) = obj.get("expect") {
        let items = e.as_array().ok_or("expect must be an array of strings")?;
        c.expect = items.iter().map(|i| i.as_str().map(str::to_string).ok_or("expect must be an array of strings")).collect::<Result<_, _>>()?;
    }
    if let Some(a) = obj.get("errorAt") {
        // null and every notation but plain integer digits (0.0, 0e0, 1e1) are refused; 01 does not parse at all.
        c.error_at = Some(a.as_i64().ok_or("errorAt must be an integer written as plain digits")?);
    }
    Ok(c)
}

/// The raw bytes of the files the replay cross-checks.
struct Inputs {
    cases: Vec<u8>,
    verdicts: Vec<u8>,
    runner: Vec<u8>,
    manifest: Vec<u8>,
    lock: Vec<u8>,
}

fn read_inputs() -> Inputs {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("oracle");
    let read = |f: &str| std::fs::read(dir.join(f)).unwrap_or_else(|e| panic!("oracle/{f}: {e}"));
    Inputs {
        cases: read("cases.jsonl"),
        verdicts: read("verdicts.json"),
        runner: read("run.mjs"),
        manifest: read("package.json"),
        lock: read("package-lock.json"),
    }
}

fn json(b: &[u8], name: &str) -> Result<Value, String> {
    serde_json::from_slice(b).map_err(|e| format!("{name}: {e}"))
}

fn verdict_of(r: &Value) -> Verdict {
    let s = |k: &str| r[k].as_str().unwrap_or("").to_string();
    Verdict {
        sha256: s("sha256"),
        grammar: s("grammar"),
        verdict: s("verdict"),
        // the runner accepts 1..99999 only: a JSON null or a non-integer becomes 0 and is refused below
        codes: r["codes"].as_array().map_or(vec![], |a| a.iter().map(|c| c.as_i64().unwrap_or(0)).collect()),
        at: r["at"].as_i64(),
    }
}

/// Reads and cross-checks every input; the returned problems mean the oracle is inconsistent and nothing is judged.
fn load(i: &Inputs) -> Result<(Vec<Case>, HashMap<String, Verdict>, Vec<String>), String> {
    let vf = json(&i.verdicts, "verdicts.json")?;
    let lock = json(&i.lock, "package-lock.json")?;
    let manifest = json(&i.manifest, "package.json")?;
    let records = parse_cases(&i.cases)?;
    let mut problems: Vec<String> = vec![];
    let mut bad = |m: String| problems.push(m);

    let m = &vf["meta"];
    let ms = |k: &str| m[k].as_str().unwrap_or("").to_string();
    if m["format"].as_i64() != Some(1) || ms("encoding") != "utf-8" || ms("tool") != "tsc" {
        bad(format!("verdicts.json: unsupported format {} / encoding {:?} / tool {:?}", m["format"], ms("encoding"), ms("tool")));
    }
    for (key, file, what) in [("cases_sha256", &i.cases, "other cases"), ("runner_sha256", &i.runner, "another runner"), ("package_lock_sha256", &i.lock, "another package-lock.json")] {
        if ms(key) != sum(file) {
            bad(format!("verdicts.json was made from {what} ({key} {}, file {})", ms(key), sum(file)));
        }
    }
    // Tool drift: the verdicts, the lockfile and the manifest are each compared with the values written down above, not
    // only with each other.
    let e = &lock["packages"][format!("node_modules/{TOOL_PACKAGE}")];
    let (lv, li) = (e["version"].as_str().unwrap_or(""), e["integrity"].as_str().unwrap_or(""));
    if ms("package") != TOOL_PACKAGE || ms("version") != TOOL_VERSION || lv != TOOL_VERSION {
        bad(format!("tool drift: verdicts have {} {}, package-lock.json has {lv:?}, the replay expects {TOOL_PACKAGE} {TOOL_VERSION}", ms("package"), ms("version")));
    }
    let (pin, root_pin) = (manifest["dependencies"][TOOL_PACKAGE].as_str().unwrap_or(""), lock["packages"][""]["dependencies"][TOOL_PACKAGE].as_str().unwrap_or(""));
    if pin != TOOL_VERSION || root_pin != TOOL_VERSION {
        bad(format!("package.json pins {TOOL_PACKAGE} {pin:?} and package-lock.json's root {root_pin:?}, the replay expects exactly {TOOL_VERSION:?}"));
    }
    if ms("integrity") != TOOL_INTEGRITY || li != TOOL_INTEGRITY {
        bad(format!("integrity drift: verdicts have {:?}, package-lock.json has {li:?}, the replay expects {TOOL_INTEGRITY:?}", ms("integrity")));
    }
    let args: Vec<&str> = m["arguments"].as_array().map_or(vec![], |a| a.iter().map(|x| x.as_str().unwrap_or("")).collect());
    if args != TOOL_ARGUMENTS {
        bad(format!("verdicts.json was made with the tsc arguments {args:?}, the replay expects {TOOL_ARGUMENTS:?}"));
    }
    for (name, p) in lock["packages"].as_object().into_iter().flatten() {
        if name.starts_with("node_modules/@typescript/typescript-") && p["version"].as_str() != Some(TOOL_VERSION) {
            bad(format!("package-lock.json: {name} is {}, not {TOOL_VERSION}", p["version"]));
        }
    }

    let mut by_id: HashMap<String, Verdict> = HashMap::new();
    for r in vf["results"].as_array().into_iter().flatten() {
        let id = r["id"].as_str().unwrap_or("").to_string();
        if by_id.insert(id.clone(), verdict_of(r)).is_some() {
            bad(format!("verdicts.json: duplicate id {id}"));
        }
    }
    if records.is_empty() {
        bad("cases.jsonl holds no cases: an empty oracle checks nothing".into());
    }
    let mut seen = HashSet::new();
    for c in &records {
        let id = &c.id;
        if !seen.insert(id.clone()) || id.is_empty() {
            bad(format!("cases.jsonl: empty or duplicate id {id:?}"));
        }
        if c.grammar != "typescript" && c.grammar != "tsx" {
            bad(format!("{id}: grammar must be typescript or tsx, got {:?}", c.grammar));
        }
        if c.sha256 != sum(c.source.as_bytes()) {
            bad(format!("{id}: sha256 does not match source"));
        }
        for e in &c.expect {
            if let Err(err) = parse_expect(e) {
                bad(format!("{id}: {err}"));
            }
        }
        let Some(v) = by_id.get(id) else {
            bad(format!("{id}: no verdict"));
            continue;
        };
        if v.sha256 != c.sha256 || v.grammar != c.grammar {
            bad(format!("{id}: verdict made from other bytes or another grammar"));
        }
        let syntax = v.verdict == "syntax";
        match v.verdict.as_str() {
            "accept" if !v.codes.is_empty() || v.at.is_some() => bad(format!("{id}: an accept verdict carries diagnostics")),
            "accept" => {}
            "syntax" => {
                if v.codes.is_empty() || v.at.is_none_or(|a| a < 0 || a as usize > c.source.len()) {
                    bad(format!("{id}: a syntax verdict needs diagnostics and a position inside the source"));
                }
                for code in v.codes.iter().filter(|&&x| !(1..=99999).contains(&x)) {
                    bad(format!("{id}: diagnostic code {code} is not a small positive integer"));
                }
            }
            other => bad(format!("{id}: unknown verdict {other:?}")),
        }
        // accept: expect names the deepest node's kind; syntax: expect names the exact ERROR / MISSING node.
        for e in &c.expect {
            if let Ok((_, _, kind)) = parse_expect(e) {
                if problem_expect(&kind) != syntax {
                    bad(format!("{id}: expect {e} does not fit a {} verdict (ERROR and MISSING:kind entries fit syntax cases only)", v.verdict));
                }
            }
        }
        if c.error_at.is_some() != syntax {
            bad(format!("{id}: errorAt is required for, and only fits, a syntax verdict (verdict {})", v.verdict));
        }
        if let (Some(ea), Some(at)) = (c.error_at, v.at) {
            if ea < 0 || ea as usize > c.source.len() {
                bad(format!("{id}: errorAt {ea} is outside the source ({} bytes)", c.source.len()));
            }
            // errorAt is tsc's first diagnostic unless the case says why it is another position.
            if (ea != at) != !c.reason.is_empty() {
                bad(format!("{id}: errorAt {ea}, tsc's first diagnostic {at}: a reason is required exactly when they differ"));
            }
        }
        if c.error_at.is_none() && !c.reason.is_empty() {
            bad(format!("{id}: a reason only fits a syntax case with its own errorAt"));
        }
    }
    for id in by_id.keys().filter(|id| !seen.contains(*id)) {
        bad(format!("verdicts.json has {id}, which cases.jsonl does not"));
    }
    problems.sort();
    Ok((records, by_id, problems))
}

// ---- the replay ----

#[test]
fn replay_verdicts_against_both_grammars() {
    let (cases, verdicts, problems) = load(&read_inputs()).unwrap_or_else(|e| panic!("{e}"));
    assert!(problems.is_empty(), "INCONSISTENT INPUTS:\n  {}", problems.join("\n  "));
    let show_tree = std::env::var_os("ORACLE_TREE").is_some();
    let (mut differ, mut tally) = (vec![], BTreeMap::<String, usize>::new());
    for c in &cases {
        let (nodes, r) = judge(&c.grammar, &c.source);
        let v = &verdicts[&c.id].verdict;
        let diffs = check(c, v, &nodes, &r);
        let status = if diffs.is_empty() { "ok" } else { "DIFF" };
        differ.extend(diffs.into_iter().map(|d| format!("{}: {d}", c.id)));
        *tally.entry(format!("{} {v} {status}", c.grammar)).or_default() += 1;
        println!("{status:<4} {v:<6} {:<10} {}  {r}", c.grammar, c.id);
        if show_tree {
            for n in &nodes {
                println!("     {:1$}{2} {3}-{4}", "", 2 * n.depth, n.kind, n.start, n.end);
            }
        }
    }
    println!("\n{} cases:{}", cases.len(), tally.iter().map(|(k, n)| format!(" [{k} {n}]")).collect::<String>());
    assert!(differ.is_empty(), "RESULTS DIFFER:\n  {}", differ.join("\n  "));
}

// ---- self-tests of the judging logic (ported from the former Go replay) ----

fn parse(grammar: &str, src: &str) -> (Vec<N>, Report) {
    judge(grammar, src)
}

fn case(src: &str, error_at: Option<i64>, expect: &[&str]) -> Case {
    Case { source: src.into(), error_at, expect: expect.iter().map(|s| s.to_string()).collect(), ..Case::default() }
}

#[test]
fn clean_tree_and_expect() {
    let src = "f<T>(x)";
    let (nodes, r) = parse("typescript", src);
    assert!(r.clean(), "want a clean tree, got {r}");
    assert_eq!(deepest(&nodes, 2, 3), "type_identifier");
    assert!(check(&case(src, None, &["2-3:type_identifier"]), "accept", &nodes, &r).is_empty());
    assert_eq!(check(&case(src, None, &["2-3:identifier"]), "accept", &nodes, &r).len(), 1, "a flipped expectation must differ");
}

#[test]
fn anonymous_kind_in_expect() {
    // Anonymous tokens (keywords, punctuation) are nodes too: an expect entry can name them.
    let (nodes, r) = parse("typescript", "a = b;");
    assert!(r.clean(), "want a clean tree, got {r}");
    assert_eq!(deepest(&nodes, 2, 3), "=");
}

#[test]
fn accepted_and_error_is_refused() {
    let (nodes, r) = parse("typescript", "let x = ;");
    assert!(r.has_error(), "want an error tree, got {r}");
    let d = check(&case("let x = ;", None, &[]), "accept", &nodes, &r);
    assert!(d.len() == 1 && d[0].contains("accepted by tsc but the tree has an error"), "{d:?}");
}

#[test]
fn grammars_differ() {
    // <div>a</div> is JSX in tsx and an error in typescript (a type assertion without an operand).
    assert!(parse("tsx", "const x = <div>a</div>;").1.clean(), "tsx must parse JSX");
    assert!(parse("typescript", "const x = <div>a</div>;").1.has_error(), "typescript must not parse JSX");
}

#[test]
fn syntax_position() {
    let src = "let x = ;";
    let (nodes, r) = parse("typescript", src);
    assert!(r.has_error(), "want an error tree, got {r}");
    let at = |n| check(&case(src, Some(n), &[]), "syntax", &nodes, &r);
    assert!(at(8).is_empty(), "errorAt 8 (the ';' tsc names) should hold");
    assert_eq!(at(0).len(), 1, "errorAt 0 is before every problem node");
    let (cn, cr) = parse("typescript", "let x = 1;");
    assert_eq!(check(&case("let x = 1;", Some(8), &[]), "syntax", &cn, &cr).len(), 1, "a clean tree for a syntax verdict must differ");
}

fn err_node(start: usize, end: usize) -> N {
    N { kind: "ERROR".into(), start, end, depth: 0, leaf: true, err: true, missing: false }
}

#[test]
fn error_at_across_whitespace() {
    // ERROR ends at 9, tsc names the next token at 10: only whitespace in between.
    let nodes = [err_node(2, 9)];
    assert!(error_at_holds(&nodes, b"{ using = ; }", 10), "whitespace between the ERROR end and the offset must be tolerated");
    assert!(!error_at_holds(&nodes, b"{ using =x; }", 10), "a non-whitespace byte in between must not be tolerated");
}

#[test]
fn coverage_and_zero_width() {
    let src = b"a  ;";
    let leaf = |k: &str, s, e| N { kind: k.into(), start: s, end: e, depth: 1, leaf: true, err: false, missing: false };
    let root = || N { kind: "program".into(), start: 0, end: 4, depth: 0, leaf: false, err: false, missing: false };
    assert!(analyze(&[root(), leaf("identifier", 0, 1), leaf(";", 3, 4)], false, src).clean(), "whitespace gaps are covered");
    let r = analyze(&[root(), leaf("identifier", 0, 1)], false, src);
    assert!(r.first_uncovered == Some(3) && !r.clean(), "the uncovered ';' must be found: {r:?}");
    let r = analyze(&[root(), leaf("identifier", 0, 1), leaf("x", 1, 1), leaf(";", 3, 4)], false, src);
    assert!(r.zero_width == 1 && !r.clean(), "a zero-width node must be reported: {r:?}");
    let mut miss = leaf(")", 1, 1);
    miss.missing = true;
    let r = analyze(&[root(), leaf("identifier", 0, 1), miss, leaf(";", 3, 4)], true, src);
    assert!(r.missing == 1 && r.zero_width == 0 && r.has_error(), "a MISSING node counts once, as missing: {r:?}");
}

#[test]
fn parse_expect_rules() {
    for bad in ["", "3-9", "9-3:x", "a-b:x", "3-9:", "-1-4:x"] {
        assert!(parse_expect(bad).is_err(), "{bad:?} should be rejected");
    }
    assert_eq!(parse_expect("3-9:property_identifier"), Ok((3, 9, "property_identifier".to_string())));
    assert_eq!(parse_expect("7-10:out").unwrap().2, "out", "an anonymous kind must parse");
}

#[test]
fn wide_error_does_not_hold_a_well_formed_token() {
    // tsc: TS1359 at byte 11 (the extends), then TS1110 at the end. The grammar keeps extends as a well-formed
    // constraint keyword inside one wide ERROR [0,28): that ERROR must not make a complaint about extends agree.
    let src = "type A<out extends string> =";
    let (nodes, r) = parse("typescript", src);
    assert!(r.has_error(), "want an error tree, got {r}");
    assert!(!error_at_holds(&nodes, src.as_bytes(), 11), "errorAt 11 lies inside a well-formed token of a wide ERROR");
    assert!(error_at_holds(&nodes, src.as_bytes(), 28), "errorAt 28 (the missing right-hand side) must hold");
    // An ERROR that is exactly the offending token is still the error at that token.
    let (nodes, r) = parse("tsx", "<p>></p>");
    assert!(error_at_holds(&nodes, b"<p>></p>", 3), "an ERROR that is the token itself must hold ({r})");
}

#[test]
fn exact_problem_node() {
    let src = "let x: Foo<;";
    let (nodes, r) = parse("typescript", src);
    assert!(check(&case(src, Some(11), &["10-11:ERROR"]), "syntax", &nodes, &r).is_empty(), "the exact ERROR [10,11) must hold");
    assert_eq!(check(&case(src, Some(11), &["0-11:ERROR"]), "syntax", &nodes, &r).len(), 1, "another range must differ");
    let jsx = "<p>{a && }</p>";
    let (tn, tr) = parse("tsx", jsx);
    assert!(check(&case(jsx, Some(9), &["8-8:MISSING:identifier"]), "syntax", &tn, &tr).is_empty(), "the MISSING identifier must hold");
    assert_eq!(check(&case(jsx, Some(9), &["8-8:MISSING:expression"]), "syntax", &tn, &tr).len(), 1, "another MISSING kind must differ");
    assert!(problem_expect("ERROR") && problem_expect("MISSING:)") && !problem_expect("MISSING:") && !problem_expect("identifier"));
}

#[test]
fn exact_assertion_is_never_a_substitute_for_error_at() {
    // type A<out extends string> =: tsc reports TS1359 at the extends (byte 11) and TS1110 at the end (byte 28). The
    // grammar reads extends normally inside one ERROR [0,28). Asserting that ERROR does not turn byte 11 into an
    // agreement: the assertion shows the recovery node exists, not that extends was read as an error.
    let src = "type A<out extends string> =";
    let (nodes, r) = parse("typescript", src);
    let d = check(&case(src, Some(11), &["0-28:ERROR"]), "syntax", &nodes, &r);
    assert!(d.len() == 1 && d[0].contains("no ERROR or MISSING node holds byte 11"), "{d:?}");
    assert!(check(&case(src, Some(28), &["0-28:ERROR"]), "syntax", &nodes, &r).is_empty(), "errorAt 28 with the true assertion must pass");
    assert_eq!(check(&case(src, Some(28), &["0-11:ERROR"]), "syntax", &nodes, &r).len(), 1, "a false assertion must differ");
    // Unclosed JSX <p>x: tsc's first diagnostic is the tag name (byte 1, TS17008), the later one is the end (byte 4,
    // TS1005). The grammar keeps p inside one ERROR [0,4): errorAt 1 is refused with or without an assertion.
    let (jn, jr) = parse("tsx", "<p>x");
    assert_eq!(check(&case("<p>x", Some(1), &["0-4:ERROR"]), "syntax", &jn, &jr).len(), 1, "errorAt 1 stays refused");
    assert!(check(&case("<p>x", Some(4), &["0-4:ERROR"]), "syntax", &jn, &jr).is_empty(), "errorAt 4 must pass");
}

// ---- self-tests of the input rules ----

const OK: &str = r#"{"id":"a","sha256":"x","source":"1","grammar":"typescript"}"#;

fn rec(extra: &str) -> String {
    format!("{{\"id\":\"a\",\"sha256\":\"x\",\"source\":\"1\",\"grammar\":\"typescript\"{extra}}}\n")
}

#[test]
fn parse_cases_refuses_malformed_lines() {
    assert_eq!(parse_cases(format!("{OK}\n\n{OK}\n").as_bytes()).unwrap().len(), 2, "two records and a blank line");
    for (name, input) in [
        ("null", "null\n".to_string()),
        ("stray bracket", format!("{OK}\n]\n")),
        ("trailing garbage", format!("{OK} x\n")),
        ("two on one line", format!("{OK}{OK}\n")),
        ("an array", "[]\n".into()),
        ("a record as an array", r#"["a","x","1","typescript"]"#.to_string() + "\n"),
        ("unknown field", "{\"id\":\"a\",\"foo\":1}\n".into()),
        ("not json", "{\n".into()),
    ] {
        assert!(parse_cases(input.as_bytes()).is_err(), "{name} must be refused");
    }
}

#[test]
fn parse_cases_rules_match_runner() {
    let src = |s: &str| format!("{{\"id\":\"a\",\"sha256\":\"x\",\"source\":\"{s}\",\"grammar\":\"typescript\"}}\n");
    let ok = |name: &str, input: &str| assert!(parse_cases(input.as_bytes()).is_ok(), "{name} must be accepted");
    let refused = |name: &str, input: &str| assert!(parse_cases(input.as_bytes()).is_err(), "{name} must be refused");
    ok("a record", &src("x"));
    ok("a valid surrogate pair", &src(r"😀"));
    ok("an escaped backslash before text that looks like an escape", &src(r"\\ud800"));
    refused("an unpaired high surrogate", &src(r"\ud800"));
    refused("an unpaired low surrogate", &src(r"\uDC00"));
    refused("a high surrogate followed by a non-surrogate", &src(r"\ud800\u0041"));
    refused("a leading BOM written as an escape", &src(r"﻿x"));
    refused("a leading BOM as bytes", &src("\u{feff}x"));
    for (name, input) in [
        ("source null", r#"{"id":"a","sha256":"x","source":null,"grammar":"typescript"}"#),
        ("source missing", r#"{"id":"a","sha256":"x","grammar":"typescript"}"#),
        ("source a number", r#"{"id":"a","sha256":"x","source":1,"grammar":"typescript"}"#),
        ("a field name in another case", r#"{"id":"a","sha256":"x","SOURCE":"1","grammar":"typescript"}"#),
        ("sha256 null", r#"{"id":"a","sha256":null,"source":"1","grammar":"typescript"}"#),
    ] {
        refused(name, &format!("{input}\n"));
    }
    for (name, extra) in [
        ("expect null", r#","expect":null"#),
        ("expect with a number", r#","expect":[1]"#),
        ("expect with a null", r#","expect":[null]"#),
        ("expect a null element", r#","expect":["1-2:x",null]"#),
        ("errorAt a string", r#","errorAt":"1""#),
        ("errorAt null", r#","errorAt":null"#),
        ("errorAt 0.0", r#","errorAt":0.0"#),
        ("errorAt 0e0", r#","errorAt":0e0"#),
        ("errorAt 1e1", r#","errorAt":1e1"#),
        ("errorAt 01", r#","errorAt":01"#),
        ("reason null", r#","reason":null"#),
    ] {
        refused(name, &rec(extra));
    }
    for (name, extra) in [("errorAt 0", r#","errorAt":0"#), ("errorAt 12", r#","errorAt":12"#), ("empty expect", r#","expect":[]"#)] {
        assert_eq!(parse_cases(rec(extra).as_bytes()).unwrap().len(), 1, "{name} must be accepted");
    }
    // blank lines: space, tab and CR only (the runner's rule); NEL and U+FEFF lines are not blank
    ok("blank lines of space, tab, CR", &format!(" \t\r\n\r\n{}\n \n", src("x").trim_end()));
    refused("a NEL line", &format!("\u{85}\n{}", src("x")));
    refused("a BOM line", &format!("\u{feff}\n{}", src("x")));
    // line numbers count every physical line, blank ones included
    assert!(parse_cases(b"\n\nnull\n").unwrap_err().contains("line 3"));
    // a raw 0x80 byte inside a string is invalid UTF-8: refused, not turned into U+FFFD
    let e = parse_cases(b"{\"id\":\"a\",\"sha256\":\"x\",\"source\":\"void \x80;\",\"grammar\":\"typescript\"}\n").unwrap_err();
    assert!(e.contains("UTF-8"), "{e}");
    assert!(parse_cases("{\"id\":\"a\",\"sha256\":\"x\",\"source\":\"한글😀\",\"grammar\":\"typescript\"}\n".as_bytes()).is_ok());
}

/// The committed oracle files with one of them edited.
fn edited(file: &str, edit: impl FnOnce(String) -> String) -> Inputs {
    let mut i = read_inputs();
    let slot = match file {
        "cases.jsonl" => &mut i.cases,
        "verdicts.json" => &mut i.verdicts,
        "run.mjs" => &mut i.runner,
        "package.json" => &mut i.manifest,
        _ => &mut i.lock,
    };
    *slot = edit(String::from_utf8(std::mem::take(slot)).unwrap()).into_bytes();
    i
}

fn replace_first(from: &'static str, to: String) -> impl FnOnce(String) -> String {
    move |s| {
        assert!(s.contains(from), "test setup: {from:?} not found");
        s.replacen(from, &to, 1)
    }
}

fn problems_of(i: &Inputs) -> String {
    load(i).unwrap_or_else(|e| panic!("want a named problem, got the error {e}")).2.join("\n")
}

/// load on a copy of the committed oracle with one thing broken at a time; every problem must be named (the substring)
/// so that a mutation cannot be caught by an unrelated check.
#[test]
fn load_refuses_inconsistent_inputs() {
    let (_, _, p) = load(&read_inputs()).unwrap();
    assert!(p.is_empty(), "the committed oracle must be consistent: {p:?}");
    let first_hash = {
        let b = String::from_utf8(read_inputs().cases).unwrap();
        b.split_once("\"sha256\":\"").unwrap().1.split('"').next().unwrap().to_string()
    };
    let (ts_lock, ts_pkg) = ("\"node_modules/typescript\": {\n      \"version\": \"7.0.2\"", "\"typescript\": \"7.0.2\"");
    // the same wrong integrity in the lock and in the verdicts, as a consistent-looking drift
    let mut agreed = edited("package-lock.json", |s| s.replace("sha512-8FYau96o", "sha512-8FYau96p"));
    agreed.verdicts = String::from_utf8(agreed.verdicts).unwrap().replace("sha512-8FYau96o", "sha512-8FYau96p").into_bytes();
    let cases = [
        ("a sha256 corrupted", edited("cases.jsonl", |s| s.replacen(&first_hash, &"0".repeat(64), 1)), "sha256 does not match source"),
        ("another runner", edited("run.mjs", |s| s + "// changed\n"), "another runner"),
        ("another case set", edited("cases.jsonl", |s| s + "\n"), "other cases"),
        ("lock says another version", edited("package-lock.json", replace_first(ts_lock, ts_lock.replace("7.0.2", "7.0.3"))), "tool drift"),
        ("manifest is a range, not the exact pin", edited("package.json", replace_first(ts_pkg, "\"typescript\": \">=7.0.2 <7.0.3\"".into())), "package.json pins"),
        ("manifest says another version", edited("package.json", replace_first(ts_pkg, "\"typescript\": \"7.0.3\"".into())), "package.json pins"),
        ("integrity changed in lock and verdicts alike", agreed, "integrity drift"),
        ("verdicts made without --noCheck", edited("verdicts.json", replace_first("\"--noCheck\",", String::new())), "tsc arguments"),
        ("no cases", edited("cases.jsonl", |_| String::new()), "no cases"),
    ];
    for (name, inputs, want) in cases {
        let p = problems_of(&inputs);
        assert!(p.contains(want), "{name}: want a problem containing {want:?}, got {p}");
    }
    // malformed records are errors, not silently ignored
    for (name, tail) in [("null", "null\n"), ("stray bracket", "]\n"), ("trailing garbage", "{\"id\":\"z\"} x\n")] {
        assert!(load(&edited("cases.jsonl", |s| s + tail)).is_err(), "{name}: a malformed record must be an error");
    }
}

#[test]
fn load_refuses_invalid_diagnostic_codes() {
    for (name, repl) in [("zero", "0"), ("null", "null"), ("too large", "100000"), ("negative", "-5")] {
        let p = problems_of(&edited("verdicts.json", replace_first("\n    1139\n", format!("\n    {repl}\n"))));
        assert!(p.contains("small positive integer"), "{name}: a diagnostic code of {repl} must be refused, got {p}");
    }
}
