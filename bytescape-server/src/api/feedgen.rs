//! Public AT Protocol feed generator.
//!
//! Publishes granular topic feeds (music genres, sports, …) as real
//! `app.bsky.feed.generator` records that anyone can look up and follow from
//! any ATProto client. Endpoints implement the standard feedgen contract:
//! `app.bsky.feed.getFeedGenerator` (self-description) and
//! `app.bsky.feed.getFeed` (feed AT URI → ranked posts).
//!
//! Population source: the `appview_posts` firehose index, matched per topic
//! by hashtag family + keyword rules (TopicDef). Ranked newest-first.

use axum::{
    extract::{Query, State},
    routing::get,
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;

use crate::AppState;

// ---------------------------------------------------------------------------
// Topic taxonomy — the granular feed catalog. Data, not logic: growing this
// list is how the catalog becomes "every genre, every sport". Rkeys are the
// permanent feed namespace (`app.bsky.feed.generator/<rkey>`) — never rename.
// ---------------------------------------------------------------------------

pub struct TopicDef {
    pub rkey: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    /// Hashtag family (matched as `#tag` word tokens).
    pub tags: &'static [&'static str],
    /// Plain-text keywords (matched as whole words).
    pub keywords: &'static [&'static str],
}

pub static TOPICS: &[TopicDef] = &[
    // ── Music ──
    TopicDef { rkey: "punk", name: "Punk", description: "Punk rock in all its forms", tags: &["punk", "punkrock", "streetpunk", "crustpunk"], keywords: &["punk"] },
    TopicDef { rkey: "ska", name: "Ska", description: "Ska, ska-punk, two-tone, and the whole rude world", tags: &["ska", "skacore", "skapunk", "twotone", "ska2tone"], keywords: &["ska", "skanking"] },
    TopicDef { rkey: "hardcore", name: "Hardcore", description: "Hardcore punk and heavy breakdowns", tags: &["hardcore", "hardcorepunk", "hxc", "beatdown"], keywords: &["hardcore"] },
    TopicDef { rkey: "metal", name: "Metal", description: "Metal across all subgenres", tags: &["metal", "heavymetal", "metalmusic"], keywords: &["metal"] },
    TopicDef { rkey: "death-metal", name: "Death Metal", description: "Death metal and its brutal descendants", tags: &["deathmetal", "deathmetal, brutaldeath", "osdm"], keywords: &["death metal"] },
    TopicDef { rkey: "black-metal", name: "Black Metal", description: "Black metal, raw and atmospheric", tags: &["blackmetal", "atmosphericblack", "rawblack"], keywords: &["black metal"] },
    TopicDef { rkey: "doom", name: "Doom", description: "Doom, stoner, and sludge — slow and heavy", tags: &["doom", "doommetal", "stonerdoom", "sludge"], keywords: &["doom", "stoner rock"] },
    TopicDef { rkey: "thrash", name: "Thrash", description: "Thrash metal and speed", tags: &["thrash", "thrashmetal", "speedmetal"], keywords: &["thrash"] },
    TopicDef { rkey: "prog-metal", name: "Prog Metal", description: "Progressive metal and technical heaviness", tags: &["progmetal", "progressivemetal", "techdeath"], keywords: &["prog metal"] },
    TopicDef { rkey: "metalcore", name: "Metalcore", description: "Metalcore and modern heavy", tags: &["metalcore", "djent", "modernmetal"], keywords: &["metalcore"] },
    TopicDef { rkey: "post-hardcore", name: "Post-Hardcore", description: "Post-hardcore and its descendants", tags: &["posthardcore", "phc", "swancore"], keywords: &["post-hardcore", "post hardcore"] },
    TopicDef { rkey: "emo", name: "Emo", description: "Emo, midwest emo, and feelings with pedals", tags: &["emo", "emocore", "midwestemo", "emoscreamo"], keywords: &["emo"] },
    TopicDef { rkey: "pop-punk", name: "Pop Punk", description: "Pop punk and its hooks", tags: &["poppunk", "easycore", "poppunkers"], keywords: &["pop punk", "pop-punk"] },
    TopicDef { rkey: "indie", name: "Indie", description: "Indie rock and indie pop", tags: &["indie", "indierock", "indiepop", "diy"], keywords: &["indie"] },
    TopicDef { rkey: "shoegaze", name: "Shoegaze", description: "Shoegaze, dream pop, and walls of reverb", tags: &["shoegaze", "dreampop", "gazegaze"], keywords: &["shoegaze", "dream pop"] },
    TopicDef { rkey: "post-punk", name: "Post-Punk", description: "Post-punk and cold wave", tags: &["postpunk", "coldwave", "deathrock"], keywords: &["post-punk", "post punk"] },
    TopicDef { rkey: "new-wave", name: "New Wave", description: "New wave and synth-driven pop", tags: &["newwave", "synthpop", "80spop"], keywords: &["new wave"] },
    TopicDef { rkey: "synthwave", name: "Synthwave", description: "Synthwave, retrowave, and neon nights", tags: &["synthwave", "retrowave", "outrun"], keywords: &["synthwave", "retrowave"] },
    TopicDef { rkey: "darkwave", name: "Darkwave", description: "Darkwave and shadowy synths", tags: &["darkwave", "darkwaves", "coldwave"], keywords: &["darkwave"] },
    TopicDef { rkey: "goth", name: "Goth", description: "Goth, deathrock, and the darker side", tags: &["goth", "gothmusic", "deathrock", "gothic"], keywords: &["goth"] },
    TopicDef { rkey: "industrial", name: "Industrial", description: "Industrial, EBM, and machine music", tags: &["industrial", "ebm", "industrialmusic", "noise"], keywords: &["industrial"] },
    TopicDef { rkey: "grunge", name: "Grunge", description: "Grunge and 90s alternative heaviness", tags: &["grunge", "90srock", "alternativerock"], keywords: &["grunge"] },
    TopicDef { rkey: "garage", name: "Garage", description: "Garage rock and raw energy", tags: &["garage", "garagerock", "garagerockrevival"], keywords: &["garage rock"] },
    TopicDef { rkey: "psych-rock", name: "Psych Rock", description: "Psychedelic rock and mind-expanding jams", tags: &["psychrock", "psychedelic", "psych", "krautrock"], keywords: &["psychedelic rock", "psych rock"] },
    TopicDef { rkey: "folk-punk", name: "Folk Punk", description: "Folk punk and acoustic rebellion", tags: &["folkpunk", "folkpunk", "anarchopunk"], keywords: &["folk punk", "folk-punk"] },
    TopicDef { rkey: "rockabilly", name: "Rockabilly", description: "Rockabilly, psychobilly, and roots rock", tags: &["rockabilly", "psychobilly", "rootsrock"], keywords: &["rockabilly"] },
    TopicDef { rkey: "rock", name: "Rock", description: "Rock and roll, broadly", tags: &["rock", "rocknroll", "rockandroll"], keywords: &["rock"] },
    TopicDef { rkey: "jazz", name: "Jazz", description: "Jazz in all its eras and styles", tags: &["jazz", "jazzmusic", "bebop", "freejazz"], keywords: &["jazz"] },
    TopicDef { rkey: "blues", name: "Blues", description: "Blues, from Delta to electric", tags: &["blues", "bluesmusic", "deltablues", "bluesrock"], keywords: &["blues"] },
    TopicDef { rkey: "soul", name: "Soul", description: "Soul, Motown, and R&B roots", tags: &["soul", "motown", "soulmusic"], keywords: &["soul"] },
    TopicDef { rkey: "funk", name: "Funk", description: "Funk and the pocket", tags: &["funk", "funkmusic", "groove"], keywords: &["funk"] },
    TopicDef { rkey: "disco", name: "Disco", description: "Disco and its afterlife", tags: &["disco", "discomusic", "nudisco"], keywords: &["disco"] },
    TopicDef { rkey: "house", name: "House", description: "House music and its many rooms", tags: &["house", "housemusic", "deephouse", "techhouse"], keywords: &["house music"] },
    TopicDef { rkey: "techno", name: "Techno", description: "Techno, raw and hypnotic", tags: &["techno", "technomusic", "detroittechno"], keywords: &["techno"] },
    TopicDef { rkey: "dnb", name: "Drum & Bass", description: "Drum & bass, jungle, and breakbeats", tags: &["dnb", "drumandbass", "jungle", "breakbeat"], keywords: &["drum and bass", "drum & bass"] },
    TopicDef { rkey: "dubstep", name: "Dubstep", description: "Dubstep and bass weight", tags: &["dubstep", "140", "bassmusic"], keywords: &["dubstep"] },
    TopicDef { rkey: "hip-hop", name: "Hip-Hop", description: "Hip-hop culture and rap music", tags: &["hiphop", "hiphopculture", "rap", "boombap"], keywords: &["hip-hop", "hip hop"] },
    TopicDef { rkey: "rnb", name: "R&B", description: "Rhythm and blues, modern and classic", tags: &["rnb", "rnbmusic", "randb"], keywords: &["r&b", "rnb"] },
    TopicDef { rkey: "pop", name: "Pop", description: "Pop music and pop discourse", tags: &["pop", "popmusic", "poptimism"], keywords: &["pop music"] },
    TopicDef { rkey: "hyperpop", name: "Hyperpop", description: "Hyperpop and maximalist pop futures", tags: &["hyperpop", "pcmusic", "glitchcore"], keywords: &["hyperpop"] },
    TopicDef { rkey: "k-pop", name: "K-Pop", description: "Korean pop and its fandoms", tags: &["kpop", "kpopfan", "kpoptwitter"], keywords: &["k-pop", "kpop"] },
    TopicDef { rkey: "j-pop", name: "J-Pop", description: "Japanese pop and city pop", tags: &["jpop", "citypop", "jrock"], keywords: &["j-pop", "jpop"] },
    TopicDef { rkey: "reggae", name: "Reggae", description: "Reggae, dub, and dancehall", tags: &["reggae", "dub", "dancehall", "soundsystem"], keywords: &["reggae"] },
    TopicDef { rkey: "afrobeats", name: "Afrobeats", description: "Afrobeats, highlife, and African grooves", tags: &["afrobeats", "highlife", "afropop"], keywords: &["afrobeats"] },
    TopicDef { rkey: "latin", name: "Latin", description: "Latin music — salsa, cumbia, and beyond", tags: &["latin", "salsa", "cumbia", "latinmusic"], keywords: &["salsa", "cumbia"] },
    TopicDef { rkey: "classical", name: "Classical", description: "Classical music and composition", tags: &["classical", "classicalmusic", "composer", "orchestra"], keywords: &["classical"] },
    TopicDef { rkey: "game-music", name: "Game Music", description: "Video game soundtracks and VGM", tags: &["gamemusic", "vgm", "soundtrack", "ost"], keywords: &["game music", "soundtrack"] },
    TopicDef { rkey: "chiptune", name: "Chiptune", description: "Chiptune, 8-bit, and retro consoles", tags: &["chiptune", "8bit", "chipmusic", "demoscene"], keywords: &["chiptune"] },
    TopicDef { rkey: "ambient", name: "Ambient", description: "Ambient, drone, and quiet spaces", tags: &["ambient", "drone", "ambientmusic", "minimalism"], keywords: &["ambient"] },
    TopicDef { rkey: "folk", name: "Folk", description: "Folk, americana, and roots music", tags: &["folk", "folkmusic", "americana", "bluegrass"], keywords: &["folk"] },
    TopicDef { rkey: "country", name: "Country", description: "Country music and its outlaws", tags: &["country", "countrymusic", "outlawcountry"], keywords: &["country music"] },
    TopicDef { rkey: "experimental", name: "Experimental", description: "Experimental and avant-garde music", tags: &["experimental", "experimentalmusic", "avantgarde", "noisemusic"], keywords: &["experimental music"] },
    // ── Sports ──
    TopicDef { rkey: "hockey", name: "Hockey", description: "Ice hockey — NHL and beyond", tags: &["hockey", "icehockey", "nhl", "hockeytwitter"], keywords: &["hockey"] },
    TopicDef { rkey: "field-hockey", name: "Field Hockey", description: "Field hockey", tags: &["fieldhockey", "hockeysport"], keywords: &["field hockey"] },
    TopicDef { rkey: "soccer", name: "Soccer", description: "Association football worldwide", tags: &["soccer", "football", "epl", "laliga", "mls"], keywords: &["soccer"] },
    TopicDef { rkey: "american-football", name: "American Football", description: "NFL and college football", tags: &["nfl", "americanfootball", "collegefootball", "cfb"], keywords: &["football"] },
    TopicDef { rkey: "basketball", name: "Basketball", description: "NBA, WNBA, and hoops everywhere", tags: &["basketball", "nba", "wnba", "euroleague"], keywords: &["basketball"] },
    TopicDef { rkey: "baseball", name: "Baseball", description: "MLB and baseball worldwide", tags: &["baseball", "mlb", "npb", "kbo"], keywords: &["baseball"] },
    TopicDef { rkey: "cricket", name: "Cricket", description: "Cricket — Test, ODI, T20", tags: &["cricket", "testcricket", "t20", "ipl"], keywords: &["cricket"] },
    TopicDef { rkey: "rugby", name: "Rugby", description: "Rugby union and league", tags: &["rugby", "rugbyunion", "rugbyleague", "sixnations"], keywords: &["rugby"] },
    TopicDef { rkey: "tennis", name: "Tennis", description: "Tennis — Grand Slams and the tour", tags: &["tennis", "atp", "wta", "rolandgarros"], keywords: &["tennis"] },
    TopicDef { rkey: "golf", name: "Golf", description: "Golf — PGA and the links", tags: &["golf", "pgatour", "golfing"], keywords: &["golf"] },
    TopicDef { rkey: "disc-golf", name: "Disc Golf", description: "Disc golf and frisbee golf", tags: &["discgolf", "frisbeegolf", "discgolfislife", "dgc"], keywords: &["disc golf", "frisbee golf"] },
    TopicDef { rkey: "ultimate", name: "Ultimate", description: "Ultimate frisbee and the spirit of the game", tags: &["ultimate", "ultimatefrisbee", "ultimatenation"], keywords: &["ultimate frisbee"] },
    TopicDef { rkey: "curling", name: "Curling", description: "Curling — the roaring game", tags: &["curling", "curlingcommunity", "brooms"], keywords: &["curling"] },
    TopicDef { rkey: "bowling", name: "Bowling", description: "Bowling — tenpin and beyond", tags: &["bowling", "bowlingcommunity", "pba"], keywords: &["bowling"] },
    TopicDef { rkey: "skiing", name: "Skiing", description: "Skiing — alpine, nordic, and backcountry", tags: &["skiing", "ski", "alpineskiing", "backcountry"], keywords: &["skiing"] },
    TopicDef { rkey: "snowboarding", name: "Snowboarding", description: "Snowboarding and pow days", tags: &["snowboarding", "snowboard", "powday"], keywords: &["snowboarding"] },
    TopicDef { rkey: "skateboarding", name: "Skateboarding", description: "Skateboarding culture and spots", tags: &["skateboarding", "skate", "skatelife", "skateboard"], keywords: &["skateboarding"] },
    TopicDef { rkey: "figure-skating", name: "Figure Skating", description: "Figure skating and ice dance", tags: &["figureskating", "iceskating", "icedance"], keywords: &["figure skating"] },
    TopicDef { rkey: "cycling", name: "Cycling", description: "Cycling — road, track, and commuter life", tags: &["cycling", "bikes", "roadcycling", "bikelife"], keywords: &["cycling"] },
    TopicDef { rkey: "bmx", name: "BMX", description: "BMX racing and freestyle", tags: &["bmx", "bmxfreestyle", "bmxlife"], keywords: &["bmx"] },
    TopicDef { rkey: "running", name: "Running", description: "Running and the runner community", tags: &["running", "runner", "runnersofbluesky", "trailrunning"], keywords: &["running"] },
    TopicDef { rkey: "triathlon", name: "Triathlon", description: "Triathlon and multisport", tags: &["triathlon", "swimbikerun", "ironman"], keywords: &["triathlon"] },
    TopicDef { rkey: "swimming", name: "Swimming", description: "Swimming and open water", tags: &["swimming", "swimlife", "openwater"], keywords: &["swimming"] },
    TopicDef { rkey: "surfing", name: "Surfing", description: "Surfing and surf culture", tags: &["surfing", "surf", "surflife", "waves"], keywords: &["surfing"] },
    TopicDef { rkey: "climbing", name: "Climbing", description: "Rock climbing and mountaineering", tags: &["climbing", "rockclimbing", "bouldering", "alpinism"], keywords: &["climbing"] },
    TopicDef { rkey: "martial-arts", name: "Martial Arts", description: "Martial arts — striking and grappling", tags: &["martialarts", "bjj", "judo", "karate", "muaythai"], keywords: &["martial arts"] },
    TopicDef { rkey: "boxing", name: "Boxing", description: "Boxing and the sweet science", tags: &["boxing", "boxingtwitter", "pugilism"], keywords: &["boxing"] },
    TopicDef { rkey: "mma", name: "MMA", description: "Mixed martial arts and the cage", tags: &["mma", "ufc", "bellator", "grappling"], keywords: &["mma"] },
    TopicDef { rkey: "wrestling", name: "Wrestling", description: "Pro wrestling and grappling", tags: &["wrestling", "prowrestling", "aew", "wwe"], keywords: &["wrestling"] },
    TopicDef { rkey: "volleyball", name: "Volleyball", description: "Volleyball — indoor and beach", tags: &["volleyball", "beachvolleyball", "ncaavb"], keywords: &["volleyball"] },
    TopicDef { rkey: "motorsport", name: "Motorsport", description: "Motorsport across all series", tags: &["motorsport", "racing", "motorsports"], keywords: &["motorsport", "racing"] },
    TopicDef { rkey: "formula-1", name: "Formula 1", description: "Formula 1 and open-wheel racing", tags: &["f1", "formula1", "f1twitter", "indyCar"], keywords: &["formula 1", "formula one"] },
    TopicDef { rkey: "esports", name: "Esports", description: "Competitive gaming and esports", tags: &["esports", "competitivegaming", "esportstwitter"], keywords: &["esports"] },
    TopicDef { rkey: "speedrunning", name: "Speedrunning", description: "Speedrunning and going fast", tags: &["speedrunning", "speedrun", "gdq"], keywords: &["speedrunning"] },
    TopicDef { rkey: "chess", name: "Chess", description: "Chess — over the board and online", tags: &["chess", "chesstwitter", "chesspunks"], keywords: &["chess"] },
    TopicDef { rkey: "poker", name: "Poker", description: "Poker and the felt", tags: &["poker", "pokerlife", "wsop"], keywords: &["poker"] },
];

/// Find a topic by generator record rkey.
pub fn find_topic(rkey: &str) -> Option<&'static TopicDef> {
    TOPICS.iter().find(|t| t.rkey == rkey)
}

/// Case-insensitive text-match regex for a topic's tag family + keywords.
/// Tags match as `#tag` tokens; keywords as whole words. Boundaries use
/// POSIX classes, not `\b` — Postgres ARE treats `\b` as backspace.
pub fn topic_regex(t: &TopicDef) -> String {
    let tags: Vec<String> = t
        .tags
        .iter()
        .map(|x| format!("#{}([^[:alnum:]]|$)", x))
        .collect();
    let kws: Vec<String> = t
        .keywords
        .iter()
        .map(|x| format!("(^|[^[:alnum:]]){}([^[:alnum:]]|$)", x))
        .collect();
    format!("(?i)({}|{})", tags.join("|"), kws.join("|"))
}

fn service_did(state: &AppState) -> String {
    format!("did:web:feeds.{}", state.config.domain)
}

#[derive(Deserialize)]
pub struct FeedQuery {
    pub feed: String,
    pub limit: Option<usize>,
    pub cursor: Option<String>,
}

#[derive(Deserialize)]
pub struct GenQuery {
    pub feed: String,
}

fn parse_rkey(feed: &str) -> Option<&str> {
    feed.rsplit('/').next().filter(|s| !s.is_empty())
}

fn encode_cursor(offset: usize) -> String {
    base64::Engine::encode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, offset.to_string())
}

fn decode_cursor(cursor: &str) -> usize {
    base64::Engine::decode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, cursor)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

/// Minimal but valid `app.bsky.feed.defs#postView` from an appview row.
fn post_view(row: &AppviewRow) -> Value {
    let mut record = json!({
        "$type": "app.bsky.feed.post",
        "text": row.text.clone().unwrap_or_default(),
        "createdAt": row.created_at.map(|c| c.to_rfc3339()).unwrap_or_default(),
    });
    if let Some(embeds) = &row.embeds {
        if let Some(embed) = bluesky_embed(embeds) {
            record["embed"] = embed;
        }
    }
    json!({
        "uri": row.uri,
        "cid": row.cid,
        "author": {
            "did": row.author_did,
            "handle": row.author_handle.clone().unwrap_or_else(|| "unknown".to_string()),
        },
        "record": record,
        "likeCount": row.like_count.unwrap_or(0),
        "repostCount": row.repost_count.unwrap_or(0),
        "replyCount": row.reply_count.unwrap_or(0),
        "indexedAt": row.created_at.map(|c| c.to_rfc3339()).unwrap_or_default(),
    })
}

/// Pass through the common image/external embed shapes for client rendering.
fn bluesky_embed(embeds: &Value) -> Option<Value> {
    if let Some(imgs) = embeds.get("images").and_then(|v| v.as_array()) {
        let images: Vec<Value> = imgs
            .iter()
            .map(|i| {
                json!({
                    "alt": i.get("alt").and_then(|v| v.as_str()).unwrap_or(""),
                    "image": i.get("thumb").or_else(|| i.get("fullsize")).cloned().unwrap_or(Value::Null),
                })
            })
            .collect();
        return Some(json!({ "$type": "app.bsky.embed.images", "images": images }));
    }
    if let Some(ext) = embeds.get("external") {
        return Some(json!({
            "$type": "app.bsky.embed.external",
            "external": {
                "uri": ext.get("uri").cloned().unwrap_or(Value::Null),
                "title": ext.get("title").cloned().unwrap_or(Value::Null),
                "description": ext.get("description").cloned().unwrap_or(Value::Null),
            }
        }));
    }
    None
}

#[derive(sqlx::FromRow)]
struct AppviewRow {
    uri: String,
    cid: String,
    author_did: String,
    author_handle: Option<String>,
    text: Option<String>,
    created_at: Option<chrono::DateTime<chrono::Utc>>,
    embeds: Option<Value>,
    like_count: Option<i64>,
    repost_count: Option<i64>,
    reply_count: Option<i64>,
}

/// GET /xrpc/app.bsky.feed.getFeedGenerator — feedgen self-description.
async fn get_feed_generator(
    State(state): State<AppState>,
    Query(q): Query<GenQuery>,
) -> Json<Value> {
    let rkey = parse_rkey(&q.feed).unwrap_or("");
    let known = find_topic(rkey).is_some();
    Json(json!({
        "isOnline": true,
        "isValid": known,
        "did": service_did(&state),
    }))
}

/// GET /xrpc/app.bsky.feed.getFeed — the ranked topic feed.
async fn get_feed(
    State(state): State<AppState>,
    Query(q): Query<FeedQuery>,
) -> Result<Json<Value>, (axum::http::StatusCode, Json<Value>)> {
    let rkey = parse_rkey(&q.feed).unwrap_or("");
    let topic = find_topic(rkey).ok_or_else(|| {
        (
            axum::http::StatusCode::NOT_FOUND,
            Json(json!({ "error": "UnknownFeed", "message": format!("Unknown feed: {}", rkey) })),
        )
    })?;

    let limit = q.limit.unwrap_or(50).clamp(1, 100) as i64;
    let offset = decode_cursor(q.cursor.as_deref().unwrap_or("")) as i64;
    let regex = topic_regex(topic);

    let rows = sqlx::query_as::<_, AppviewRow>(
        r#"SELECT uri, cid, author_did, author_handle, text, created_at, embeds,
                  like_count::bigint, repost_count::bigint, reply_count::bigint
           FROM appview_posts
           WHERE reply_parent IS NULL AND text IS NOT NULL AND text != ''
             AND author_handle IS NOT NULL AND author_handle != ''
             AND created_at <= now()
             AND (labels IS NULL OR (labels::text NOT LIKE '%porn%'
                  AND labels::text NOT LIKE '%nsfw%'
                  AND labels::text NOT LIKE '%sexual%'
                  AND labels::text NOT LIKE '%!warn%'))
             AND text ~* $1
           ORDER BY created_at DESC NULLS LAST
           LIMIT $2 OFFSET $3"#,
    )
    .bind(&regex)
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.db)
    .await
    .map_err(|e| {
        (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "InternalError", "message": e.to_string() })),
        )
    })?;

    let feed: Vec<Value> = rows.iter().map(|r| json!({ "post": post_view(r) })).collect();
    let cursor = if rows.len() as i64 == limit {
        Some(encode_cursor((offset + limit) as usize))
    } else {
        None
    };

    Ok(Json(json!({
        "feed": feed,
        "cursor": cursor,
    })))
}

/// The public feedgen surface (unauthenticated by design — feeds are for
/// everyone).
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/xrpc/app.bsky.feed.getFeedGenerator", get(get_feed_generator))
        .route("/xrpc/app.bsky.feed.getFeed", get(get_feed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn topic_lookup_by_rkey() {
        assert!(find_topic("punk").is_some());
        assert!(find_topic("disc-golf").is_some());
        assert!(find_topic("does-not-exist").is_none());
    }

    #[test]
    fn regex_matches_tags_and_keywords() {
        let re = regex::Regex::new(&topic_regex(find_topic("ska").unwrap())).unwrap();
        assert!(re.is_match("#ska tonight"));
        assert!(re.is_match("SKA-PUNK forever"));
        assert!(re.is_match("a ska show"));
        assert!(!re.is_match("the skater landed it"));
    }

    #[test]
    fn cursor_roundtrip() {
        assert_eq!(decode_cursor(&encode_cursor(150)), 150);
    }
}
