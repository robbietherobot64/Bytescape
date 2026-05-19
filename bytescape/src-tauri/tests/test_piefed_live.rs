use bytescape_lib::connectors::archived::piefed;
use bytescape_lib::models::FeedEntry;

// DEPRECATED(v29): This test uses the archived PieFed connector.
// Live feed fetching is now handled by activitypub/reader.rs.
// Test retained to verify archived connector still compiles and functions for migration import.
#[tokio::test]
async fn test_live_piefed_all_feed() {
    let client = reqwest::Client::new();
    let res: Result<Vec<FeedEntry>, _> = piefed::fetch_feed(&client, "https://anarchist.nexus", None, "All", Some(5), None).await;
    match res {
        Ok(posts) => println!("SUCCESS! Found {} posts", posts.len()),
        Err(e) => panic!("FAILED: {}", e),
    }
}
