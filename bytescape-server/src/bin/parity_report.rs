//! `parity_report` — render `capabilities.toml` against cargo-test output.
//!
//! Usage:
//! ```text
//! parity_report --manifest capabilities.toml --test-log capability-tests.log \
//!     [--smoke-log smoke.log] [--out-json parity-report.json] \
//!     [--out-md parity-report.md] [--build-id ID]
//! ```
//!
//! Status per case (single source of truth):
//! - `not-run`: no `test_module`; module absent from log; smoke case without
//!   a `SMOKE <key>: PASS` sentinel in `--smoke-log`.
//! - `fail` / `pass` / `skip`: from the log (`FAILED`, `... ok`, `ignored`)
//!   matched by rule 3 of the manifest's `capabilities.toml` expansion note:
//!   function name contains `<key with - → _>` AND the module path's last
//!   segment equals `test_module`.
//! - smoke case: `pass` only when BOTH the internal run passed AND the
//!   external sentinel is present; `fail` if the internal run failed;
//!   otherwise `not-run`. External evidence NEVER converts an unrun case
//!   into a pass.
//!
//! Capability status = worst case (`fail > pass > skip > not-run`).
//! CLI contract: no new dependencies (hand-rolled line-based TOML reader).

use std::collections::BTreeMap;
use std::process::exit;

#[derive(Debug, Clone)]
struct Case {
    key: String,
    identity: String,
    target: String,
    adapter: String,
    test_module: Option<String>,
    skip_reason: Option<String>,
}

#[derive(Debug, Clone)]
struct Capability {
    id: String,
    name: String,
    cases: Vec<Case>,
}

fn unquote(v: &str) -> String {
    let v = v.trim();
    if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
        v[1..v.len() - 1].replace("\\\"", "\"").replace("\\\\", "\\")
    } else {
        v.to_string()
    }
}

/// Line-based reader for the manifest's subset: `[[capability]]`,
/// `[[capability.case]]`, `key = value`. Keys not needed by the report are
/// ignored; a missing `key` on a case is an empty string (never matches).
fn parse_manifest(text: &str) -> Vec<Capability> {
    let mut caps: Vec<Capability> = Vec::new();
    let mut section = String::new(); // "", "capability", "case"
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "[[capability]]" {
            section = "capability".into();
            caps.push(Capability {
                id: String::new(),
                name: String::new(),
                cases: Vec::new(),
            });
            continue;
        }
        if line == "[[capability.case]]" {
            section = "case".into();
            if let Some(cap) = caps.last_mut() {
                cap.cases.push(Case {
                    key: String::new(),
                    identity: String::new(),
                    target: String::new(),
                    adapter: String::new(),
                    test_module: None,
                    skip_reason: None,
                });
            }
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let (k, v) = (k.trim(), unquote(v));
        match (section.as_str(), k) {
            ("capability", "id") => {
                if let Some(c) = caps.last_mut() {
                    c.id = v;
                }
            }
            ("capability", "name") => {
                if let Some(c) = caps.last_mut() {
                    c.name = v;
                }
            }
            ("case", "key") => {
                if let Some(c) = caps.last_mut().and_then(|c| c.cases.last_mut()) {
                    c.key = v;
                }
            }
            ("case", "identity") => {
                if let Some(c) = caps.last_mut().and_then(|c| c.cases.last_mut()) {
                    c.identity = v;
                }
            }
            ("case", "target") => {
                if let Some(c) = caps.last_mut().and_then(|c| c.cases.last_mut()) {
                    c.target = v;
                }
            }
            ("case", "adapter") => {
                if let Some(c) = caps.last_mut().and_then(|c| c.cases.last_mut()) {
                    c.adapter = v;
                }
            }
            ("case", "test_module") => {
                if let Some(c) = caps.last_mut().and_then(|c| c.cases.last_mut()) {
                    c.test_module = Some(v);
                }
            }
            ("case", "skip_reason") => {
                if let Some(c) = caps.last_mut().and_then(|c| c.cases.last_mut()) {
                    c.skip_reason = Some(v);
                }
            }
            _ => {}
        }
    }
    caps
}

/// Parse cargo test lines: `test <module path>::<fn> ... ok|FAILED|ignored`.
/// `test result:` lines are skipped by construction (they start `test result`).
fn parse_log(text: &str) -> BTreeMap<String, &'static str> {
    let mut map = BTreeMap::new();
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("test ") else {
            continue;
        };
        let Some(path_end) = rest.find(" ... ") else {
            continue;
        };
        let path = &rest[..path_end];
        let status = rest[path_end + 5..].trim();
        let status = if status == "ok" {
            "pass"
        } else if status == "FAILED" {
            "fail"
        } else if status.starts_with("ignored") {
            "skip"
        } else {
            continue;
        };
        map.insert(path.to_string(), status);
    }
    map
}

/// Rule 3 match: last module segment == `test_module` AND fn name contains
/// `<key with - → _>`. Among candidates prefer exact suffix over contains.
fn match_test<'a>(
    log: &'a BTreeMap<String, &'static str>,
    test_module: &str,
    key_snake: &str,
) -> Option<&'a str> {
    let mut contains: Option<&str> = None;
    for (path, status) in log {
        let mut segs = path.rsplit("::");
        let Some(fn_name) = segs.next() else {
            continue;
        };
        let Some(module_last) = segs.next() else {
            continue; // no module segment — can't match a test_module
        };
        if module_last != test_module {
            continue;
        }
        if fn_name == key_snake {
            return Some(status);
        }
        if fn_name.contains(key_snake) {
            contains = Some(status);
        }
    }
    contains
}

fn snake(key: &str) -> String {
    key.replace('-', "_")
}

/// Does the smoke log contain the PASS sentinel for this key?
fn smoke_sentinel(smoke_log: &str, key_snake: &str) -> bool {
    smoke_log
        .lines()
        .any(|l| l.contains("SMOKE ") && l.contains(key_snake) && l.contains("PASS"))
}

struct CaseRow {
    key: String,
    identity: String,
    target: String,
    adapter: String,
    test_module: Option<String>,
    internal: &'static str,  // pass|fail|skip|not-run
    external: Option<&'static str>, // Some("pass") | None
    status: &'static str,
    reason: Option<String>,
    failure: Option<String>,
}

/// Index into `summary` (declared pass, fail, skip, not-run).
fn worst(status: &str) -> usize {
    const ORDER: [&str; 4] = ["pass", "fail", "skip", "not-run"];
    ORDER.iter().position(|s| *s == status).unwrap_or(3)
}

fn main() {
    let mut manifest = String::new();
    let mut test_log = String::new();
    let mut smoke_log = String::new();
    let mut out_json = String::new();
    let mut out_md = String::new();
    let mut build_id: Option<String> = None;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let need = |i: usize| -> String {
            args.get(i + 1).cloned().unwrap_or_else(|| {
                eprintln!("missing value for {}", args[i]);
                exit(2);
            })
        };
        match args[i].as_str() {
            "--manifest" => manifest = need(i),
            "--test-log" => test_log = need(i),
            "--smoke-log" => smoke_log = need(i),
            "--out-json" => out_json = need(i),
            "--out-md" => out_md = need(i),
            "--build-id" => build_id = Some(need(i)),
            other => {
                eprintln!("unknown argument: {other}");
                exit(2);
            }
        }
        i += 2;
    }
    if manifest.is_empty() || test_log.is_empty() {
        eprintln!("usage: parity_report --manifest <path> --test-log <path> [--smoke-log <path>] [--out-json <path>] [--out-md <path>] [--build-id <id>]");
        exit(2);
    }

    let manifest_text = std::fs::read_to_string(&manifest)
        .unwrap_or_else(|e| { eprintln!("read manifest: {e}"); exit(2); });
    let log_text = std::fs::read_to_string(&test_log)
        .unwrap_or_else(|e| { eprintln!("read test log: {e}"); exit(2); });
    let smoke_text = if smoke_log.is_empty() {
        String::new()
    } else {
        std::fs::read_to_string(&smoke_log)
            .unwrap_or_else(|e| { eprintln!("read smoke log: {e}"); exit(2); })
    };

    let caps = parse_manifest(&manifest_text);
    let log = parse_log(&log_text);
    let build_id = build_id.or_else(|| std::env::var("CI_PIPELINE_ID").ok()).unwrap_or_default();
    let generated_at = chrono::Utc::now().to_rfc3339();

    let mut rows: Vec<(String, Vec<CaseRow>)> = Vec::new(); // (capability id, rows)
    let mut summary = [0usize; 4]; // pass, fail, skip, not-run (case counts)

    for cap in &caps {
        let mut cap_rows = Vec::new();
        for case in &cap.cases {
            let key_snake = snake(&case.key);
            let is_smoke = case.test_module.as_deref() == Some("capabilities_smoke_tests");

            // Internal result.
            let (internal, internal_failure) = match &case.test_module {
                None => ("not-run", None),
                Some(module) => match match_test(&log, module, &key_snake) {
                    Some("pass") => ("pass", None),
                    Some("fail") => ("fail", Some(format!("test FAILED: {key_snake}"))),
                    Some("skip") => ("skip", None),
                    _ => ("not-run", None),
                },
            };

            // External result (smoke only).
            let external = if is_smoke && smoke_sentinel(&smoke_text, &key_snake) {
                Some("pass")
            } else {
                None
            };

            // Case status.
            let (status, reason, failure) = if case.key.is_empty() || case.test_module.is_none() {
                (
                    "not-run",
                    Some(case.skip_reason.clone().unwrap_or_else(|| "no test_module in manifest".into())),
                    None,
                )
            } else if internal == "fail" {
                ("fail", Some("test failed".into()), internal_failure)
            } else if is_smoke {
                if internal == "pass" && external.is_some() {
                    ("pass", None, None)
                } else if internal == "skip" {
                    ("skip", Some(case.skip_reason.clone().unwrap_or_else(|| "ignored test".into())), None)
                } else {
                    (
                        "not-run",
                        Some(case.skip_reason.clone().unwrap_or_else(|| {
                            "smoke sentinel absent in smoke log (env-gated; NOT-RUN)".into()
                        })),
                        None,
                    )
                }
            } else if internal == "pass" {
                ("pass", None, None)
            } else if internal == "skip" {
                ("skip", Some(case.skip_reason.clone().unwrap_or_else(|| "ignored test".into())), None)
            } else {
                (
                    "not-run",
                    Some(case.skip_reason.clone().unwrap_or_else(|| "test not found in log".into())),
                    None,
                )
            };

            summary[worst(status)] += 1;
            cap_rows.push(CaseRow {
                key: case.key.clone(),
                identity: case.identity.clone(),
                target: case.target.clone(),
                adapter: case.adapter.clone(),
                test_module: case.test_module.clone(),
                internal,
                external,
                status,
                reason,
                failure,
            });
        }
        rows.push((cap.id.clone(), cap_rows));
    }

    let total: usize = summary.iter().sum();

    // ---- JSON ----
    if !out_json.is_empty() {
        let mut s = String::new();
        s.push_str("{\n");
        s.push_str(&format!("  \"build_id\": \"{}\",\n", build_id));
        s.push_str(&format!("  \"generated_at\": \"{}\",\n", generated_at));
        s.push_str("  \"cases\": [\n");
        let mut first = true;
        for (_, cap_rows) in &rows {
            for r in cap_rows {
                if !first {
                    s.push_str(",\n");
                }
                first = false;
                s.push_str(&format!(
                    "    {{\"key\": \"{}\", \"identity\": \"{}\", \"target\": \"{}\", \"adapter\": \"{}\", \"test_module\": {}, \"internal\": \"{}\", \"external\": {}, \"status\": \"{}\", \"failure\": {}, \"reason\": {}}}",
                    r.key, r.identity, r.target, r.adapter,
                    r.test_module.as_ref().map(|m| format!("\"{m}\"")).unwrap_or_else(|| "null".into()),
                    r.internal,
                    r.external.map(|e| format!("\"{e}\"")).unwrap_or_else(|| "null".into()),
                    r.status,
                    r.failure.as_ref().map(|f| format!("\"{}\"", f.replace('"', "'"))).unwrap_or_else(|| "null".into()),
                    r.reason.as_ref().map(|m| format!("\"{}\"", m.replace('"', "'"))).unwrap_or_else(|| "null".into()),
                ));
            }
        }
        s.push_str("\n  ],\n");
        s.push_str(&format!(
            "  \"summary\": {{\"pass\": {}, \"fail\": {}, \"skip\": {}, \"not-run\": {}, \"total\": {}}}\n",
            summary[0], summary[1], summary[2], summary[3], total
        ));
        s.push_str("}\n");
        if let Err(e) = std::fs::write(&out_json, &s) {
            eprintln!("write json: {e}");
            exit(2);
        }
    }

    // ---- Markdown ----
    if !out_md.is_empty() {
        let mut s = String::new();
        s.push_str("# Capability parity report\n\n");
        s.push_str(&format!("- build: `{}`\n", if build_id.is_empty() { "local" } else { &build_id }));
        s.push_str(&format!("- generated: `{generated_at}`\n"));
        s.push_str(&format!(
            "- summary: **{p} pass**, **{f} fail**, **{k} skip**, **{n} not-run** ({t} cases)\n\n",
            p = summary[0], f = summary[1], k = summary[2], n = summary[3], t = total
        ));
        s.push_str("| Capability | Case | Status | Internal | External | Reason |\n");
        s.push_str("|---|---|---|---|---|---|\n");
        for (cap_id, cap_rows) in &rows {
            for r in cap_rows {
                s.push_str(&format!(
                    "| {} | {} | {} | {} | {} | {} |\n",
                    cap_id,
                    r.key,
                    r.status,
                    r.internal,
                    r.external.unwrap_or("-"),
                    r.reason.as_deref().unwrap_or("-").replace('|', "/"),
                ));
            }
        }
        if let Err(e) = std::fs::write(&out_md, &s) {
            eprintln!("write md: {e}");
            exit(2);
        }
    }

    // Exit non-zero on any failure so pipelines gate on real gaps.
    if summary[1] > 0 {
        exit(1);
    }
}
