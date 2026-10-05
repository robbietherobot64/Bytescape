use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceConfig {
    pub bluesky_search: Option<String>,
    pub mastodon_hashtags: Vec<String>,
    pub bluesky_feed: Option<String>,
    pub community: Option<String>,
}

impl SourceConfig {
    fn new(bluesky_search: &str, hashtags: &[&str]) -> Self {
        Self {
            bluesky_search: Some(bluesky_search.to_string()),
            mastodon_hashtags: hashtags.iter().map(|s| s.to_string()).collect(),
            bluesky_feed: None,
            community: None,
        }
    }

    fn with_feed(mut self, feed: &str) -> Self {
        self.bluesky_feed = Some(feed.to_string());
        self
    }

    fn with_community(mut self, community: &str) -> Self {
        self.community = Some(community.to_string());
        self
    }
}

#[allow(clippy::borrow_interior_mutable_const, clippy::declare_interior_mutable_const)]
pub const INTEREST_SOURCES: once_cell::sync::Lazy<HashMap<&'static str, SourceConfig>> =
    once_cell::sync::Lazy::new(|| {
        let mut m = HashMap::new();

        // ── Animals & Pets ──
        m.insert("cats", SourceConfig::new("cats", &["cats", "catsofmastodon", "caturday"]));
        m.insert("dogs", SourceConfig::new("dogs", &["dogs", "dogsofmastodon"]));
        m.insert("wildlife", SourceConfig::new("wildlife nature", &["wildlife", "naturephotography", "wildlifephotography"]));
        m.insert("birds", SourceConfig::new("birds", &["birds", "birding", "birdphotography"]));

        // ── Arts & Culture ──
        m.insert("photography", SourceConfig::new("photography", &["photography", "believeinfilm", "landscapephotography"]).with_feed("at://did:plc:b3g7k4j2j6q5z5/feed/photography"));
        m.insert("art", SourceConfig::new("art illustration", &["art", "illustration", "mastoart", "digitalart"]));
        m.insert("writing", SourceConfig::new("writing poetry", &["writing", "poetry", "writingcommunity", "amwriting"]));
        m.insert("history", SourceConfig::new("history", &["history", "todayinhistory", "histodons"]));
        m.insert("movies", SourceConfig::new("movies film", &["movies", "film", "cinema", "letterboxd"]));
        m.insert("books", SourceConfig::new("books literature reading", &["books", "bookstodon", "reading"]));

        // ── Gaming ──
        m.insert("gaming", SourceConfig::new("gaming", &["gaming", "videogames", "gamedev"]));
        m.insert("retrogaming", SourceConfig::new("retro gaming", &["retrogaming", "retro", "emulation"]));
        m.insert("tabletop", SourceConfig::new("tabletop board games", &["boardgames", "tabletop", "ttrpg"]));
        m.insert("rpgs", SourceConfig::new("dnd rpg dungeons dragons", &["dnd", "ttrpg", "dungeonsanddragons"]));

        // ── Music ──
        // General Music
        m.insert("music", SourceConfig::new("music", &["music", "nowplaying", "musicians"]));
        // Indie & Alternative
        m.insert("indie", SourceConfig::new("indie alternative music", &["indiemusic", "alternativemusic", "indierock"]));
        // Electronic
        m.insert("electronic", SourceConfig::new("electronic music", &["electronicmusic", "synth", "ambient"]));
        // Jazz & Blues
        m.insert("jazz", SourceConfig::new("jazz blues", &["jazz", "blues", "jazzmusic"]));
        // Classical
        m.insert("classical", SourceConfig::new("classical music", &["classicalmusic", "orchestra", "chambermusic"]));
        // Hip-Hop & R&B
        m.insert("hiphop", SourceConfig::new("hip hop rap rnb", &["hiphop", "rap", "rnb"]));
        // Metal & Punk
        m.insert("metal", SourceConfig::new("metal punk hardcore", &["metal", "punk", "metalcore", "heavymetal"]));

        // ── News & Politics ──
        m.insert("news", SourceConfig::new("news", &["news", "headlines", "currentevents"]));
        m.insert("technews", SourceConfig::new("tech news technology", &["technews", "technology"]));
        m.insert("worldnews", SourceConfig::new("world news international", &["worldnews", "international", "geopolitics"]));
        m.insert("climate", SourceConfig::new("climate environment", &["climate", "climatechange", "environment", "sustainability"]));
        m.insert("science", SourceConfig::new("science research", &["science", "research", "scicomm"]));

        // ── Technology ──
        m.insert("opensource", SourceConfig::new("open source foss", &["opensource", "foss", "github"]));
        m.insert("programming", SourceConfig::new("programming coding", &["programming", "coding", "dev"]));
        m.insert("webdev", SourceConfig::new("web dev frontend", &["webdev", "webdevelopment", "javascript"]));
        m.insert("devops", SourceConfig::new("devops linux", &["devops", "linux", "sysadmin"]));
        m.insert("ai", SourceConfig::new("ai ml machinelearning", &["ai", "machinelearning", "llm", "genai"]));
        m.insert("cybersecurity", SourceConfig::new("cybersecurity security", &["cybersecurity", "infosec", "hacking"]));
        m.insert("fediverse", SourceConfig::new("fediverse activitypub", &["fediverse", "activitypub", "mastodon"]).with_feed("at://did:plc:z72i7hdynmb6y22adngq24og/app.bsky.feed.generator/whale"));

        // ── Sports & Fitness ──
        m.insert("sports", SourceConfig::new("sports", &["sports", "athletics"]));
        m.insert("basketball", SourceConfig::new("basketball nba", &["basketball", "nba"]));
        m.insert("football", SourceConfig::new("football soccer", &["football", "soccer", "premierleague"]));
        m.insert("running", SourceConfig::new("running", &["running", "runners", "marathon", "strava"]));
        m.insert("cycling", SourceConfig::new("cycling biking", &["cycling", "bike", "biketooter"]));
        m.insert("climbing", SourceConfig::new("climbing bouldering", &["climbing", "bouldering", "rockclimbing"]));

        // ── Lifestyle ──
        m.insert("food", SourceConfig::new("food cooking recipe", &["food", "cooking", "recipes", "foodie"]));
        m.insert("travel", SourceConfig::new("travel", &["travel", "wanderlust", "travelphotography"]));
        m.insert("fashion", SourceConfig::new("fashion style", &["fashion", "style", "ootd"]));
        m.insert("gardening", SourceConfig::new("gardening plants", &["gardening", "plants", "bloomscrolling", "garden"]));
        m.insert("diy", SourceConfig::new("diy crafts woodworking", &["diy", "crafts", "maker", "woodworking"]));
        m.insert("parenting", SourceConfig::new("parenting kids", &["parenting", "momlife", "dadlife"]));
        m.insert("mentalhealth", SourceConfig::new("mental health wellness", &["mentalhealth", "selfcare", "mindfulness", "therapy"]));

        // ── Communities & Identity ──
        m.insert("lgbtq", SourceConfig::new("lgbtq queer", &["lgbtq", "lgbt", "queer", "trans"]));
        m.insert("disability", SourceConfig::new("accessibility disability", &["accessibility", "disability", "a11y"]));
        m.insert("neurodiversity", SourceConfig::new("neurodiversity adhd autism", &["neurodiversity", "adhd", "actuallyautistic"]));

        // ── Humor & Fun ──
        m.insert("memes", SourceConfig::new("memes", &["memes", "humor", "funny"]));
        m.insert("comics", SourceConfig::new("comics webcomics", &["comics", "webcomics", "comicstrips"]));
        m.insert("animalsfunny", SourceConfig::new("funny animals", &["funnyanimals", "animalmemes", "dogsoftwitter"]));

        m
    });

#[allow(clippy::borrow_interior_mutable_const)]
pub fn get_sources_for_interest(interest_id: &str) -> Option<SourceConfig> {
    INTEREST_SOURCES.get(interest_id).cloned()
}

#[allow(clippy::borrow_interior_mutable_const)]
pub fn get_all_sources_for_interests(interest_ids: &[String]) -> Vec<(String, SourceConfig)> {
    interest_ids
        .iter()
        .filter_map(|id| INTEREST_SOURCES.get(id.as_str()).cloned().map(|s| (id.clone(), s)))
        .collect()
}
