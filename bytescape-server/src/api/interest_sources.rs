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
        m.insert("cats", SourceConfig::new("cats", &["cats", "catsofmastodon", "caturday"]).with_community("lemmy.world/c/cats"));
        m.insert("dogs", SourceConfig::new("dogs", &["dogs", "dogsofmastodon"]).with_community("lemmy.world/c/dogs"));
        m.insert("wildlife", SourceConfig::new("wildlife nature", &["wildlife", "naturephotography", "wildlifephotography"]).with_community("lemmy.world/c/nature"));
        m.insert("birds", SourceConfig::new("birds", &["birds", "birding", "birdphotography"]).with_community("lemmy.world/c/birds"));

        // ── Arts & Culture ──
        m.insert("photography", SourceConfig::new("photography", &["photography", "believeinfilm", "landscapephotography"]).with_feed("at://did:plc:b3g7k4j2j6q5z5/feed/photography").with_community("lemmy.world/c/photography"));
        m.insert("art", SourceConfig::new("art illustration", &["art", "illustration", "mastoart", "digitalart"]).with_community("lemmy.world/c/art"));
        m.insert("writing", SourceConfig::new("writing poetry", &["writing", "poetry", "writingcommunity", "amwriting"]).with_community("lemmy.world/c/writing"));
        m.insert("history", SourceConfig::new("history", &["history", "todayinhistory", "histodons"]).with_community("lemmy.world/c/history"));
        m.insert("movies", SourceConfig::new("movies film", &["movies", "film", "cinema", "letterboxd"]).with_community("lemmy.world/c/movies"));
        m.insert("books", SourceConfig::new("books literature reading", &["books", "bookstodon", "reading"]).with_community("lemmy.world/c/books"));

        // ── Gaming ──
        m.insert("gaming", SourceConfig::new("gaming", &["gaming", "videogames", "gamedev"]).with_community("lemmy.world/c/gaming"));
        m.insert("retrogaming", SourceConfig::new("retro gaming", &["retrogaming", "retro", "emulation"]).with_community("lemmy.world/c/retrogaming"));
        m.insert("tabletop", SourceConfig::new("tabletop board games", &["boardgames", "tabletop", "ttrpg"]).with_community("lemmy.world/c/boardgames"));
        m.insert("rpgs", SourceConfig::new("dnd rpg dungeons dragons", &["dnd", "ttrpg", "dungeonsanddragons"]).with_community("lemmy.world/c/rpg"));

        // ── Music ──
        // General Music
        m.insert("music", SourceConfig::new("music", &["music", "nowplaying", "musicians"]).with_community("lemmy.world/c/music"));
        // Indie & Alternative
        m.insert("indie", SourceConfig::new("indie alternative music", &["indiemusic", "alternativemusic", "indierock"]).with_community("lemmy.world/c/indie"));
        // Electronic
        m.insert("electronic", SourceConfig::new("electronic music", &["electronicmusic", "synth", "ambient"]).with_community("lemmy.world/c/electronicmusic"));
        // Jazz & Blues
        m.insert("jazz", SourceConfig::new("jazz blues", &["jazz", "blues", "jazzmusic"]).with_community("lemmy.world/c/jazz"));
        // Classical
        m.insert("classical", SourceConfig::new("classical music", &["classicalmusic", "orchestra", "chambermusic"]).with_community("lemmy.world/c/classicalmusic"));
        // Hip-Hop & R&B
        m.insert("hiphop", SourceConfig::new("hip hop rap rnb", &["hiphop", "rap", "rnb"]));
        // Metal & Punk
        m.insert("metal", SourceConfig::new("metal punk hardcore", &["metal", "punk", "metalcore", "heavymetal"]).with_community("lemmy.world/c/metal"));

        // ── News & Politics ──
        m.insert("news", SourceConfig::new("news", &["news", "headlines", "currentevents"]).with_community("lemmy.world/c/news"));
        m.insert("technews", SourceConfig::new("tech news technology", &["technews", "technology"]).with_community("lemmy.world/c/technology"));
        m.insert("worldnews", SourceConfig::new("world news international", &["worldnews", "international", "geopolitics"]).with_community("lemmy.world/c/worldnews"));
        m.insert("climate", SourceConfig::new("climate environment", &["climate", "climatechange", "environment", "sustainability"]).with_community("lemmy.world/c/climate"));
        m.insert("science", SourceConfig::new("science research", &["science", "research", "scicomm"]).with_community("lemmy.world/c/science"));

        // ── Technology ──
        m.insert("opensource", SourceConfig::new("open source foss", &["opensource", "foss", "github"]).with_community("lemmy.world/c/opensource"));
        m.insert("programming", SourceConfig::new("programming coding", &["programming", "coding", "dev"]).with_community("lemmy.world/c/programming"));
        m.insert("webdev", SourceConfig::new("web dev frontend", &["webdev", "webdevelopment", "javascript"]).with_community("lemmy.world/c/webdev"));
        m.insert("devops", SourceConfig::new("devops linux", &["devops", "linux", "sysadmin"]).with_community("lemmy.world/c/linux"));
        m.insert("ai", SourceConfig::new("ai ml machinelearning", &["ai", "machinelearning", "llm", "genai"]).with_community("lemmy.world/c/artificialintel"));
        m.insert("cybersecurity", SourceConfig::new("cybersecurity security", &["cybersecurity", "infosec", "hacking"]).with_community("lemmy.world/c/cybersecurity"));
        m.insert("fediverse", SourceConfig::new("fediverse activitypub", &["fediverse", "activitypub", "mastodon"]).with_feed("at://did:plc:z72i7hdynmb6y22adngq24og/app.bsky.feed.generator/whale").with_community("lemmy.world/c/fediverse"));

        // ── Sports & Fitness ──
        m.insert("sports", SourceConfig::new("sports", &["sports", "athletics"]).with_community("lemmy.world/c/sports"));
        m.insert("basketball", SourceConfig::new("basketball nba", &["basketball", "nba"]).with_community("lemmy.world/c/nba"));
        m.insert("football", SourceConfig::new("football soccer", &["football", "soccer", "premierleague"]).with_community("lemmy.world/c/soccer"));
        m.insert("running", SourceConfig::new("running", &["running", "runners", "marathon", "strava"]).with_community("lemmy.world/c/running"));
        m.insert("cycling", SourceConfig::new("cycling biking", &["cycling", "bike", "biketooter"]).with_community("lemmy.world/c/cycling"));
        m.insert("climbing", SourceConfig::new("climbing bouldering", &["climbing", "bouldering", "rockclimbing"]).with_community("lemmy.world/c/climbing"));

        // ── Lifestyle ──
        m.insert("food", SourceConfig::new("food cooking recipe", &["food", "cooking", "recipes", "foodie"]).with_community("lemmy.world/c/food"));
        m.insert("travel", SourceConfig::new("travel", &["travel", "wanderlust", "travelphotography"]).with_community("lemmy.world/c/travel"));
        m.insert("fashion", SourceConfig::new("fashion style", &["fashion", "style", "ootd"]));
        m.insert("gardening", SourceConfig::new("gardening plants", &["gardening", "plants", "bloomscrolling", "garden"]).with_community("lemmy.world/c/gardening"));
        m.insert("diy", SourceConfig::new("diy crafts woodworking", &["diy", "crafts", "maker", "woodworking"]).with_community("lemmy.world/c/diy"));
        m.insert("parenting", SourceConfig::new("parenting kids", &["parenting", "momlife", "dadlife"]).with_community("lemmy.world/c/parenting"));
        m.insert("mentalhealth", SourceConfig::new("mental health wellness", &["mentalhealth", "selfcare", "mindfulness", "therapy"]).with_community("lemmy.world/c/mentalhealth"));

        // ── Communities & Identity ──
        m.insert("lgbtq", SourceConfig::new("lgbtq queer", &["lgbtq", "lgbt", "queer", "trans"]).with_community("lemmy.world/c/lgbtq_plus"));
        m.insert("disability", SourceConfig::new("accessibility disability", &["accessibility", "disability", "a11y"]));
        m.insert("neurodiversity", SourceConfig::new("neurodiversity adhd autism", &["neurodiversity", "adhd", "actuallyautistic"]).with_community("lemmy.world/c/neurodiversity"));

        // ── Humor & Fun ──
        m.insert("memes", SourceConfig::new("memes", &["memes", "humor", "funny"]).with_community("lemmy.world/c/memes"));
        m.insert("comics", SourceConfig::new("comics webcomics", &["comics", "webcomics", "comicstrips"]).with_community("lemmy.world/c/comics"));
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
