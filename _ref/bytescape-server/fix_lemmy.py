import sys

with open("src/oauth/lemmy.rs", "r") as f:
    content = f.read()

parts = content.split("fn decode_jwt_sub(jwt: &str) -> Option<i64> {")
if len(parts) >= 2:
    new_top = """fn normalize_instance(instance: &str) -> String {
    let b = instance.trim_end_matches('/');
    if !b.starts_with("http") { format!("https://{}", b) } else { b.to_string() }
}

pub async fn login(http: &reqwest::Client, instance: &str, username_or_email: &str, password: &str) -> Result<(String, String, i64, u64), String> {
    let base = normalize_instance(instance);
    let url = format!("{}/api/v3/user/login", base);
    eprintln!("[lemmy] POST {} (username_or_email={})", url, username_or_email);
    let body = serde_json::json!({ "username_or_email": username_or_email, "password": password });
    let resp = http.post(&url).json(&body).send().await.map_err(|e| format!("Lemmy login: {}", e))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("Read: {}", e))?;
    eprintln!("[lemmy] Login response status: {}", status);
    if !status.is_success() { return Err(format!("Lemmy login ({}): {}", status.as_u16(), text)); }
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("JSON: {}", e))?;
    let jwt = json["jwt"].as_str().ok_or("No jwt")?.to_string();

    // The username the user typed is the most reliable lookup key.
    let (name, id, posts) = match fetch_user_profile(http, &base, username_or_email).await {
        Ok((n, i, p)) => { eprintln!("[lemmy] Fetched profile by username: name={}, id={}, posts={}", n, i, p); (n, i, p) }
        Err(e) => {
            eprintln!("[lemmy] Failed to fetch profile by username ({}), falling back to /site", e);
            match fetch_site_profile(http, &base, &jwt).await {
                Ok((n, i, p)) => { eprintln!("[lemmy] Fetched profile from /site: name={}, id={}, posts={}", n, i, p); (n, i, p) }
                Err(e2) => {
                    eprintln!("[lemmy] Failed to fetch /site profile: {}", e2);
                    ("unknown".to_string(), 0i64, 0u64)
                }
            }
        }
    };

    eprintln!("[lemmy] Login successful: name={}, id={}", name, id);
    Ok((jwt, name, id, posts))
}

async fn fetch_user_profile(http: &reqwest::Client, base: &str, username: &str) -> Result<(String, i64, u64), String> {
    let url = format!("{}/api/v3/user?username={}", base, urlencoding::encode(username));
    let resp = http.get(&url).send().await.map_err(|e| format!("user request: {}", e))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("read: {}", e))?;
    if !status.is_success() {
        return Err(format!("user request failed ({}): {}", status.as_u16(), &text[..text.len().min(200)]));
    }
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("JSON: {}", e))?;
    let person = &json["person_view"]["person"];
    let name = person["name"].as_str().unwrap_or("unknown").to_string();
    let id = person["id"].as_i64().unwrap_or(0);
    let posts = json["person_view"]["counts"]["post_count"].as_u64().unwrap_or(0);
    if name == "unknown" {
        return Err("username not found in response".to_string());
    }
    Ok((name, id, posts))
}

async fn fetch_site_profile(http: &reqwest::Client, base: &str, jwt: &str) -> Result<(String, i64, u64), String> {
    let url2 = format!("{}/api/v3/site?auth={}", base, jwt);
    let resp2 = http.get(&url2).send().await.map_err(|e| format!("site: {}", e))?;
    let text2 = resp2.text().await.map_err(|e| format!("read: {}", e))?;
    eprintln!("[lemmy:sitedump] {}", &text2[..text2.len().min(1000)]);
    let json2: serde_json::Value = serde_json::from_str(&text2).map_err(|e| format!("JSON: {}", e))?;
    
    let mut name = "unknown".to_string();
    let mut id = 0;
    
    // Check possible locations for the logged-in user's profile data
    let paths = vec![
        &json2["my_user"]["local_user_view"]["person"],
        &json2["my_user"]["person"],
    ];

    for path in paths {
        let current = if path.is_null() {
            &json2["my_user"]
        } else {
            path
        };
        
        let valid = if current.is_array() {
            current.as_array().map_or(false, |a| !a.is_empty())
        } else {
            !current.is_null()
        };
        if valid {
            if let Some(n) = current["name"].as_str() {
                name = n.to_string();
                id = current["id"].as_i64().unwrap_or(0);
                break;
            }
        }
    }

    let posts = json2["my_user"]["local_user_view"]["counts"]["post_count"]
        .as_u64()
        .or_else(|| json2["my_user"]["counts"]["post_count"].as_u64())
        .unwrap_or(0);

    Ok((name, id, posts))
}

"""
    new_content = new_top + "fn decode_jwt_sub(jwt: &str) -> Option<i64> {" + parts[1]
    with open("src/oauth/lemmy.rs", "w") as f:
        f.write(new_content)
