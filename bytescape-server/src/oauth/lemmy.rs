fn normalize_instance(instance: &str) -> String {
    let b = instance.trim_end_matches('/');
    if !b.starts_with("http") { format!("https://{}", b) } else { b.to_string() }
}

pub async fn login(http: &reqwest::Client, instance: &str, email: &str, password: &str) -> Result<(String, String, i64, u64), String> {
    let base = normalize_instance(instance);
    let url = format!("{}/api/v3/user/login", base);
    eprintln!("[lemmy] POST {} (username_or_email={})", url, email);
    let body = serde_json::json!({ "username_or_email": email, "password": password });
    let resp = http.post(&url).json(&body).send().await.map_err(|e| format!("Lemmy login: {}", e))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("Read: {}", e))?;
    eprintln!("[lemmy] Login response status: {}", status);
    if !status.is_success() { return Err(format!("Lemmy login ({}): {}", status.as_u16(), text)); }
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("JSON: {}", e))?;
    let jwt = json["jwt"].as_str().ok_or("No jwt")?.to_string();
    
    // Some Lemmy instances don't return user info in the login response.
    // Fetch it via GET /api/v3/site instead.
    let (name, id, posts) = match fetch_site_profile(http, &base, &jwt).await {
        Ok((n, i, p)) => { eprintln!("[lemmy] Fetched profile from /site: name={}, id={}, posts={}", n, i, p); (n, i, p) }
        Err(e) => {
            eprintln!("[lemmy] Failed to fetch /site profile: {}", e);
            ("unknown".to_string(), 0i64, 0u64)
        }
    };
    
    eprintln!("[lemmy] Login successful: name={}, id={}", name, id);
    Ok((jwt, name, id, posts))
}

async fn fetch_site_profile(http: &reqwest::Client, base: &str, jwt: &str) -> Result<(String, i64, u64), String> {
    let user_id: i64 = decode_jwt_sub(jwt).unwrap_or(0);

    let url = format!("{}/api/v3/user?person_id={}&auth={}", base, user_id, jwt);
    let resp = http.get(&url).send().await.map_err(|e| format!("user request: {}", e))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("read: {}", e))?;
    eprintln!("[lemmy:userdump] {}", &text[..text.len().min(1000)]);

    if status.is_success() {
        let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("JSON: {}", e))?;
        let person = &json["local_user_view"]["person"];
        let name = person["name"].as_str().unwrap_or("unknown").to_string();
        let id = person["id"].as_i64().unwrap_or(user_id);
        let posts = json["local_user_view"]["counts"]["post_count"].as_u64().unwrap_or(0);
        if name != "unknown" {
            return Ok((name, id, posts));
        }
    }

    let url2 = format!("{}/api/v3/site?auth={}", base, jwt);
    let resp2 = http.get(&url2).send().await.map_err(|e| format!("site: {}", e))?;
    let text2 = resp2.text().await.map_err(|e| format!("read: {}", e))?;
    eprintln!("[lemmy:sitedump] {}", &text2[..text2.len().min(1000)]);
    let json2: serde_json::Value = serde_json::from_str(&text2).map_err(|e| format!("JSON: {}", e))?;
    let person2 = &json2["my_user"]["local_user_view"]["person"];
    let name2 = person2["name"].as_str().unwrap_or("unknown").to_string();
    let id2 = person2["id"].as_i64().unwrap_or(user_id);
    let posts2 = json2["my_user"]["local_user_view"]["counts"]["post_count"].as_u64().unwrap_or(0);

    Ok((name2, id2, posts2))
}

fn decode_jwt_sub(jwt: &str) -> Option<i64> {
    let payload = jwt.split('.').nth(1)?;
    let decoded = crate::oauth::base64_url_decode(payload).ok()?;
    let json: serde_json::Value = serde_json::from_str(std::str::from_utf8(&decoded).ok()?).ok()?;
    json["sub"].as_str()?.parse().ok()
}

pub async fn vote_post(http: &reqwest::Client, instance: &str, jwt: &str, post_id: i64, score: i32) -> Result<(), String> {
    let base = normalize_instance(instance);
    let url = format!("{}/api/v3/post/like", base);
    let body = serde_json::json!({ "post_id": post_id, "score": score });
    let resp = http.post(&url)
        .header("Authorization", format!("Bearer {}", jwt))
        .json(&body)
        .send().await.map_err(|e| format!("Lemmy vote: {}", e))?;
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        return Err(format!("Vote failed ({}): {}", status.as_u16(), &text[..text.len().min(200)]));
    }
    Ok(())
}

pub async fn get_community_posts(http: &reqwest::Client, instance: &str, jwt: &str, community_name: &str, limit: u32) -> Result<serde_json::Value, String> {
    let base = normalize_instance(instance);
    let url = format!("{}/api/v3/post/list?community_name={}&limit={}&auth={}", base, community_name, limit, jwt);
    let resp = http.get(&url).send().await.map_err(|e| format!("Lemmy posts: {}", e))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("Read: {}", e))?;
    if !status.is_success() {
        return Err(format!("Lemmy posts ({}): {}", status.as_u16(), &text[..text.len().min(300)]));
    }
    serde_json::from_str(&text).map_err(|e| format!("JSON: {}", e))
}

pub async fn get_subscribed_posts(http: &reqwest::Client, instance: &str, jwt: &str, limit: u32) -> Result<serde_json::Value, String> {
    let base = normalize_instance(instance);
    let url = format!("{}/api/v3/post/list?type_=Subscribed&limit={}", base, limit);
    eprintln!("[lemmy:posts] GET {}", url);
    let resp = http.get(&url)
        .header("Authorization", format!("Bearer {}", jwt))
        .send().await.map_err(|e| format!("Lemmy posts: {}", e))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("Read: {}", e))?;
    eprintln!("[lemmy:posts] {} posts resp: {}", status, &text[..text.len().min(500)]);
    if status == 401 || status == 403 {
        // Fallback: query-param auth
        let qurl = format!("{}/api/v3/post/list?type_=Subscribed&limit={}&auth={}", base, limit, jwt);
        let qresp = http.get(&qurl).send().await.map_err(|e| format!("Lemmy posts (retry): {}", e))?;
        let qstatus = qresp.status();
        let qtext = qresp.text().await.map_err(|e| format!("Read (retry): {}", e))?;
        if !qstatus.is_success() {
            return Err(format!("Lemmy posts ({}): {}", qstatus.as_u16(), qtext));
        }
        return serde_json::from_str(&qtext).map_err(|e| format!("JSON: {}", e));
    }
    if !status.is_success() {
        return Err(format!("Lemmy posts ({}): {}", status.as_u16(), &text[..text.len().min(300)]));
    }
    serde_json::from_str(&text).map_err(|e| format!("JSON: {}", e))
}

pub async fn get_post_comments(http: &reqwest::Client, instance: &str, jwt: &str, post_id: i64) -> Result<serde_json::Value, String> {
    let base = normalize_instance(instance);
    let url = format!("{}/api/v3/comment/list?post_id={}&max_depth=4&limit=50", base, post_id);
    let resp = http.get(&url)
        .header("Authorization", format!("Bearer {}", jwt))
        .send().await.map_err(|e| format!("Lemmy comments: {}", e))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("Read: {}", e))?;
    if !status.is_success() {
        return Err(format!("Lemmy comments ({}): {}", status.as_u16(), &text[..text.len().min(300)]));
    }
    serde_json::from_str(&text).map_err(|e| format!("JSON: {}", e))
}

pub async fn get_communities(http: &reqwest::Client, instance: &str, jwt: &str, _limit: u32) -> Result<Vec<(i64, String, String)>, String> {
    let base = normalize_instance(instance);
    let mut communities = Vec::new();
    let mut page = 1u32;
    let per_page = 50u32;
    loop {
        let url = format!("{}/api/v3/community/list?type_=Subscribed&limit={}&page={}", base, per_page, page);
        eprintln!("[lemmy] GET {}", url);
        let resp = http.get(&url)
            .header("Authorization", format!("Bearer {}", jwt))
            .send().await.map_err(|e| format!("Lemmy communities: {}", e))?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| format!("Read: {}", e))?;

        eprintln!("[lemmy] Communities page {} status: {}", page, status);
        eprintln!("[lemmy] Dump (first 2000 chars): {}", &text[..text.len().min(2000)]);

        if !status.is_success() {
            // If header auth fails, try query param auth
            if status == 401 || status == 403 {
                let qurl = format!("{}/api/v3/community/list?type_=Subscribed&limit={}&page={}&auth={}", base, per_page, page, jwt);
                eprintln!("[lemmy] Retry with query-param auth: {}", qurl);
                let qresp = http.get(&qurl).send().await.map_err(|e| format!("Lemmy communities (retry): {}", e))?;
                let qstatus = qresp.status();
                let qtext = qresp.text().await.map_err(|e| format!("Read (retry): {}", e))?;
                eprintln!("[lemmy] Retry status: {}", qstatus);
                eprintln!("[lemmy] Retry dump: {}", &qtext[..qtext.len().min(2000)]);
                if !qstatus.is_success() {
                    return Err(format!("Lemmy communities failed with both auth methods ({}): {}", qstatus.as_u16(), qtext));
                }
                let json: serde_json::Value = serde_json::from_str(&qtext).map_err(|e| format!("JSON: {}", e))?;
                if let Some(arr) = json["communities"].as_array() {
                    if arr.is_empty() { break; }
                    for c in arr {
                        let cid = c["community"]["id"].as_i64().unwrap_or(0);
                        let name = c["community"]["name"].as_str().unwrap_or("").to_string();
                        let title = c["community"]["title"].as_str().unwrap_or(&name).to_string();
                        communities.push((cid, name, title));
                    }
                    page += 1;
                } else { break; }
            } else {
                return Err(format!("Lemmy communities ({}): {}", status.as_u16(), text));
            }
        } else {
            let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("JSON: {}", e))?;
            if let Some(arr) = json["communities"].as_array() {
                if arr.is_empty() { break; }
                for c in arr {
                    let cid = c["community"]["id"].as_i64().unwrap_or(0);
                    let name = c["community"]["name"].as_str().unwrap_or("").to_string();
                    let title = c["community"]["title"].as_str().unwrap_or(&name).to_string();
                    communities.push((cid, name, title));
                }
                page += 1;
            } else {
                break;
            }
        }
    }
    eprintln!("[lemmy] Parsed {} communities total across {} pages", communities.len(), page - 1);
    Ok(communities)
}

pub async fn delete_post(http: &reqwest::Client, instance: &str, jwt: &str, post_id: i64) -> Result<(), String> {
    let base = normalize_instance(instance);
    let url = format!("{}/api/v3/post/delete", base);
    let body = serde_json::json!({ "post_id": post_id, "deleted": true });
    let resp = http.post(&url)
        .header("Authorization", format!("Bearer {}", jwt))
        .json(&body)
        .send().await.map_err(|e| format!("Lemmy delete: {}", e))?;
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        return Err(format!("Lemmy delete failed ({}): {}", status.as_u16(), &text[..text.len().min(200)]));
    }
    Ok(())
}

/// Follow or unfollow a Lemmy community.
pub async fn follow_community(http: &reqwest::Client, instance: &str, jwt: &str, community_id: i64, follow: bool) -> Result<(), String> {
    let base = normalize_instance(instance);
    let url = format!("{}/api/v3/community/follow", base);
    let body = serde_json::json!({ "community_id": community_id, "follow": follow });
    let resp = http.post(&url)
        .header("Authorization", format!("Bearer {}", jwt))
        .json(&body)
        .send().await.map_err(|e| format!("Lemmy follow community: {}", e))?;
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        return Err(format!("Lemmy follow community failed ({}): {}", status.as_u16(), &text[..text.len().min(200)]));
    }
    Ok(())
}

/// Resolve a Lemmy community name to its ID via the site response.
pub async fn resolve_community_id(http: &reqwest::Client, instance: &str, jwt: &str, community_name: &str) -> Result<i64, String> {
    let base = normalize_instance(instance);
    let url = format!("{}/api/v3/community/list?search_name={}&limit=1", base, urlencoding::encode(community_name));
    let resp = http.get(&url)
        .header("Authorization", format!("Bearer {}", jwt))
        .send().await.map_err(|e| format!("Lemmy resolve community: {}", e))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("Read: {}", e))?;
    if !status.is_success() {
        return Err(format!("Lemmy resolve community ({}): {}", status.as_u16(), text));
    }
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("JSON: {}", e))?;
    json["communities"]
        .as_array()
        .and_then(|arr| arr.first())
        .and_then(|c| c["community"]["id"].as_i64())
        .ok_or_else(|| format!("Community not found: {}", community_name))
}

/// Check if a Lemmy community is followed by the viewer via the site response.
pub async fn check_community_followed(http: &reqwest::Client, instance: &str, jwt: &str, community_id: i64) -> Result<bool, String> {
    let base = normalize_instance(instance);
    let url = format!("{}/api/v3/community?community_id={}&auth={}", base, community_id, jwt);
    let resp = http.get(&url).send().await.map_err(|e| format!("Lemmy check follow: {}", e))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("Read: {}", e))?;
    if !status.is_success() {
        return Err(format!("Lemmy check follow ({}): {}", status.as_u16(), text));
    }
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("JSON: {}", e))?;
    // Check subscription_count or follow state
    Ok(json["community_view"]["community"]["subscribed"].as_bool().unwrap_or(false))
}
