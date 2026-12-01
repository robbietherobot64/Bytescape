    use super::*;
    use axum::body::{to_bytes, Body};
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    // ── multipart helpers ────────────────────────────────────────────────

    const BOUNDARY: &str = "----bytescapeboundary";
    const TEST_UA: &str = "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 \
                           (KHTML, like Gecko) Chrome/120.0.0.0 Mobile Safari/537.36";

    enum Part {
        Text(String),
        File {
            filename: String,
            content_type: String,
            bytes: Vec<u8>,
        },
    }

    fn multipart_body(parts: &[(&str, Part)]) -> Vec<u8> {
        let mut out: Vec<u8> = Vec::new();
        for (name, part) in parts {
            out.extend_from_slice(format!("--{}\r\n", BOUNDARY).as_bytes());
            match part {
                Part::Text(value) => out.extend_from_slice(
                    format!(
                        "Content-Disposition: form-data; name=\"{}\"\r\n\r\n{}\r\n",
                        name, value
                    )
                    .as_bytes(),
                ),
                Part::File {
                    filename,
                    content_type,
                    bytes,
                } => {
                    out.extend_from_slice(
                        format!(
                            "Content-Disposition: form-data; name=\"{}\"; \
                             filename=\"{}\"\r\nContent-Type: {}\r\n\r\n",
                            name, filename, content_type
                        )
                        .as_bytes(),
                    );
                    out.extend_from_slice(bytes);
                    out.extend_from_slice(b"\r\n");
                }
            }
        }
        out.extend_from_slice(format!("--{}--\r\n", BOUNDARY).as_bytes());
        out
    }

    fn request(parts: &[(&str, Part)]) -> Request<Body> {
        Request::builder()
            .method("POST")
            .uri("/api/report")
            .header(
                "content-type",
                format!("multipart/form-data; boundary={}", BOUNDARY),
            )
            .header("user-agent", TEST_UA)
            .body(Body::from(multipart_body(parts)))
            .unwrap()
    }

    async fn body_json(res: axum::response::Response) -> Value {
        let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    // ── mock filer ───────────────────────────────────────────────────────

    #[derive(Default)]
    struct MockFiler {
        fail_upload: bool,
        issues: parking_lot::Mutex<Vec<RecordedIssue>>,
    }

    struct RecordedIssue {
        title: String,
        body: String,
        labels: Vec<String>,
    }

    #[async_trait]
    impl IssueFiler for MockFiler {
        async fn create_issue(
            &self,
            title: &str,
            body: &str,
            labels: &[&str],
        ) -> Result<IssueRef, String> {
            self.issues.lock().push(RecordedIssue {
                title: title.to_string(),
                body: body.to_string(),
                labels: labels.iter().map(|l| l.to_string()).collect(),
            });
            Ok(IssueRef {
                number: 42,
                html_url: "https://github.com/robbietherobot64/Bytescape/issues/42".into(),
            })
        }

        async fn upload_asset(
            &self,
            _filename: &str,
            _content_type: &str,
            _bytes: &[u8],
        ) -> Result<String, String> {
            if self.fail_upload {
                Err("simulated upload failure".into())
            } else {
                Ok("https://github.com/user-attachments/assets/deadbeef".into())
            }
        }
    }

    /// Router wired to a mock filer — the production handler minus the
    /// GitHub configuration check (parsing and filing are shared verbatim).
    fn test_router(filer: Arc<dyn IssueFiler>) -> Router {
        Router::new()
            .route(
                "/api/report",
                post(move |headers: HeaderMap, multipart: Multipart| {
                    let filer = filer.clone();
                    async move {
                        let submission = parse_submission(&headers, multipart).await?;
                        file_report(filer, submission).await
                    }
                }),
            )
            .layer(DefaultBodyLimit::max(REPORT_BODY_LIMIT))
    }

    fn basic_parts() -> Vec<(&'static str, Part)> {
        vec![
            ("title", Part::Text("Import stuck at 90%".into())),
            (
                "description",
                Part::Text("import sat at 90% for ten minutes".into()),
            ),
            ("type", Part::Text("bug".into())),
        ]
    }

    // ── validation ───────────────────────────────────────────────────────

    #[tokio::test]
    async fn missing_title_is_400() {
        let router = test_router(Arc::new(MockFiler::default()));
        let res = router
            .oneshot(request(&[(
                "description",
                Part::Text("it broke".into()),
            )]))
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        let v = body_json(res).await;
        assert_eq!(v["error"], "bad_request");
        assert_eq!(v["message"], "title is required");
    }

    #[tokio::test]
    async fn missing_description_is_400() {
        let router = test_router(Arc::new(MockFiler::default()));
        let res = router
            .oneshot(request(&[("title", Part::Text("a title".into()))]))
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        let v = body_json(res).await;
        assert_eq!(v["message"], "description is required");
    }

    #[tokio::test]
    async fn oversize_screenshot_is_400() {
        let router = test_router(Arc::new(MockFiler::default()));
        let bytes = vec![0u8; MAX_SCREENSHOT_BYTES + 1024];
        let mut parts = basic_parts();
        parts.push((
            "screenshot",
            Part::File {
                filename: "big.png".into(),
                content_type: "image/png".into(),
                bytes,
            },
        ));
        let res = router.oneshot(request(&parts)).await.unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        let v = body_json(res).await;
        assert!(
            v["message"].as_str().unwrap().contains("screenshot exceeds"),
            "unexpected message: {}",
            v["message"]
        );
    }

    #[tokio::test]
    async fn unknown_type_is_400() {
        let router = test_router(Arc::new(MockFiler::default()));
        let mut parts = basic_parts();
        parts[2] = ("type", Part::Text("question".into()));
        let res = router.oneshot(request(&parts)).await.unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        let v = body_json(res).await;
        assert!(v["message"].as_str().unwrap().contains("bug"));
    }

    // ── filing ───────────────────────────────────────────────────────────

    #[tokio::test]
    async fn happy_path_files_byte_exact_body() {
        let filer = Arc::new(MockFiler::default());
        let router = test_router(filer.clone());

        let res = router.oneshot(request(&basic_parts())).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let v = body_json(res).await;
        assert_eq!(v["issue_number"], 42);
        assert_eq!(
            v["html_url"],
            "https://github.com/robbietherobot64/Bytescape/issues/42"
        );

        let recorded = filer.issues.lock();
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].title, "Import stuck at 90%");
        assert_eq!(recorded[0].labels, vec!["bug".to_string()]);
        assert_eq!(
            recorded[0].body,
            "**Description**\nimport sat at 90% for ten minutes\n\n---\n\
             **Context**\n- Type: Bug\n- Device: Android · Chrome\n\
             - Source: Bytescape web intake\n\n\
             _Duplicate check ran at filing time._"
        );
    }

    #[tokio::test]
    async fn feature_type_maps_to_enhancement_label() {
        let filer = Arc::new(MockFiler::default());
        let router = test_router(filer.clone());
        let mut parts = basic_parts();
        parts[2] = ("type", Part::Text("feature".into()));

        let res = router.oneshot(request(&parts)).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        let recorded = filer.issues.lock();
        assert_eq!(recorded[0].labels, vec!["enhancement".to_string()]);
        assert!(recorded[0].body.contains("- Type: Feature\n"));
    }

    #[tokio::test]
    async fn duplicate_check_note_replaces_footer_line() {
        let filer = Arc::new(MockFiler::default());
        let router = test_router(filer.clone());
        let mut parts = basic_parts();
        parts.push((
            "duplicate_check",
            Part::Text("looks like #12 already".into()),
        ));

        let res = router.oneshot(request(&parts)).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        let recorded = filer.issues.lock();
        assert_eq!(
            recorded[0].body.lines().last().unwrap(),
            "_Duplicate check: looks like #12 already_"
        );
        assert!(!recorded[0].body.contains("_Duplicate check ran at filing time._"));
    }

    #[tokio::test]
    async fn long_description_is_trimmed_to_5000_chars() {
        let filer = Arc::new(MockFiler::default());
        let router = test_router(filer.clone());
        let mut parts = basic_parts();
        parts[1] = ("description", Part::Text("a".repeat(6000)));

        let res = router.oneshot(request(&parts)).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        let recorded = filer.issues.lock();
        let body = &recorded[0].body;
        let desc_line = body.lines().nth(1).expect("description line");
        assert_eq!(desc_line.chars().count(), 5000);
        assert!(desc_line.chars().all(|c| c == 'a'));
        assert!(body.contains("_[trimmed — please paste the rest in a comment]_"));
        assert!(body.contains("- Type: Bug\n- Device: Android · Chrome\n- Source: Bytescape web intake"));
        assert!(body.chars().count() <= 5500 + 200);
    }

    #[tokio::test]
    async fn screenshot_is_embedded_on_success() {
        let filer = Arc::new(MockFiler::default());
        let router = test_router(filer.clone());
        let mut parts = basic_parts();
        parts.push((
            "screenshot",
            Part::File {
                filename: "shot.png".into(),
                content_type: "image/png".into(),
                bytes: vec![0x89, 0x50, 0x4e, 0x47],
            },
        ));

        let res = router.oneshot(request(&parts)).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        let recorded = filer.issues.lock();
        assert!(
            recorded[0]
                .body
                .contains("![screenshot](https://github.com/user-attachments/assets/deadbeef)"),
            "body: {}",
            recorded[0].body
        );
    }

    #[tokio::test]
    async fn upload_failure_still_files_issue_with_note() {
        let filer = Arc::new(MockFiler {
            fail_upload: true,
            ..Default::default()
        });
        let router = test_router(filer.clone());
        let mut parts = basic_parts();
        parts.push((
            "screenshot",
            Part::File {
                filename: "shot.png".into(),
                content_type: "image/png".into(),
                bytes: vec![0x89, 0x50, 0x4e, 0x47],
            },
        ));

        let res = router.oneshot(request(&parts)).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        let recorded = filer.issues.lock();
        assert_eq!(recorded.len(), 1);
        assert!(
            recorded[0]
                .body
                .contains("_[screenshot upload failed: simulated upload failure]_"),
            "body: {}",
            recorded[0].body
        );
    }

    // ── pure units ───────────────────────────────────────────────────────

    #[test]
    fn device_string_parsing_matches_form() {
        assert_eq!(
            device_string("Mozilla/5.0 (Linux; Android 14) Chrome/120.0.0.0 Mobile Safari/537.36"),
            "Android · Chrome"
        );
        assert_eq!(
            device_string(
                "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 \
                 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1"
            ),
            "iOS · Safari"
        );
        assert_eq!(
            device_string(
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:121.0) Gecko/20100101 Firefox/121.0"
            ),
            "Windows · Firefox"
        );
        assert_eq!(
            device_string(
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like \
                 Gecko) Chrome/120.0 Safari/537.36"
            ),
            "macOS · Chrome"
        );
        assert_eq!(
            device_string(
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
                 Chrome/120.0.0.0 Safari/537.36 Edg/120.0.0.0"
            ),
            "Windows · Edge"
        );
        assert_eq!(device_string("curl/8.4.0"), "unknown OS · browser");
        assert_eq!(device_string(""), "unknown OS · browser");
    }

    #[test]
    fn unconfigured_filer_reports_not_configured() {
        let err = GitHubFiler::from_opt(None).err().expect("expected error");
        assert!(err.contains("not configured"), "unexpected: {}", err);
        assert!(GitHubFiler::from_opt(Some("   ".into())).is_err());
        assert!(GitHubFiler::from_opt(Some("tok".into())).is_ok());
    }

    #[test]
    fn body_falls_back_to_default_footer_without_note() {
        let body = build_body("something broke", IssueKind::Bug, "Linux · Firefox", "");
        assert_eq!(
            body,
            "**Description**\nsomething broke\n\n---\n**Context**\n- Type: Bug\n\
             - Device: Linux · Firefox\n- Source: Bytescape web intake\n\n\
             _Duplicate check ran at filing time._"
        );
    }
