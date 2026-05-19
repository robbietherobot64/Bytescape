use bytescape_lib::connectors::piefed;

#[tokio::main]
async fn main() {
    let client = reqwest::Client::new();
    let res = piefed::fetch_feed(&client, "https://anarchist.nexus", None, "All", Some(5), None).await;
    println!("Piefed fetch result: {:?}", res.is_ok());
    if let Err(e) = res {
        println!("Error: {}", e);
    } else {
        println!("Posts: {}", res.unwrap().len());
    }
}
