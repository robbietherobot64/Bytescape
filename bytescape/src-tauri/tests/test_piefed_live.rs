use bytescape_lib::connectors::piefed;

#[tokio::test]
async fn test_live_piefed_all_feed() {
    let client = reqwest::Client::new();
    let res = piefed::fetch_feed(&client, "https://anarchist.nexus", None, "All", Some(5), None).await;
    match res {
        Ok(posts) => println!("SUCCESS! Found {} posts", posts.len()),
        Err(e) => panic!("FAILED: {}", e),
    }
}
