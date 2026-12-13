//! Route coverage for the NSFW gate (issues #8 / #101).
//!
//! Every GET handler that reaches posts or stories must apply the shared NSFW
//! gate (`api::feed::filter`), itself or through a helper it calls. Routes
//! are discovered from the source at test time, so a new post-returning
//! route fails here until it is gated or listed in `NOT_A_FEED` with a
//! reason.
//!
//! This is a source-level check: it proves the gate is wired into each
//! handler, not that a particular post is dropped. Per-path behaviour
//! (native / at-origin / ap-origin; label / text / tag) is covered by the
//! gate tests in `feed/filter.rs`, `stories.rs` and `appview/endpoints.rs`.

use std::path::{Path, PathBuf};

/// GET routes that reach post/story storage but are not feeds, so the gate
/// does not apply. Each carries a reason.
const NOT_A_FEED: &[(&str, &str)] = &[
    ("/api/account/export", "the requester's own archive download"),
    ("/api/events", "calendar events, not posts"),
    ("/api/events/my-rsvps", "the requester's own RSVPs"),
    ("/api/profile/{username}/wall", "profile wall messages, not a feed"),
    ("/api/stories/archive/media", "media of one archived story, by URI"),
    ("/api/vault", "the signed-in user's own imported-media picker"),
    ("/api/events/sources", "event source tabs; reads author names only"),
    ("/@{username}/outbox", "ActivityPub federation outbox, not an in-app feed"),
    ("/users/{username}/outbox", "ActivityPub federation outbox, not an in-app feed"),
    ("/actors/{username}/outbox", "ActivityPub federation outbox, not an in-app feed"),
];

/// Post/story storage tables and feed/story response types.
const POST_TABLES: &[&str] = &["appview_posts", "posts", "appview_stories"];
const POST_TYPE_MARKERS: &[&str] = &["FeedResponse", "FeedItem", "StoryItem", "postView"];
/// Selected columns that mean a body returns post/story content (not a
/// count, vote tally or author lookup).
const CONTENT_COLUMNS: &[&str] = &["text", "content", "media", "STORY_COLUMNS", "*"];

/// A body that reads post/story content, or names a feed/story response
/// type.
fn returns_posts(body: &str) -> bool {
    let content_read = POST_TABLES.iter().any(|t| {
        body.match_indices(&format!("FROM {t}")).any(|(at, _)| {
            body[..at].rfind("SELECT").is_some_and(|s| {
                let cols = &body[s..at];
                CONTENT_COLUMNS.iter().any(|c| cols.contains(c)) && !cols.contains("COUNT(")
            })
        })
    });
    content_read || POST_TYPE_MARKERS.iter().any(|m| body.contains(m))
}

/// Calls that apply the shared gate.
const GATES: &[&str] = &[
    "apply_nsfw_policy",
    "retain_story_nsfw_pref",
    "is_nsfw_content",
    "retain_public_posts",
    "apply_comment_nsfw_policy",
    "apply_query_nsfw_policy",
];

/// Helper depth followed from a handler before it counts as ungated.
const MAX_DEPTH: usize = 3;

/// One function definition: name, the type whose `impl` encloses it
/// (a method), and its body.
struct Def {
    name: String,
    typ: Option<String>,
    body: String,
}

type Defs = Vec<Def>;

fn src_files() -> Vec<PathBuf> {
    let mut out = Vec::new();
    walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut out);
    out.sort();
    out
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("read src dir") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            walk(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Every function with a body in `src`, in file order.
fn all_fn_bodies() -> Defs {
    let mut out: Defs = Vec::new();
    for path in src_files() {
        let src = std::fs::read_to_string(&path).expect("read source");
        let b = src.as_bytes();
        // `(body-open, body-close, type)` of each `impl` block.
        let mut impls: Vec<(usize, usize, Option<String>)> = Vec::new();
        for (typ, open) in block_headers(&src, "impl") {
            impls.push((open, matching_brace(b, open).unwrap_or(b.len() - 1), typ));
        }
        for (_, open) in block_headers(&src, "fn") {
            let Some(close) = matching_brace(b, open) else { continue };
            let typ = impls
                .iter()
                .filter(|(i, c, _)| *i < open && open < *c)
                .map(|(_, _, t)| t.clone())
                .last();
            out.push(Def { name: name_at(&src, open - 1, "fn "), typ: typ.flatten(), body: src[open..=close].to_string() });
        }
    }
    out
}

/// `(impl type, body-open index)` of every `impl … {` block, and
/// `((), body-open index)` of every `fn … {` definition. A header without
/// a body (trait declaration) is skipped.
fn block_headers(src: &str, kind: &str) -> Vec<(Option<String>, usize)> {
    let b = src.as_bytes();
    let needle = format!("{kind} ");
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(p) = src[from..].find(&needle) {
        let at = from + p;
        from = at + needle.len();
        let is_word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
        if !(at == 0 || !is_word(b[at - 1])) || b.get(at + needle.len()).is_some_and(|c| !is_word(*c)) {
            continue;
        }
        let Some(open) = body_open_brace(b, at + needle.len()) else { continue };
        if src[at..open].contains(';') {
            continue;
        }
        let typ = (kind == "impl").then(|| impl_type(&src[at..open])).flatten();
        out.push((typ, open));
    }
    out
}

/// The type an `impl` header implements: `impl Trait for Type` → `Type`.
fn impl_type(header: &str) -> Option<String> {
    let words: Vec<&str> = header.split_whitespace().collect();
    let tail: Vec<&str> = match words.iter().rposition(|w| *w == "for") {
        Some(at) => words[at + 1..].to_vec(),
        None => words[1..].to_vec(),
    };
    Some(tail.join(" ").split(['<', '>', ' ', ':']).next().unwrap_or("").to_string())
}

/// Name of the `fn` whose body opens at `open`.
fn name_at(src: &str, open: usize, needle: &str) -> String {
    let head = &src[..open];
    let at = head.rfind(needle).expect("fn keyword") + needle.len();
    src[at..].split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).next().unwrap_or("").to_string()
}


/// If a comment or string literal starts at `i`, the index just past it.
fn skip_token(b: &[u8], i: usize) -> Option<usize> {
    if b[i] == b'/' && b.get(i + 1) == Some(&b'/') {
        return Some(b[i..].iter().position(|c| *c == b'\n').map_or(b.len(), |p| i + p));
    }
    if b[i] == b'/' && b.get(i + 1) == Some(&b'*') {
        let mut j = i + 2;
        while j + 1 < b.len() && !(b[j] == b'*' && b[j + 1] == b'/') {
            j += 1;
        }
        return Some((j + 2).min(b.len()));
    }
    if b[i] != b'"' {
        return None;
    }
    // Raw string `r#"..."#`: the opening hashes precede the quote.
    let hashes = b[..i].iter().rev().take_while(|c| **c == b'#').count();
    let is_raw = hashes > 0 && i > hashes && b[i - hashes - 1] == b'r';
    let mut j = i + 1;
    if is_raw {
        while j + hashes < b.len() && !(b[j] == b'"' && b[j + 1..=j + hashes].iter().all(|c| *c == b'#')) {
            j += 1;
        }
        return Some(j + 1 + hashes);
    }
    while j < b.len() && (b[j] != b'"' || b[j - 1] == b'\\') {
        j += 1;
    }
    Some((j + 1).min(b.len()))
}

/// Index of the `{` opening a fn body: the first one after the name that
/// is not inside a string literal or comment.
fn body_open_brace(b: &[u8], from: usize) -> Option<usize> {
    let mut i = from;
    while i < b.len() {
        match skip_token(b, i) {
            Some(next) => i = next,
            None => {
                if b[i] == b'{' {
                    return Some(i);
                }
                i += 1;
            }
        }
    }
    None
}

/// Index of the `}` matching the brace at `open`, ignoring braces inside
/// string literals and comments. `None` when the file ends first.
fn matching_brace(b: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = open;
    while i < b.len() {
        match skip_token(b, i) {
            Some(next) => i = next,
            None => {
                if b[i] == b'{' {
                    depth += 1;
                } else if b[i] == b'}' {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                i += 1;
            }
        }
    }
    None
}

/// GET routes registered as `.route("<path>", get(<handler>))`.
fn discover_routes() -> Vec<(String, String)> {
    let route_re = regex::Regex::new(
        r#"\.route\(\s*"([^"]+)"\s*,\s*(?:axum::routing::)?get\(\s*([A-Za-z_][A-Za-z0-9_:]*)\s*\)"#,
    )
    .expect("route regex");
    let mut out = Vec::new();
    for path in src_files() {
        let src = std::fs::read_to_string(&path).expect("read source");
        for cap in route_re.captures_iter(&src) {
            let handler = cap[2].rsplit("::").next().expect("handler name").to_string();
            out.push((cap[1].to_string(), handler));
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Paths called as `path(` in a body (`Type::method`, `method`).
fn callees(body: &str) -> Vec<String> {
    let re = regex::Regex::new(r"([A-Za-z_][A-Za-z0-9_:]*)\s*\(").expect("callee regex");
    let mut names: Vec<String> = re.captures_iter(body).map(|c| c[1].to_string()).collect();
    names.sort();
    names.dedup();
    names
}

/// Definitions a call path may refer to: `Type::method` resolves to the
/// methods of that type, a bare `name` to free functions (or every
/// definition when none is free).
fn resolve<'a>(defs: &'a Defs, path: &str) -> Vec<&'a Def> {
    let (qual, name) = path.rsplit_once("::").map_or((None, path), |(q, n)| (Some(q), n));
    let same_name = |d: &&Def| d.name == name;
    match qual {
        Some(t) => defs.iter().filter(move |d| same_name(d) && d.typ.as_deref() == Some(t)).collect(),
        None => {
            let free: Vec<&Def> = defs.iter().filter(|d| same_name(d) && d.typ.is_none()).collect();
            if free.is_empty() { defs.iter().filter(same_name).collect() } else { free }
        }
    }
}

/// Whether a definition of `path` (or, down the call chain, a function
/// it calls) satisfies `pred`.
fn reaches(defs: &Defs, path: &str, depth: usize, pred: &dyn Fn(&str) -> bool) -> bool {
    resolve(defs, path).iter().any(|d| {
        pred(&d.body)
            || (depth < MAX_DEPTH
                && callees(&d.body).iter().any(|c| c != path && reaches(defs, c, depth + 1, pred)))
    })
}


#[test]
fn every_post_returning_get_handler_applies_the_nsfw_gate() {
    let bodies = all_fn_bodies();
    let routes = discover_routes();
    assert!(routes.len() > 50, "only {} routes discovered", routes.len());

    let exists = |p: &str| routes.iter().any(|(path, _)| path == p);
    let stale: Vec<&str> = NOT_A_FEED.iter().filter(|(p, _)| !exists(p)).map(|(p, _)| *p).collect();
    assert!(stale.is_empty(), "NOT_A_FEED lists routes that no longer exist: {stale:?}");

    let mut feed_routes = 0;
    let mut ungated = Vec::new();
    for (path, handler) in &routes {
        if NOT_A_FEED.iter().any(|(p, _)| p == path) {
            continue;
        }
        let post = reaches(&bodies, handler, 0, &returns_posts);
        if !post {
            continue;
        }
        feed_routes += 1;
        let gated = reaches(&bodies, handler, 0, &|b| GATES.iter().any(|g| b.contains(g)));
        if !gated {
            ungated.push(format!("{path} -> {handler}"));
        }
    }

    // Guards against an over-permissive discovery rule.
    assert!(feed_routes >= 10, "only {feed_routes} post-returning routes found");
    assert!(
        ungated.is_empty(),
        "post-returning GET handlers without the NSFW gate (gate them, or list in NOT_A_FEED with a reason): {ungated:#?}"
    );
}
