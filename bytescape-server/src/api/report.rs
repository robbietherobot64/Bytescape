//! Public report intake: `POST /api/report` files a GitHub issue.
//!
//! The endpoint is unauthenticated (it is the public bug-report form) and
//! talks to GitHub with the token from `GITHUB_REPORT_TOKEN`, read at request
//! time. An optional screenshot is uploaded first and embedded in the issue
//! body; if the upload fails the issue is still filed with a failure note.
//!
//! The body format is byte-exact — a pipeline stamps labels off the
//! `- Type:` line, so `build_body` must not drift from the intake contract.

use std::sync::Arc;
use std::sync::LazyLock;
use std::time::Duration;

use async_trait::async_trait;
use axum::{
    extract::{DefaultBodyLimit, Multipart, State},
    http::HeaderMap,
    routing::post,
    Json, Router,
};
use regex::Regex;
use serde_json::{json, Value};

use crate::{error::AppError, AppState};

const GITHUB_API: &str = "https://api.github.com";
const GITHUB_UPLOADS: &str = "https://uploads.github.com";
const ISSUE_REPO_OWNER: &str = "robbietherobot64";
const ISSUE_REPO_NAME: &str = "Bytescape";
/// Numeric repository id — required by the uploads endpoint query string.
const ISSUE_REPO_ID: u64 = 1165733649;

/// Screenshot cap. The route's body limit is a little above this so the
/// oversize case is rejected with a clear 400 instead of a bare 413.
const MAX_SCREENSHOT_BYTES: usize = 5 * 1024 * 1024;
const REPORT_BODY_LIMIT: usize = 6 * 1024 * 1024;

const GITHUB_UA: &str = "bytescape-server-intake";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/report", post(create))
        .layer(DefaultBodyLimit::max(REPORT_BODY_LIMIT))
}

/// HTTP client for GitHub calls: shared, 20s timeout (issue filing is
/// user-facing; a hung upload should surface as an error, not a stall).
static HTTP: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .expect("reqwest client")
});

// ── handler ─────────────────────────────────────────────────────────────

pub async fn create(
    State(_state): State<AppState>,
    headers: HeaderMap,
    multipart: Multipart,
) -> Result<Json<Value>, AppError> {
    // Validate before checking configuration so a misconfigured deployment
    // still reports input errors precisely, and reports 500 only on filing.
    let submission = parse_submission(&headers, multipart).await?;
    let filer = GitHubFiler::from_env().map_err(AppError::Internal)?;
    file_report(Arc::new(filer), submission).await
}

struct Submission {
    title: String,
    description: String,
    duplicate_check: String,
    kind: IssueKind,
    device: String,
    screenshot: Option<Screenshot>,
}

struct Screenshot {
    filename: String,
    content_type: String,
    bytes: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IssueKind {
    Bug,
    Feature,
}

impl IssueKind {
    /// Value of the `- Type:` line in the issue body.
    fn type_name(self) -> &'static str {
        match self {
            IssueKind::Bug => "Bug",
            IssueKind::Feature => "Feature",
        }
    }

    /// GitHub label (derived from the `- Type:` line by the stamp pipeline).
    fn label(self) -> &'static str {
        match self {
            IssueKind::Bug => "bug",
            IssueKind::Feature => "enhancement",
        }
    }
}

async fn parse_submission(
    headers: &HeaderMap,
    mut multipart: Multipart,
) -> Result<Submission, AppError> {
    let ua = headers
        .get("user-agent")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let device = device_string(ua);

    let mut title = String::new();
    let mut description = String::new();
    let mut duplicate_check = String::new();
    let mut kind = IssueKind::Bug;
    let mut screenshot: Option<Screenshot> = None;

    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Multipart error: {}", e)))?
    {
        match field.name() {
            Some("title") => title = read_text(&mut field).await?,
            Some("description") => description = read_text(&mut field).await?,
            Some("duplicate_check") => duplicate_check = read_text(&mut field).await?,
            Some("type") => kind = parse_kind(&read_text(&mut field).await?)?,
            Some("screenshot") => {
                let filename = field
                    .file_name()
                    .map(|f| f.to_string())
                    .unwrap_or_else(|| "screenshot.png".to_string());
                let content_type = field
                    .content_type()
                    .map(|m| m.to_string())
                    .unwrap_or_else(|| "application/octet-stream".to_string());
                let bytes = read_capped(&mut field, MAX_SCREENSHOT_BYTES).await?;
                if !bytes.is_empty() {
                    screenshot = Some(Screenshot {
                        filename,
                        content_type,
                        bytes,
                    });
                }
            }
            // Unknown fields are consumed and dropped so the stream stays
            // in sync (multipart must be read to completion).
            _ => {
                let _ = field.bytes().await;
            }
        }
    }

    let title = title.trim().to_string();
    let description = description.trim().to_string();
    let duplicate_check = duplicate_check.trim().to_string();

    if title.is_empty() {
        return Err(AppError::BadRequest("title is required".into()));
    }
    if description.is_empty() {
        return Err(AppError::BadRequest("description is required".into()));
    }

    Ok(Submission {
        title,
        description,
        duplicate_check,
        kind,
        device,
        screenshot,
    })
}

async fn read_text(
    field: &mut axum::extract::multipart::Field<'_>,
) -> Result<String, AppError> {
    let mut out: Vec<u8> = Vec::new();
    while let Some(chunk) = field
        .chunk()
        .await
        .map_err(|e| AppError::BadRequest(format!("Multipart error: {}", e)))?
    {
        out.extend_from_slice(&chunk);
    }
    String::from_utf8(out)
        .map_err(|_| AppError::BadRequest("field is not valid UTF-8".into()))
}

async fn read_capped(
    field: &mut axum::extract::multipart::Field<'_>,
    cap: usize,
) -> Result<Vec<u8>, AppError> {
    let mut out: Vec<u8> = Vec::new();
    while let Some(chunk) = field
        .chunk()
        .await
        .map_err(|e| AppError::BadRequest(format!("Multipart error: {}", e)))?
    {
        if out.len() + chunk.len() > cap {
            return Err(AppError::BadRequest(format!(
                "screenshot exceeds the {} MB limit",
                cap / (1024 * 1024)
            )));
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

fn parse_kind(raw: &str) -> Result<IssueKind, AppError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "bug" => Ok(IssueKind::Bug),
        "feature" => Ok(IssueKind::Feature),
        other => Err(AppError::BadRequest(format!(
            "type must be \"bug\" or \"feature\" (got \"{}\")",
            other
        ))),
    }
}

// ── issue body ──────────────────────────────────────────────────────────

/// Build the issue body byte-exactly as the intake contract specifies.
///
/// Layout: `**Description**`, blank line, `---`/`**Context**` block with the
/// Type/Device/Source lines, then the duplicate-check footer. Bodies above
/// 5500 chars get the description cut to 5000 chars plus a trim note.
fn build_body(description: &str, kind: IssueKind, device: &str, duplicate_check: &str) -> String {
    let dup_line = if duplicate_check.is_empty() {
        "_Duplicate check ran at filing time._".to_string()
    } else {
        format!("_Duplicate check: {}_", duplicate_check)
    };

    let header = format!("**Description**\n{}\n\n", description);
    let context = format!(
        "---\n**Context**\n- Type: {}\n- Device: {}\n- Source: Bytescape web intake\n\n{}",
        kind.type_name(),
        device,
        dup_line
    );

    let full = format!("{}{}", header, context);
    if full.chars().count() <= 5500 {
        return full;
    }

    // Trimmed variant: description capped at 5000 chars, then an explicit
    // trim note, then the same context block (the duplicate note is kept so
    // triage metadata never silently disappears).
    let trimmed: String = description.chars().take(5000).collect();
    format!(
        "**Description**\n{}\n\n_[trimmed — please paste the rest in a comment]_\n\n{}",
        trimmed, context
    )
}

// ── filing ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct IssueRef {
    pub number: u64,
    pub html_url: String,
}

/// Seam between the handler and GitHub so tests never hit the network.
#[async_trait]
trait IssueFiler: Send + Sync {
    async fn create_issue(
        &self,
        title: &str,
        body: &str,
        labels: &[&str],
    ) -> Result<IssueRef, String>;

    /// Returns the asset URL to embed in the issue body.
    async fn upload_asset(
        &self,
        filename: &str,
        content_type: &str,
        bytes: &[u8],
    ) -> Result<String, String>;
}

async fn file_report(filer: Arc<dyn IssueFiler>, sub: Submission) -> Result<Json<Value>, AppError> {
    let mut body = build_body(&sub.description, sub.kind, &sub.device, &sub.duplicate_check);

    if let Some(shot) = &sub.screenshot {
        match filer
            .upload_asset(&shot.filename, &shot.content_type, &shot.bytes)
            .await
        {
            Ok(url) => {
                body.push_str(&format!("\n\n![screenshot]({})", url));
            }
            Err(reason) => {
                // Never lose the report over an attachment.
                body.push_str(&format!("\n\n_[screenshot upload failed: {}]_", reason));
            }
        }
    }

    let labels = [sub.kind.label()];
    let issue = filer
        .create_issue(&sub.title, &body, &labels)
        .await
        .map_err(|e| AppError::Internal(format!("failed to file report: {}", e)))?;

    Ok(Json(
        json!({ "issue_number": issue.number, "html_url": issue.html_url }),
    ))
}

// ── GitHub implementation ───────────────────────────────────────────────

struct GitHubFiler {
    token: String,
}

impl GitHubFiler {
    fn from_env() -> Result<Self, String> {
        Self::from_opt(std::env::var("GITHUB_REPORT_TOKEN").ok())
    }

    fn from_opt(token: Option<String>) -> Result<Self, String> {
        match token.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) {
            Some(token) => Ok(Self { token }),
            None => Err("report filing is not configured (GITHUB_REPORT_TOKEN is unset)".into()),
        }
    }

    fn auth(&self) -> String {
        format!("Bearer {}", self.token)
    }
}

#[async_trait]
impl IssueFiler for GitHubFiler {
    async fn create_issue(
        &self,
        title: &str,
        body: &str,
        labels: &[&str],
    ) -> Result<IssueRef, String> {
        let url = format!(
            "{}/repos/{}/{}/issues",
            GITHUB_API, ISSUE_REPO_OWNER, ISSUE_REPO_NAME
        );
        let res = HTTP
            .post(&url)
            .header("Authorization", self.auth())
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .header("User-Agent", GITHUB_UA)
            .json(&json!({ "title": title, "body": body, "labels": labels }))
            .send()
            .await
            .map_err(|e| format!("github request failed: {}", e))?;

        let status = res.status();
        if !status.is_success() {
            return Err(format!(
                "github returned {}: {}",
                status,
                snippet(&res.text().await.unwrap_or_default())
            ));
        }

        let value: Value = res
            .json()
            .await
            .map_err(|e| format!("github response decode failed: {}", e))?;
        let number = value
            .get("number")
            .and_then(Value::as_u64)
            .ok_or_else(|| "github response missing issue number".to_string())?;
        let html_url = value
            .get("html_url")
            .and_then(Value::as_str)
            .ok_or_else(|| "github response missing html_url".to_string())?
            .to_string();
        Ok(IssueRef { number, html_url })
    }

    async fn upload_asset(
        &self,
        filename: &str,
        content_type: &str,
        bytes: &[u8],
    ) -> Result<String, String> {
        // Contract: raw bytes body (gh CLI does the same), not multipart.
        let url = format!(
            "{}/user-attachments/assets?name={}&content_type={}&repository_id={}",
            GITHUB_UPLOADS,
            urlencoding::encode(filename),
            urlencoding::encode(content_type),
            ISSUE_REPO_ID
        );
        let res = HTTP
            .post(&url)
            .header("Authorization", self.auth())
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .header("User-Agent", GITHUB_UA)
            .header("Content-Type", "application/octet-stream")
            .body(bytes.to_vec())
            .send()
            .await
            .map_err(|e| format!("upload request failed: {}", e))?;

        let status = res.status();
        if !status.is_success() {
            return Err(format!(
                "upload rejected: {}: {}",
                status,
                snippet(&res.text().await.unwrap_or_default())
            ));
        }

        let value: Value = res
            .json()
            .await
            .map_err(|e| format!("upload response decode failed: {}", e))?;
        value
            .get("url")
            .and_then(Value::as_str)
            .map(|s| s.to_string())
            .ok_or_else(|| "upload response missing url".to_string())
    }
}

fn snippet(text: &str) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    flat.chars().take(300).collect()
}

// ── device string (ported from the archived intake form) ────────────────

static RE_ANDROID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)android").unwrap());
static RE_IOS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)iphone|ipad|ipod").unwrap());
static RE_WINDOWS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)windows").unwrap());
static RE_MACOS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)mac os x").unwrap());
static RE_LINUX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)linux").unwrap());
static RE_EDGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)edg/").unwrap());
static RE_FIREFOX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)firefox").unwrap());
static RE_CHROME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)chrome|crios").unwrap());
static RE_SAFARI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)safari").unwrap());

/// `"<OS> · <Browser>"`, mirroring the intake form's `deviceString()`.
fn device_string(ua: &str) -> String {
    let os = if RE_ANDROID.is_match(ua) {
        "Android"
    } else if RE_IOS.is_match(ua) {
        "iOS"
    } else if RE_WINDOWS.is_match(ua) {
        "Windows"
    } else if RE_MACOS.is_match(ua) {
        "macOS"
    } else if RE_LINUX.is_match(ua) {
        "Linux"
    } else {
        "unknown OS"
    };

    let browser = if RE_EDGE.is_match(ua) {
        "Edge"
    } else if RE_FIREFOX.is_match(ua) {
        "Firefox"
    } else if RE_CHROME.is_match(ua) {
        "Chrome"
    } else if RE_SAFARI.is_match(ua) {
        "Safari"
    } else {
        "browser"
    };

    format!("{} · {}", os, browser)
}

#[cfg(test)]
#[path = "report.tests.rs"]
mod tests;
