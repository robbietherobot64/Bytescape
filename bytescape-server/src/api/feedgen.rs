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
    http::HeaderMap,
    routing::{get, post},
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
    TopicDef { rkey: "death-metal", name: "Death Metal", description: "Death metal and its brutal descendants", tags: &["deathmetal", "brutaldeath", "osdm"], keywords: &["death metal"] },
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
    TopicDef { rkey: "folk-punk", name: "Folk Punk", description: "Folk punk and acoustic rebellion", tags: &["folkpunk", "anarchopunk"], keywords: &["folk punk", "folk-punk"] },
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
    TopicDef { rkey: "skateboarding", name: "Skateboarding", description: "Skateboarding culture and spots", tags: &["skateboarding", "skate", "skatelife", "skateboard"], keywords: &["skateboarding", "skateboard"] },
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
    // ── Interests & culture ──
    TopicDef { rkey: "photography", name: "Photography", description: "Photography — cameras, craft, and the image", tags: &["photography", "photo", "photographer", "believeinfilm"], keywords: &["photography", "photos"] },
    TopicDef { rkey: "cats", name: "Cats", description: "Cats, always", tags: &["cats", "catsofmastodon", "caturday", "catsky"], keywords: &["cats", "kitten"] },
    TopicDef { rkey: "wildlife", name: "Wildlife", description: "Wildlife, nature, and the wild world", tags: &["wildlife", "nature", "naturephotography", "wildlifephotography"], keywords: &["wildlife"] },
    TopicDef { rkey: "science", name: "Science", description: "Science, research, and scicomm", tags: &["science", "research", "scicomm", "sciencetwitter"], keywords: &["science", "research"] },
    TopicDef { rkey: "climate", name: "Climate", description: "Climate, environment, and sustainability", tags: &["climatechange", "environment", "sustainability"], keywords: &[] },
    TopicDef { rkey: "tech-news", name: "Tech News", description: "Technology news and discourse", tags: &["technews", "tech", "technology", "techtwitter"], keywords: &["technology"] },
    TopicDef { rkey: "open-source", name: "Open Source", description: "Open source, FOSS, and software freedom", tags: &["opensource", "foss", "github", "open"], keywords: &["open source"] },
    TopicDef { rkey: "programming", name: "Programming", description: "Programming and software craft", tags: &["programming", "coding", "dev", "software"], keywords: &["programming", "coding"] },
    TopicDef { rkey: "devops", name: "DevOps", description: "DevOps, Linux, and infrastructure", tags: &["devops", "linux", "sysadmin", "kubernetes"], keywords: &["devops", "linux"] },
    TopicDef { rkey: "ai", name: "AI", description: "AI, machine learning, and LLMs", tags: &["ai", "machinelearning", "llm", "genai"], keywords: &["artificial intelligence"] },
    TopicDef { rkey: "webdev", name: "Web Dev", description: "Web development and frontend", tags: &["webdev", "webdevelopment", "javascript", "frontend"], keywords: &["webdev"] },
    TopicDef { rkey: "gaming", name: "Gaming", description: "Video games and gaming culture", tags: &["gaming", "videogames", "games", "gamedev"], keywords: &["gaming"] },
    TopicDef { rkey: "retro-gaming", name: "Retro Gaming", description: "Retro games and emulation", tags: &["retrogaming", "retro", "emulation", "retrogames"], keywords: &["retro gaming"] },
    // "board" is deliberately absent: it matched "Advisory Board Meeting",
    // "board of directors", etc. — institutional prose, not board games.
    TopicDef { rkey: "tabletop", name: "Tabletop", description: "Board games and tabletop", tags: &["tabletop", "boardgames", "boardgaming"], keywords: &["board games", "board game"] },
    TopicDef { rkey: "rpgs", name: "TTRPGs", description: "D&D, TTRPGs, and tabletop roleplaying", tags: &["ttrpg", "dnd", "rpg", "dungeonsanddragons"], keywords: &["dungeons"] },
    TopicDef { rkey: "mental-health", name: "Mental Health", description: "Mental health, wellness, and care", tags: &["mentalhealth", "selfcare", "therapy", "wellness"], keywords: &["mental health"] },
    TopicDef { rkey: "neurodiversity", name: "Neurodiversity", description: "Neurodiversity, ADHD, and autism", tags: &["neurodiversity", "adhd", "autism", "actuallyautistic"], keywords: &["neurodivergent"] },
    TopicDef { rkey: "gardening", name: "Gardening", description: "Gardens, plants, and growing things", tags: &["gardening", "plants", "garden", "bloomscrolling"], keywords: &["gardening"] },
    TopicDef { rkey: "diy", name: "DIY", description: "DIY, crafts, and making", tags: &["diy", "crafts", "woodworking", "maker"], keywords: &["diy"] },
    TopicDef { rkey: "memes", name: "Memes", description: "Memes, humor, and the internet's best", tags: &["memes", "humor", "funny"], keywords: &["memes"] },
    TopicDef { rkey: "comics", name: "Comics", description: "Comics and webcomics", tags: &["comics", "webcomics", "comicstrips"], keywords: &["comics"] },
    TopicDef { rkey: "books", name: "Books", description: "Books, reading, and literature", tags: &["books", "reading", "literature", "bookstodon"], keywords: &["books"] },
    TopicDef { rkey: "movies", name: "Movies", description: "Movies, film, and cinema", tags: &["movies", "film", "cinema", "letterboxd"], keywords: &["movies"] },
    TopicDef { rkey: "history", name: "History", description: "History and the past", tags: &["history", "histodons", "todayinhistory"], keywords: &["history"] },
    TopicDef { rkey: "fediverse", name: "Fediverse", description: "Fediverse and decentralized social discourse", tags: &["fediverse", "activitypub", "atproto", "decentralized"], keywords: &["fediverse"] },
    // ── Picker interests (every picker interest is a topic) ──
    TopicDef { rkey: "dogs", name: "Dogs", description: "Dogs, good dogs", tags: &["dogs", "dogsofmastodon", "dogsky"], keywords: &["dogs"] },
    TopicDef { rkey: "birds", name: "Birds", description: "Birds, birding, and bird photography", tags: &["birds", "birding", "birdphotography"], keywords: &["birds", "birding"] },
    TopicDef { rkey: "art", name: "Art & Illustration", description: "Art, illustration, and the making of it", tags: &["art", "illustration", "mastoart", "digitalart"], keywords: &["art", "illustration"] },
    TopicDef { rkey: "writing", name: "Writing & Poetry", description: "Writing, poetry, and the writing life", tags: &["writing", "poetry", "writingcommunity", "amwriting"], keywords: &["writing", "poetry"] },
    TopicDef { rkey: "music", name: "General Music", description: "Music, all of it", tags: &["music", "nowplaying", "musicians"], keywords: &["music"] },
    TopicDef { rkey: "electronic", name: "Electronic", description: "Electronic music, synths, and ambient", tags: &["electronicmusic", "synth", "ambient"], keywords: &["electronic", "synth"] },
    TopicDef { rkey: "news", name: "General News", description: "News and headlines", tags: &["news", "headlines", "currentevents"], keywords: &["news"] },
    TopicDef { rkey: "worldnews", name: "World News", description: "World news and geopolitics", tags: &["worldnews", "international", "geopolitics"], keywords: &["world news", "geopolitics"] },
    TopicDef { rkey: "cybersecurity", name: "Cybersecurity", description: "Security, infosec, and hacking", tags: &["cybersecurity", "infosec", "hacking"], keywords: &["cybersecurity", "infosec"] },
    TopicDef { rkey: "sports", name: "General Sports", description: "Sports, all of them", tags: &["sports", "athletics"], keywords: &["sports"] },
    TopicDef { rkey: "football", name: "Football (Soccer)", description: "Football — the beautiful game", tags: &["football", "soccer", "premierleague"], keywords: &["football", "soccer"] },
    TopicDef { rkey: "food", name: "Food & Cooking", description: "Food, cooking, and recipes", tags: &["food", "cooking", "recipes", "foodie"], keywords: &["cooking", "recipes"] },
    TopicDef { rkey: "travel", name: "Travel", description: "Travel and wanderlust", tags: &["travel", "wanderlust", "travelphotography"], keywords: &["travel"] },
    TopicDef { rkey: "fashion", name: "Fashion", description: "Fashion, style, and ootd", tags: &["fashion", "style", "ootd"], keywords: &["fashion"] },
    TopicDef { rkey: "parenting", name: "Parenting", description: "Parenting and family life", tags: &["parenting", "momlife", "dadlife"], keywords: &["parenting"] },
    TopicDef { rkey: "lgbtq", name: "LGBTQ+", description: "LGBTQ+ life and community", tags: &["lgbtq", "lgbt", "queer", "trans"], keywords: &["lgbtq", "queer"] },
    TopicDef { rkey: "disability", name: "Disability & Accessibility", description: "Disability and accessibility advocacy", tags: &["accessibility", "disability"], keywords: &["accessibility", "disability"] },
    TopicDef { rkey: "animalsfunny", name: "Funny Animals", description: "Funny animals and animal memes", tags: &["funnyanimals", "animalmemes"], keywords: &["funny animals"] },

    // ── Animals & Pets (expanded 2026-10-31) ──
    TopicDef { rkey: "rats", name: "Rats", description: "Pet rats and rattit energy", tags: &["rats", "petrats", "rattit", "ratsofinstagram"], keywords: &["rats", "pet rat"] },
    TopicDef { rkey: "hamsters", name: "Hamsters", description: "Hamsters and their tiny worlds", tags: &["hamsters", "hamster", "hamstercare"], keywords: &["hamster", "hamsters"] },
    TopicDef { rkey: "guinea-pigs", name: "Guinea Pigs", description: "Guinea pigs and their wheeks", tags: &["guineapigs", "guineapig", "guineapigsofinstagram"], keywords: &["guinea pig", "guinea pigs"] },
    TopicDef { rkey: "spiders", name: "Spiders", description: "Spiders, tarantulas, and arachnid appreciation", tags: &["spiders", "tarantulas", "arachnids", "spiderbro"], keywords: &["spider", "spiders", "tarantula"] },
    TopicDef { rkey: "reptiles", name: "Reptiles", description: "Reptiles and amphibians — scaled and loved", tags: &["reptiles", "reptilesofinstagram", "herpetology", "amphibians"], keywords: &["reptile", "reptiles", "gecko"] },
    TopicDef { rkey: "snakes", name: "Snakes", description: "Snakes and snake keeping", tags: &["snakes", "snake", "snakekeeping", "snek"], keywords: &["snake", "snakes", "python"] },
    TopicDef { rkey: "fish", name: "Fish", description: "Fish keeping and fishing", tags: &["fish", "fishing", "fishkeeping", "flyfishing"], keywords: &["fish", "fishing"] },
    TopicDef { rkey: "aquariums", name: "Aquariums", description: "Aquariums, aquascaping, and reef tanks", tags: &["aquarium", "aquariums", "aquascaping", "reeftank"], keywords: &["aquarium", "aquascape"] },
    TopicDef { rkey: "marine-life", name: "Marine Life", description: "Ocean life and marine biology", tags: &["marinelife", "oceanlife", "marinebiology", "oceancleanup"], keywords: &["marine life", "ocean"] },
    TopicDef { rkey: "dolphins", name: "Dolphins", description: "Dolphins and dolphin intelligence", tags: &["dolphins", "dolphin"], keywords: &["dolphin", "dolphins"] },
    TopicDef { rkey: "whales", name: "Whales", description: "Whales, whaling politics, and whale song", tags: &["whales", "whale", "orca", "whalesong"], keywords: &["whale", "whales", "orca"] },
    TopicDef { rkey: "horses", name: "Horses", description: "Horses, riding, and equestrian life", tags: &["horses", "horse", "equestrian", "horseriding"], keywords: &["horse", "horses", "equestrian"] },
    TopicDef { rkey: "farm-animals", name: "Farm Animals", description: "Farm life and farm animals", tags: &["farmanimals", "farm life", "farm sactuary", "sanctuary"], keywords: &["farm", "farm animals"] },

    // ── Gaming (expanded 2026-10-31) ──
    TopicDef { rkey: "pc-gaming", name: "PC Gaming", description: "PC gaming, builds, and benchmarks", tags: &["pcgaming", "pcbuild", "master race", "steam"], keywords: &["pc gaming", "pcbuild"] },
    TopicDef { rkey: "xbox", name: "Xbox", description: "Xbox consoles, Game Pass, and community", tags: &["xbox", "xboxgamepass", "seriesx", "gamepass"], keywords: &["xbox", "game pass"] },
    TopicDef { rkey: "playstation", name: "PlayStation", description: "PlayStation consoles and games", tags: &["playstation", "ps5", "ps4", "playstation5"], keywords: &["playstation", "ps5"] },
    TopicDef { rkey: "nintendo-switch", name: "Nintendo Switch", description: "Nintendo Switch and Nintendo games", tags: &["nintendoswitch", "switch", "nintendo", "animalcrossing"], keywords: &["nintendo", "switch"] },
    TopicDef { rkey: "vr-gaming", name: "VR Gaming", description: "Virtual reality gaming and worlds", tags: &["vrgaming", "vr", "virtualreality", "quest"], keywords: &["vr gaming", "virtual reality"] },
    TopicDef { rkey: "mobile-gaming", name: "Mobile Gaming", description: "Games on phones and tablets", tags: &["mobilegaming", "mobilegames", "iosgaming", "androidgames"], keywords: &["mobile gaming", "mobile games"] },
    TopicDef { rkey: "game-dev", name: "Game Development", description: "Making games — design, code, and art", tags: &["gamedev", "gamedevelopment", "indiedev", "gamedesign"], keywords: &["game dev", "game development"] },

    // ── Music (added 2026-10-31) ──
    TopicDef { rkey: "edm", name: "EDM", description: "Electronic dance music and festival culture", tags: &["edm", "dance", "edmfamily", "festival"], keywords: &["edm", "dance music"] },
    TopicDef { rkey: "reggaeton", name: "Reggaeton", description: "Reggaeton and Latin urban beats", tags: &["reggaeton", "latinurban", "urbano"], keywords: &["reggaeton"] },
    TopicDef { rkey: "gospel", name: "Gospel", description: "Gospel music and choir", tags: &["gospel", "gospe music", "choir", "worship"], keywords: &["gospel"] },

    // ── Sports & Fitness (added 2026-10-31) ──
    TopicDef { rkey: "lacrosse", name: "Lacrosse", description: "Lacrosse — field and box", tags: &["lacrosse", "lax", "lacrosselife"], keywords: &["lacrosse", "lax"] },
    TopicDef { rkey: "bodybuilding", name: "Bodybuilding", description: "Bodybuilding and physique training", tags: &["bodybuilding", "physique", "hypertrophy", "gym"], keywords: &["bodybuilding", "physique"] },
    TopicDef { rkey: "crossfit", name: "CrossFit", description: "CrossFit and functional fitness", tags: &["crossfit", "wod", "functionalfitness"], keywords: &["crossfit", "wod"] },
    TopicDef { rkey: "weightlifting", name: "Weightlifting", description: "Powerlifting, Olympic lifting, and strength", tags: &["weightlifting", "powerlifting", "strengthtraining", "lifting"], keywords: &["weightlifting", "powerlifting"] },
    TopicDef { rkey: "fitness", name: "Fitness", description: "General fitness and training", tags: &["fitness", "workout", "training", "fitfam"], keywords: &["fitness", "workout"] },

    // ── Home & Lifestyle (added 2026-10-31) ──
    TopicDef { rkey: "homesteading", name: "Homesteading", description: "Homesteading, self-sufficiency, and land", tags: &["homesteading", "homestead", "selfsufficiency", "growyourown"], keywords: &["homestead", "homesteading"] },
    TopicDef { rkey: "tiny-houses", name: "Tiny Houses", description: "Tiny houses and small-space living", tags: &["tinyhouse", "tinyhouses", "smallspaces", "tinyhomelife"], keywords: &["tiny house", "tiny houses"] },
    TopicDef { rkey: "vanlife", name: "Van Life", description: "Van life and vehicle dwelling", tags: &["vanlife", "vanlifedreams", "campervan", "skoolie"], keywords: &["van life", "vanlife"] },
    TopicDef { rkey: "minimalism", name: "Minimalism", description: "Minimalism and intentional living", tags: &["minimalism", "minimalist", "intentionalliving", "declutter"], keywords: &["minimalism", "minimalist"] },
    TopicDef { rkey: "sustainability", name: "Sustainability", description: "Sustainable living and green tech", tags: &["sustainability", "sustainableliving", "greenliving", "climateaction"], keywords: &["sustainability", "sustainable"] },
    TopicDef { rkey: "zero-waste", name: "Zero Waste", description: "Zero waste and low-waste living", tags: &["zerowaste", "lowwaste", "plasticfree", "refuse"], keywords: &["zero waste", "low waste"] },
    TopicDef { rkey: "thrifting", name: "Thrifting", description: "Thrift stores, secondhand, and vintage finds", tags: &["thrifting", "thrifted", "secondhand", "vintage"], keywords: &["thrift", "thrifting"] },
    TopicDef { rkey: "woodworking", name: "Woodworking", description: "Woodworking, joinery, and shop projects", tags: &["woodworking", "woodwork", "woodworker", "joinery"], keywords: &["woodworking", "woodwork"] },
    TopicDef { rkey: "pottery", name: "Pottery", description: "Pottery, ceramics, and the wheel", tags: &["pottery", "ceramics", "handmade", "potterylife"], keywords: &["pottery", "ceramics"] },
    TopicDef { rkey: "sewing", name: "Sewing", description: "Sewing, garment making, and patterns", tags: &["sewing", "sewist", "handmade", "patternmaking"], keywords: &["sewing", "sewist"] },
    TopicDef { rkey: "knitting", name: "Knitting", description: "Knitting, yarn, and cozy projects", tags: &["knitting", "knittersofinstagram", "yarn", "knit"], keywords: &["knitting", "knit"] },
    TopicDef { rkey: "crochet", name: "Crochet", description: "Crochet, amigurumi, and hooks", tags: &["crochet", "crochetersofinstagram", "amigurumi", "yarn"], keywords: &["crochet", "amigurumi"] },

    // ── Food & Drink (added 2026-10-31) ──
    TopicDef { rkey: "baking", name: "Baking", description: "Baking, bread, and pastry", tags: &["baking", "bread", "sourdough", "pastry"], keywords: &["baking", "sourdough"] },
    TopicDef { rkey: "vegan", name: "Vegan", description: "Vegan food and living", tags: &["vegan", "veganfood", "plantbased", "veganrecipes"], keywords: &["vegan", "plant based"] },
    TopicDef { rkey: "vegetarian", name: "Vegetarian", description: "Vegetarian food and recipes", tags: &["vegetarian", "veggie", "meatless", "vegetarianrecipes"], keywords: &["vegetarian"] },
    TopicDef { rkey: "coffee", name: "Coffee", description: "Coffee, espresso, and café culture", tags: &["coffee", "espresso", "specialtycoffee", "latte"], keywords: &["coffee", "espresso"] },
    TopicDef { rkey: "tea", name: "Tea", description: "Tea — all kinds, brewed and gongfu", tags: &["tea", "teatime", "matcha", "gongfutea"], keywords: &["tea", "matcha"] },
    TopicDef { rkey: "beer", name: "Beer", description: "Beer, brewing, and craft culture", tags: &["beer", "craftbeer", "brewing", "homebrew"], keywords: &["beer", "brewing"] },
    TopicDef { rkey: "wine", name: "Wine", description: "Wine, vineyards, and tasting", tags: &["wine", "winelover", "naturalwine", "sommelier"], keywords: &["wine", "vineyard"] },
    TopicDef { rkey: "cocktails", name: "Cocktails", description: "Cocktails, mixology, and bar craft", tags: &["cocktails", "mixology", "cocktailhour", "bartending"], keywords: &["cocktail", "mixology"] },

    // ── Wellness & Mind (added 2026-10-31) ──
    TopicDef { rkey: "yoga", name: "Yoga", description: "Yoga practice and philosophy", tags: &["yoga", "yogaeveryday", "asana", "yogalife"], keywords: &["yoga", "asana"] },
    TopicDef { rkey: "meditation", name: "Meditation", description: "Meditation and mindfulness practice", tags: &["meditation", "mindfulness", "meditate", "vipassana"], keywords: &["meditation", "mindfulness"] },
    TopicDef { rkey: "nutrition", name: "Nutrition", description: "Nutrition, food science, and fuel", tags: &["nutrition", "foodscience", "macros", "dietitian"], keywords: &["nutrition", "food science"] },
    TopicDef { rkey: "astrology", name: "Astrology", description: "Astrology, charts, and the zodiac", tags: &["astrology", "horoscope", "zodiac", "astrologytwitter"], keywords: &["astrology", "zodiac"] },
    TopicDef { rkey: "spirituality", name: "Spirituality", description: "Spirituality beyond any one tradition", tags: &["spirituality", "spiritual", "spiritualgrowth", "innerwork"], keywords: &["spirituality", "spiritual"] },

    // ── Communities & Identity (expanded 2026-10-31) ──
    TopicDef { rkey: "gay", name: "Gay", description: "Gay community and culture", tags: &["gay", "gaypride", "gaymen", "mlm"], keywords: &["gay"] },
    TopicDef { rkey: "lesbian", name: "Lesbian", description: "Lesbian community and culture", tags: &["lesbian", "lesbians", "wlw", "sapphic"], keywords: &["lesbian", "sapphic"] },
    TopicDef { rkey: "bisexual", name: "Bisexual", description: "Bisexual community and culture", tags: &["bisexual", "bi", "bipride", "bisexuality"], keywords: &["bisexual"] },
    TopicDef { rkey: "transgender", name: "Transgender", description: "Trans lives, rights, and community", tags: &["transgender", "trans", "transrights", "transisbeautiful"], keywords: &["trans", "transgender"] },
    TopicDef { rkey: "asexual", name: "Asexual", description: "Ace and aro-spectrum community", tags: &["asexual", "ace", "acespec", "asexuality"], keywords: &["asexual", "ace"] },
    TopicDef { rkey: "aromantic", name: "Aromantic", description: "Aromantic community and culture", tags: &["aromantic", "aro", "arospec"], keywords: &["aromantic", "aro"] },
    TopicDef { rkey: "pansexual", name: "Pansexual", description: "Pansexual community and culture", tags: &["pansexual", "pan", "panpride"], keywords: &["pansexual"] },
    TopicDef { rkey: "polyamory", name: "Polyamory", description: "Polyamory and ethical non-monogamy", tags: &["polyamory", "polyamorous", "enm", "ethicalnonmonogamy"], keywords: &["polyamory", "polyamorous"] },
    TopicDef { rkey: "nonbinary", name: "Non-Binary", description: "Non-binary and genderqueer community", tags: &["nonbinary", "enby", "genderqueer", "genderfluid"], keywords: &["nonbinary", "non-binary"] },
    TopicDef { rkey: "intersex", name: "Intersex", description: "Intersex community and advocacy", tags: &["intersex", "intersexrights", "endogonadal"], keywords: &["intersex"] },

    // ── Faith & Spirituality (added 2026-10-31) ──
    TopicDef { rkey: "christianity", name: "Christianity", description: "Christian faith, life, and discussion", tags: &["christianity", "christian", "church", "faith"], keywords: &["christian", "christianity"] },
    TopicDef { rkey: "islam", name: "Islam", description: "Muslim faith, life, and community", tags: &["islam", "muslim", "ummah", "ramadan"], keywords: &["islam", "muslim"] },
    TopicDef { rkey: "judaism", name: "Judaism", description: "Jewish faith, life, and culture", tags: &["judaism", "jewish", "torah", "shabbat"], keywords: &["judaism", "jewish"] },
    TopicDef { rkey: "hinduism", name: "Hinduism", description: "Hindu faith, philosophy, and culture", tags: &["hinduism", "hindu", "sanatandharma"], keywords: &["hindu", "hinduism"] },
    TopicDef { rkey: "buddhism", name: "Buddhism", description: "Buddhist practice, philosophy, and community", tags: &["buddhism", "buddhist", "dharma", "sangha"], keywords: &["buddhism", "buddhist"] },
    TopicDef { rkey: "atheism", name: "Atheism", description: "Atheism, secularism, and free thought", tags: &["atheism", "atheist", "secular", "humanism"], keywords: &["atheism", "atheist"] },
    TopicDef { rkey: "paganism", name: "Paganism", description: "Pagan, heathen, and earth-based paths", tags: &["paganism", "pagan", "heathen", "wicca"], keywords: &["pagan", "paganism"] },

    // ── Arts & Culture (expanded 2026-10-31) ──
    TopicDef { rkey: "theater", name: "Theater", description: "Theater, stage, and musicals", tags: &["theater", "theatre", "musicals", "broadway"], keywords: &["theater", "theatre", "musical"] },
    TopicDef { rkey: "dance", name: "Dance", description: "Dance — every style, every stage", tags: &["dance", "dancers", "choreography", "ballet"], keywords: &["dance", "ballet"] },
    TopicDef { rkey: "opera", name: "Opera", description: "Opera and the lyric stage", tags: &["opera", "operahouse", "soprano", "libretto"], keywords: &["opera"] },
    TopicDef { rkey: "architecture", name: "Architecture", description: "Architecture, buildings, and design", tags: &["architecture", "architect", "architecturedesign", "urbanism"], keywords: &["architecture", "architect"] },
    TopicDef { rkey: "anime", name: "Anime", description: "Anime — seasonal, classic, and beyond", tags: &["anime", "anitwitter", "manga", "otaku"], keywords: &["anime"] },
    TopicDef { rkey: "manga", name: "Manga", description: "Manga and comics from Japan", tags: &["manga", "mangarecommendations", "shonen", "seinen"], keywords: &["manga"] },
    TopicDef { rkey: "cartoons", name: "Cartoons", description: "Cartoons, animation, and animated film", tags: &["cartoons", "animation", "animated", "cartoon"], keywords: &["cartoon", "animation"] },
    TopicDef { rkey: "sci-fi", name: "Sci-Fi", description: "Science fiction in books, film, and TV", tags: &["scifi", "scifibooks", "sciencefiction", "speculative"], keywords: &["science fiction", "sci-fi"] },
    TopicDef { rkey: "fantasy", name: "Fantasy", description: "Fantasy worlds, books, and games", tags: &["fantasy", "fantasybooks", "epicfantasy", "worldbuilding"], keywords: &["fantasy"] },
    TopicDef { rkey: "horror", name: "Horror", description: "Horror — film, books, and games", tags: &["horror", "horrorcommunity", "horrorbooks", "spooky"], keywords: &["horror"] },
    TopicDef { rkey: "cosplay", name: "Cosplay", description: "Cosplay craft and convention life", tags: &["cosplay", "cosplayer", "cosplayers", "cosplaylife"], keywords: &["cosplay", "cosplayer"] },

    // ── Technology (expanded 2026-10-31) ──
    TopicDef { rkey: "robotics", name: "Robotics", description: "Robots, automation, and mechatronics", tags: &["robotics", "robots", "automation", "mechatronics"], keywords: &["robotics", "robots"] },
    TopicDef { rkey: "3d-printing", name: "3D Printing", description: "3D printing, printers, and printing fails", tags: &["3dprinting", "3dprinter", "fdm", "resinprinting"], keywords: &["3d printing", "3d printer"] },
    TopicDef { rkey: "data-science", name: "Data Science", description: "Data science, analysis, and visualization", tags: &["datascience", "dataanalysis", "dataviz", "machinelearning"], keywords: &["data science", "data analysis"] },
    TopicDef { rkey: "rust", name: "Rust", description: "The Rust programming language", tags: &["rust", "rustlang", "rustlang", "cargo"], keywords: &["rust", "cargo"] },
    TopicDef { rkey: "javascript", name: "JavaScript", description: "JavaScript, TypeScript, and the web stack", tags: &["javascript", "typescript", "js", "nodejs"], keywords: &["javascript", "typescript"] },
    TopicDef { rkey: "python", name: "Python", description: "Python programming and its ecosystem", tags: &["python", "python3", "pydata", "django"], keywords: &["python"] },
    TopicDef { rkey: "hardware", name: "Hardware", description: "PC hardware, components, and builds", tags: &["hardware", "pcbuild", "gpus", "cpus"], keywords: &["hardware", "gpu"] },

    // ── News & Politics (expanded 2026-10-31) ──
    TopicDef { rkey: "politics", name: "Politics", description: "Politics and policy", tags: &["politics", "policy", "government"], keywords: &["politics", "policy"] },
    TopicDef { rkey: "activism", name: "Activism", description: "Activism, organizing, and movements", tags: &["activism", "organizing", "mutualaid", "protest"], keywords: &["activism", "organizing"] },
    TopicDef { rkey: "unions", name: "Labor & Unions", description: "Labor, unions, and workers' rights", tags: &["unions", "labor", "unionize", "workersrights"], keywords: &["union", "labor"] },
    // "space" as a bare keyword is deliberately absent: it matched interior
    // prose — "adorn your space", venue names like "Evvah space" — not the
    // cosmos. Same call as dropping "board" from tabletop (Advisory Board
    // Meeting). Phrases keep the cosmos recall; #space still matches the tag.
    TopicDef { rkey: "space", name: "Space", description: "Spaceflight, exploration, and the cosmos", tags: &["space", "spaceflight", "spacex", "nasa"], keywords: &["spaceflight", "outer space", "deep space", "space exploration", "space station"] },
    TopicDef { rkey: "astronomy", name: "Astronomy", description: "Astronomy, stargazing, and astrophotography", tags: &["astronomy", "stargazing", "astrophotography", "telescope"], keywords: &["astronomy", "telescope"] },

    // ── Travel & Transport (added 2026-10-31) ──
    TopicDef { rkey: "aviation", name: "Aviation", description: "Aviation, planes, and flying", tags: &["aviation", "planes", "pilot", "avgeek"], keywords: &["aviation", "flying"] },
    TopicDef { rkey: "trains", name: "Trains", description: "Trains, rail, and transit", tags: &["trains", "rail", "railfan", "trainspotting"], keywords: &["train", "trains", "rail"] },
    TopicDef { rkey: "cars", name: "Cars", description: "Cars, car culture, and wrenching", tags: &["cars", "carsofinstagram", "carenthusiast", "jdm"], keywords: &["car", "cars"] },
    TopicDef { rkey: "motorcycles", name: "Motorcycles", description: "Motorcycles and riding", tags: &["motorcycles", "motorcycle", "bikelife", "riders"], keywords: &["motorcycle", "biker"] },
    TopicDef { rkey: "camping", name: "Camping", description: "Camping, tents, and nights outside", tags: &["camping", "camp", "backpacking", "outdoors"], keywords: &["camping", "camp"] },
    TopicDef { rkey: "hiking", name: "Hiking", description: "Hiking, trails, and the outdoors", tags: &["hiking", "hike", "trails", "hikerchat"], keywords: &["hiking", "trail"] },
    TopicDef { rkey: "scuba", name: "Scuba Diving", description: "Scuba diving and the underwater world", tags: &["scuba", "scubadiving", "diving", "padi"], keywords: &["scuba", "diving"] },

    // ── Hobbies & Collecting (added 2026-10-31) ──
    TopicDef { rkey: "puzzles", name: "Puzzles", description: "Jigsaws, crosswords, and puzzle hunts", tags: &["puzzles", "jigsawpuzzles", "crossword", "puzzlehunt"], keywords: &["puzzle", "crossword"] },
    TopicDef { rkey: "vinyl-records", name: "Vinyl Records", description: "Vinyl collecting and turntables", tags: &["vinyl", "vinylrecords", "vinylcollection", "nowspinning"], keywords: &["vinyl", "records"] },
    TopicDef { rkey: "trading-cards", name: "Trading Cards", description: "TCGs and trading card collecting", tags: &["tcg", "tradingcards", "pokemon", "mtg"], keywords: &["trading cards", "tcg"] },
    TopicDef { rkey: "model-building", name: "Model Building", description: "Scale models, miniatures, and dioramas", tags: &["modelbuilding", "scalemodels", "miniatures", "diorama"], keywords: &["model building", "miniatures"] },

    // ── Humor & Pop Culture (expanded 2026-10-31) ──
    TopicDef { rkey: "pop-culture", name: "Pop Culture", description: "Pop culture, fandoms, and the discourse", tags: &["popculture", "fandom", "entertainment"], keywords: &["pop culture", "fandom"] },

    // ── Family (expanded 2026-10-31) ──
    TopicDef { rkey: "pregnancy", name: "Pregnancy", description: "Pregnancy and trying to conceive", tags: &["pregnancy", "pregnant", "ttc", "expecting"], keywords: &["pregnancy", "pregnant"] },
    TopicDef { rkey: "homeschooling", name: "Homeschooling", description: "Homeschooling and home education", tags: &["homeschooling", "homeschool", "homeeducation"], keywords: &["homeschool", "homeschooling"] },

    // ── Style & Self-Expression (expanded 2026-10-31) ──
    TopicDef { rkey: "beauty", name: "Beauty", description: "Beauty, makeup, and skincare culture", tags: &["beauty", "makeup", "beautytips", "mua"], keywords: &["makeup", "beauty"] },
    TopicDef { rkey: "skincare", name: "Skincare", description: "Skincare routines and skin science", tags: &["skincare", "skincareroutine", "skincareaddiction"], keywords: &["skincare", "skin care"] },
    TopicDef { rkey: "tattoos", name: "Tattoos", description: "Tattoos, artists, and tattoo culture", tags: &["tattoos", "tattoo", "tattooart"], keywords: &["tattoo", "tattoos"] },
];

/// Find a topic by generator record rkey.
pub fn find_topic(rkey: &str) -> Option<&'static TopicDef> {
    TOPICS.iter().find(|t| t.rkey == rkey)
}

/// Related-tag sets R(T) per topic (topic-hashtag-sets.md §4: 46 curated bullets
/// + 9 hyphen-variant rows). Keyed by TopicDef `rkey`. `ink` is deliberately
/// absent from `tattoos` (owner 2026-12-15). DB `topic_key_terms` 'related'
/// rows seed from this once (ON CONFLICT DO NOTHING) - owner edits live in the DB.
pub static TOPIC_RELATED_SETS: &[(&str, &[&str])] = &[
("astronomy", &["telescope", "stargazing", "space", "science", "nightsky", "nasa", "astrophotography", "astrophysics"]),
("atheism", &["god", "faith", "religion", "atheist", "science", "secular", "humanism"]),
("beer", &["craftbeer", "bskybeer", "ale", "brewing", "homebrew", "drinklocal"]),
("buddhism", &["zen", "buddha", "dharma", "meditation", "dhamma", "mindfulness", "theravada", "buddhistquotes", "sangha", "vipassana"]),
("camping", &["outdoor", "outdoors", "hiking", "backpacking", "travel", "rv", "tent", "vanlife"]),
("cats", &["catsofbluesky", "catsofmastodon", "caturday", "cat", "catsky", "pets", "mastocats", "kittens"]),
("chiptune", &["c64", "zxspectrum", "vgm", "8bit", "chipmusic", "demoscene"]),
("climate", &["climatechange", "environment", "globalwarming", "climatecrisis", "climateaction", "sustainability"]),
("comics", &["comicbooks", "webcomics", "comicstrips", "marvel", "manga", "indiecomics"]),
("diy", &["electronics", "homeimprovement", "tools", "woodworking", "powertools", "crafts", "3dprinting"]),
("dogs", &["dogsofbluesky", "dog", "dogsofmastodon", "pets", "puppy"]),
("emo", &["goth", "alt", "music", "punk", "postpunk", "newwave"]),
("experimental", &["music", "ambient", "electronic", "noise", "experimentalmusic"]),
("fantasy", &["scifi", "art", "books", "booksky", "dnd", "ttrpg", "rpg", "fantasyart"]),
("fediverse", &["mastodon", "activitypub", "statistics", "misskey", "pixelfed", "peertube", "fedihelp", "socialmedia", "opensource"]),
("funk", &["soul", "jazz", "vinyl", "hiphop", "funkmusic", "soulmusic", "disco", "raregroove"]),
("gardening", &["garden", "bloomscrolling", "flowers", "plants", "lawncare", "horticulture", "growyourown", "vegetablegarden", "houseplants"]),
("hardware", &["gazewire", "technology", "quantumcomputing", "linux", "nvidia", "tools", "semiconductors", "tech", "diy", "opensource", "repair", "pcbuild"]),
("hiking", &["nature", "photography", "camping", "outdoors", "forest", "landscapephotography", "travel", "mountains", "trails", "backpacking", "hike"]),
("homesteading", &["farmlife", "gardening", "offgrid", "backyardchickens", "countrylife", "prepping", "farming", "chickens"]),
("knitting", &["crochet", "handmade", "knit", "yarn", "crafts", "fiberarts", "sewing", "textiles", "knitwear"]),
("meditation", &["mindfulness", "yoga", "spirituality", "meditate", "spiritualawakening", "consciousness", "awakening", "zen", "calm", "mentalhealth"]),
("memes", &["funny", "meme", "humor", "memesdaily", "comedy", "shitpost", "dankmemes", "relatable", "jokes"]),
("minimalism", &["photography", "art", "blackandwhite", "monochrome", "homeorganization", "declutter", "minimalist", "cleanhome", "homedecor"]),
("nutrition", &["health", "wellness", "diet", "food", "fitness", "guthealth", "cooking", "vitamins", "protein", "healthyeating"]),
("paganism", &["pagan", "pagansky", "witchsky", "occultsky", "magick", "animism", "witch", "hermeticism", "occultism", "witchcraft", "divination", "tarot"]),
("polyamory", &["enm", "ethicalnonmonogamy", "nonmonogamy", "poly", "polycule", "openrelationships", "swinging", "queer", "romance", "romanticlandia", "polyamorous", "consensualnonmonogamy"]),
("programming", &["coding", "python", "javascript", "linux", "datascience", "reactjs", "machinelearning", "java", "golang", "webdev", "rust", "software"]),
("punk", &["punkrock", "music", "punks", "rock", "postpunk", "hardcore", "newwave", "metal", "ska", "streetpunk", "punkmusic", "skapunk"]),
("rpgs", &["rpgpdfspotlight", "ttrpgs", "games", "boardgames", "cardgames", "ttrpg", "dungeonsanddragons", "gamer", "dnd", "rpg", "storygames", "pathfinder"]),
("rust", &["rustlang", "opensource", "linux", "programming", "ai", "python", "infosec", "foss", "github", "webdev", "software"]),
("ska", &["skapunk", "punk", "punkrock", "2tone", "metal", "reggae", "oi", "skacore", "punksky", "twotone", "rocksteady", "hardcore"]),
("space", &["astronomy", "science", "telescope", "nightsky", "stargazing", "nasa", "astrophotography", "stars", "galaxy", "spaceflight", "spacex"]),
("spirituality", &["consciousness", "meditation", "faith", "god", "spiritualawakening", "spiritual", "mindfulness", "yoga", "soul", "manifestation"]),
("sustainability", &["greenliving", "climatechange", "environment", "climate", "renewableenergy", "eco", "greenenergy", "cleanenergy", "recycling", "sustainableliving"]),
("tabletop", &["miniatures", "wargames", "rpg", "ttrpg", "boardgames", "dnd", "battlemech", "wargaming", "tabletopgames", "fantasy", "dndminiatures"]),
("tattoos", &["alternative", "alt", "tattoosister", "tattoo", "tattoosky", "inked", "pierced", "piercings", "piercing", "tattooart", "bodymodification"]),
("tea", &["coffee", "gongfutea", "chinesetea", "teasky", "teapot", "matcha", "teacup", "japanesetea", "infuser", "teatime"]),
("thrifting", &["shopsmall", "vinted", "goodwill", "thrift", "thrifted", "thriftstore", "thrifthaul", "secondhand", "fashion", "shopping", "upcycle", "clothing", "preloved"]),
("tiny-houses", &["prefab", "architecture", "caravan", "designs", "logcabin", "containerliving", "solarpanels", "rainwater"]),
("vanlife", &["camping", "campinglife", "offgrid", "travel", "roadtrip", "rv", "campervan", "rvlife", "skoolie", "vanconversion", "motorhome", "outdoors"]),
("vegan", &["plantbased", "vegetarian", "veganfood", "govegan", "animalrights", "dairyfree", "veganrecipes", "recipes", "veganism", "crueltyfree", "foodsky", "vegansky"]),
("webdev", &["frontend", "ai", "javascript", "css", "development", "programming", "html", "opensource", "webdesign", "coding", "typescript", "accessibility"]),
("woodworking", &["diy", "homeimprovement", "construction", "wood", "powertools", "woodwork", "carpentry", "tools", "cnc", "woodcarving", "joinery", "handmade"]),
("yoga", &["meditation", "fitness", "workout", "flexibility", "pilates", "wellness", "asana", "yogalife", "namaste", "breathwork", "mindfulness"]),
("zero-waste", &["sustainability", "sustainableliving", "plasticfree", "ecofriendly", "circularreconomy", "foodwaste", "reuse", "climatechange", "lowwaste", "byo", "refill", "minimalism"]),
("3d-printing", &["3dprinter", "3dprints", "fdm", "resin", "slicer", "prusa", "bambulalabs", "cad", "makers"]),
("folk-punk", &["music", "punk", "punkrock", "folk", "acoustic", "folkpunkshows", "acpunk", "diypunk"]),
("game-dev", &["indiedev", "gamedevelopment", "gameart", "pixelart", "godot", "unity", "unrealengine", "screenshotsaturday", "steam", "itchdev"]),
("game-music", &["vgm", "videogamemusic", "soundtrack", "ost", "chiptune", "gameaudio", "vgmusic", "retro", "sfx", "compose"]),
("nintendo-switch", &["nintendo", "switch", "zelda", "metroid", "nintendogaming", "eshop", "indiedev", "retro", "gamecollection", "octopath"]),
("pc-gaming", &["pcgames", "gaming", "pc", "pcbuild", "gamedev", "steam", "pcgamingmastodon", "hardware", "gamer", "rog", "linuxgaming"]),
("retro-gaming", &["retrogames", "arcade", "nes", "snes", "sega", "amiga", "crt", "crtgaming", "retrocomputing", "gamecollection", "pixelart"]),
("sci-fi", &["sciencefiction", "booksky", "sff", "speculativefiction", "fantasy", "asimov", "starwars", "starwarsbooks", "spaceopera", "reading"]),
("vinyl-records", &["nowspinning", "vinylcommunity", "recordplayer", "turntable", "hifi", "nowplaying", "records", "hiphop", "jazz", "collection"]),
];

/// Interest-picker ids that alias to an existing topic rkey. Topic rkeys are
/// the published generator names — they are never renamed once followed.
const INTEREST_ALIASES: &[(&str, &str)] = &[
    ("retrogaming", "retro-gaming"),
    ("hiphop", "hip-hop"),
    ("technews", "tech-news"),
    ("opensource", "open-source"),
    ("mentalhealth", "mental-health"),
];

/// Resolve an interest-picker id to its topic: every interest IS a topic.
/// Picking an interest subscribes this topic's feed plus its hashtags.
pub fn topic_for_interest(id: &str) -> Option<&'static TopicDef> {
    let rkey = INTEREST_ALIASES
        .iter()
        .find(|(i, _)| *i == id)
        .map(|(_, r)| *r)
        .unwrap_or(id);
    find_topic(rkey)
}

/// at-URI of the published generator for a topic.
pub fn topic_feed_uri(t: &TopicDef) -> String {
    format!("at://{}/app.bsky.feed.generator/{}", SERVICE_DID, t.rkey)
}

/// Case-insensitive text-match regex for one topic. See `combined_regex`.
pub fn topic_regex(t: &TopicDef) -> String {
    combined_regex(&[t])
}

/// Case-insensitive text-match regex for several topics (combo feeds):
/// tags match as `#tag` tokens, keywords as whole words. Boundaries use
/// POSIX classes, not `\b` — Postgres ARE treats `\b` as backspace — and
/// treat `_` as a token character, matching `crate::tags` and the `#tag`
/// extractor (migration 064: `#([A-Za-z0-9_]+)`), so `#tag` never matches
/// `#tag_x`.
pub fn combined_regex(topics: &[&TopicDef]) -> String {
    let mut tags: Vec<String> = Vec::new();
    let mut kws: Vec<String> = Vec::new();
    for t in topics {
        tags.extend(t.tags.iter().map(|x| format!("#{}([^[:alnum:]_]|$)", x)));
        kws.extend(
            t.keywords
                .iter()
                .map(|x| format!("(^|[^[:alnum:]_]){}([^[:alnum:]_]|$)", x)),
        );
    }
    format!("(?i)({}|{})", tags.join("|"), kws.join("|"))
}

/// The ingest trigger's keyword regex (migrations 068 + 118): one whole-word
/// alternation with **the leading boundary in group 1 and the term in group
/// 2** — the trigger reads `m[1]` to tell `#`-prefixed occurrences apart
/// (excluded from the occurrence threshold; explicit hashtags qualify via
/// their own literal rows) and writes `'kw:' || <term>` from `m[2]`.
/// Boundaries match `crate::tags` (`_` is a token char); the trailing
/// boundary stays non-capturing so a later shape change cannot silently
/// shift group indices again (an earlier bug filled the tag table with
/// 'kw:', 'kw:#' garbage and left keyword matching dead).
pub fn kw_regex(terms: &[String]) -> String {
    let mut parts: Vec<String> = terms.iter().map(|x| regex_escape(x)).collect();
    parts.sort_by_key(|s| std::cmp::Reverse(s.len()));
    format!(
        "(^|[^[:alnum:]_])({})(?:[^[:alnum:]_]|$)",
        parts.join("|")
    )
}

/// Per-key lookup terms for the extracted tag table: topic tags map to
/// hashtag rows, keywords to 'kw:<term>' rows written by the ingest
/// trigger. This replaces regex matching over post text (12-60s scans
/// whose candidate set was every matching row in history).
///
/// Keywords ALSO appear as plain (non-`kw:`) keys: a post carrying only the
/// literal `#camp` hashtag writes a tag row `camp`, not `kw:camp` — the
/// plain key lets a keyword subscription find it regardless of the
/// occurrence threshold (migrations 118) that gates the `kw:` rows. Exact
/// key lookup only, so a plain key never widens matching beyond the exact
/// tag token.
pub fn topic_terms(topics: &[&TopicDef]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in topics {
        out.extend(t.tags.iter().map(|x| x.to_lowercase()));
        out.extend(t.keywords.iter().flat_map(|x| {
            let x = x.to_lowercase();
            [x.clone(), format!("kw:{}", x)]
        }));
    }
    out.sort();
    out.dedup();
    out
}

fn regex_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if r"\.+*?()|[]{}^$".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Sync the topic vocabulary into the database for the ingest trigger.
/// Single source of truth: TOPICS. Idempotent, runs at startup.
pub async fn sync_topic_terms(pool: &sqlx::PgPool) {
    let mut terms: Vec<String> = Vec::new();
    for t in TOPICS {
        terms.extend(t.keywords.iter().map(|x| x.to_lowercase()));
    }
    terms.sort();
    terms.dedup();
    if let Err(e) = sqlx::query(
        "INSERT INTO appview_topic_terms (term) SELECT unnest($1::text[]) ON CONFLICT DO NOTHING",
    )
    .bind(&terms)
    .execute(pool)
    .await
    {
        tracing::warn!("topic term sync failed: {}", e);
        return;
    }
    // The trigger's keyword regex: one whole-word alternation with the
    // term captured so the trigger knows which terms matched.
    let re = kw_regex(&terms);
    if let Err(e) = sqlx::query(
        "INSERT INTO appview_feed_settings (key, value) VALUES ('kw_regex', $1) \
         ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value",
    )
    .bind(&re)
    .execute(pool)
    .await
    {
        tracing::warn!("kw_regex sync failed: {}", e);
        return;
    }
    // Topic-confidence vocabulary (migration 123): one transaction seeds
    // every claim/related/NSFW-policy table the admission rule reads.
    if let Err(e) = seed_confidence_vocab(pool).await {
        tracing::warn!("topic confidence vocab sync failed: {}", e);
        return;
    }
    // Keyword rows are derived data; re-derive whenever the regex changes
    // (vocabulary edit) OR the rule-version prefix changes. The marker value
    // is "vN|<regex>", so a threshold-rule change alone (migration 118:
    // HAVING counts, '#' exclusion) mismatches and self-fires repair on the
    // first boot after deploy — the regex text is identical, but the rule
    // that derived the stored rows is not. The marker also makes the repair
    // crash-safe: a boot that dies mid-repair re-runs it next time (the
    // marker is written only after all day chunks complete). The pre-fix
    // regex captured the boundary instead of the term, so every historical
    // row was garbage ('kw:', 'kw:#', …) and keyword matching silently
    // never worked.
    // Spawned, not awaited — it is the "one heavy scan" migration 068 keeps
    // out of band, and blocking startup here delays the bind.
    let marker = format!("{KW_RULE_VERSION}|{re}");
    let repaired = sqlx::query_scalar::<_, String>(
        "SELECT value FROM appview_feed_settings WHERE key = 'kw_rows_repaired'",
    )
    .fetch_optional(pool)
    .await
    .ok()
    .flatten();
    if repaired.as_deref() != Some(marker.as_str()) {
        let pool = pool.clone();
        let re = re.clone();
        let marker = marker.clone();
        tokio::spawn(async move { repair_kw_rows(&pool, &re, &marker).await });
    }
    tracing::info!("[FEEDGEN] synced {} topic keyword terms", terms.len());
}

/// Topic-confidence vocabulary (migration 123): one transaction seeds the
/// claim rows (`topic_key_terms` 'key' from each TopicDef tag and 'keyword'
/// from each keyword — boot-owned, so a vocabulary edit re-seeds), the
/// curated 'related' rows from `TOPIC_RELATED_SETS` (ON CONFLICT DO NOTHING
/// — the DB becomes authoritative after first seed, so owner edits live in
/// the DB and are never overwritten here), and the NSFW policy tables
/// (`appview_nsfw_tags` / `appview_adult_domains`), exact-resynced from the
/// Rust consts every boot. The one-time backfill for posts stored before
/// this migration runs automatically inside the first boot's vocabulary
/// seed (when new claim rows are inserted — see below).
async fn seed_confidence_vocab(pool: &sqlx::PgPool) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    // Lock order (deadlock contract): the advisory goes FIRST in every
    // multi-statement writer of the vocab/admits/tag tables, before any
    // table lock. This transaction takes RowExclusiveLock on
    // `topic_key_terms` / `appview_nsfw_tags` / `appview_adult_domains`
    // mid-flight; a concurrent probe takes the advisory and then
    // AccessExclusiveLock (TRUNCATE) on the NSFW tables — vocab writes
    // before the advisory inverts that order and deadlocks against it
    // (observed between a vocab resync and the NSFW-vocab probe test).
    // Advisory-first on both sides makes every path advisory -> table, so
    // the advisory serializes all writers and no inversion is possible.
    sqlx::query("SELECT pg_advisory_xact_lock(1230640)")
        .execute(&mut *tx)
        .await?;
    // Claim rows: the tags a post can carry (`key`) and the keyword terms its
    // text can claim the topic through (`keyword`). `kterm` is the CLAIM form
    // — keywords stored bare; `kw:` is stripped by appview_topic_claim_term
    // at claim time.
    let mut claims: Vec<(String, String, &'static str)> = Vec::new();
    for t in TOPICS {
        for tag in t.tags {
            claims.push((t.rkey.to_string(), tag.to_lowercase(), "key"));
        }
        for kw in t.keywords {
            claims.push((t.rkey.to_string(), kw.to_lowercase(), "keyword"));
        }
    }
    claims.sort();
    claims.dedup();
    let claims_added = sqlx::query(
        "INSERT INTO topic_key_terms (topic, kterm, kind) \
         SELECT * FROM unnest($1::text[], $2::text[], $3::text[]) \
         ON CONFLICT (topic, kterm, kind) DO NOTHING",
    )
    .bind(claims.iter().map(|c| c.0.clone()).collect::<Vec<_>>())
    .bind(claims.iter().map(|c| c.1.clone()).collect::<Vec<_>>())
    .bind(claims.iter().map(|c| c.2).collect::<Vec<_>>())
    .execute(&mut *tx)
    .await?
    .rows_affected();
    // Related sets: resolve each key against TOPICS; a set whose key matches
    // no topic warns and skips rather than poisoning the vocabulary.
    for (topic, tags) in TOPIC_RELATED_SETS {
        if find_topic(topic).is_none() {
            tracing::warn!("related set for unknown topic {:?}; skipped", topic);
            continue;
        }
        let list: Vec<String> = tags.iter().map(|t| t.to_lowercase()).collect();
        sqlx::query(
            "INSERT INTO topic_key_terms (topic, kterm, kind) \
             SELECT $1, unnest($2::text[]), 'related' \
             ON CONFLICT DO NOTHING",
        )
        .bind(*topic)
        .bind(&list)
        .execute(&mut *tx)
        .await?;
    }
    // NSFW policy: exact resync from the Rust consts. The tag superset is
    // NSFW_TAGS (leading # stripped) + first label of each adult-site domain
    // + each dot-label of each blocked fediverse instance; `is_nsfw_tag`
    // encapsulates the adult-site-hashtag + NSFW_TAGS membership rules, so
    // filtering the superset through it is faithful.
    let mut nsfw: Vec<String> = Vec::new();
    for tag in crate::api::feed::filter::NSFW_TAGS {
        nsfw.push(tag.trim_start_matches('#').to_lowercase());
    }
    for domain in crate::api::feed::filter::ADULT_SITE_DOMAINS {
        if let Some(first) = domain.split('.').next() {
            nsfw.push(first.to_lowercase());
        }
    }
    for entry in crate::api::feed::filter::ADULT_FEDIVERSE_INSTANCES {
        for label in entry.split('.') {
            nsfw.push(label.to_lowercase());
        }
    }
    nsfw.retain(|n| crate::api::feed::filter::is_nsfw_tag(n));
    nsfw.sort();
    nsfw.dedup();
    sqlx::query("DELETE FROM appview_nsfw_tags")
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO appview_nsfw_tags (tag) SELECT unnest($1::text[]) ON CONFLICT DO NOTHING",
    )
    .bind(&nsfw)
    .execute(&mut *tx)
    .await?;
    let mut domains: Vec<String> = crate::api::feed::filter::ADULT_SITE_DOMAINS
        .iter()
        .map(|d| d.to_string())
        .collect();
    domains.extend(
        crate::api::feed::filter::ADULT_FEDIVERSE_INSTANCES
            .iter()
            .map(|d| d.to_string()),
    );
    domains.sort();
    domains.dedup();
    sqlx::query("DELETE FROM appview_adult_domains")
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO appview_adult_domains (domain) \
         SELECT unnest($1::text[]) ON CONFLICT DO NOTHING",
    )
    .bind(&domains)
    .execute(&mut *tx)
    .await?;
    // One-time backfill of admits for posts stored before migration 123
    // (owner acceptance item): whenever the seed publishes NEW claim rows
    // (first boot / a topic is added) or the claim vocabulary exists but
    // `post_topic_admits` is still empty, set the `topic_admits_backfill`
    // flag instead of recomputing in-tx (a full recompute is a whole-uri-
    // space walk and must not hold the boot transaction). The chunked
    // driver (`backfill_topic_admits_chunked`, spawned by main.rs after the
    // listener binds) consumes the flag, recomputes in bounded chunks, and
    // deletes the flag on success — kept on error so a failed run retries
    // next boot. Related-set or NSFW-policy edits publish no new claim rows
    // -> recompute manually via
    // `SELECT appview_backfill_topic_admits(<topic>);` (see migration 123
    // header). kw repair also auto-recomputes.
    let backfill_needed = claims_added > 0
        || sqlx::query_scalar::<_, i32>(
            "SELECT CASE WHEN EXISTS (SELECT 1 FROM topic_key_terms) \
                   AND NOT EXISTS (SELECT 1 FROM post_topic_admits) \
                 THEN 1 ELSE 0 END",
        )
        .fetch_one(&mut *tx)
        .await?
        > 0;
    if backfill_needed {
        sqlx::query(
            "INSERT INTO appview_feed_settings (key, value) \
             VALUES ('topic_admits_backfill', 'pending') \
             ON CONFLICT (key) DO NOTHING",
        )
        .execute(&mut *tx)
        .await?;
    }
    // Admission-rule version marker (issue #103 round 2): when the stored
    // `admission_rule_version` row differs from Rust's
    // ADMISSION_RULE_VERSION (rule changed, or DB predates the marker),
    // force `topic_admits_backfill` back to 'pending' — DO UPDATE, unlike
    // the claims-newness path above: a rule change must re-flag a
    // COMPLETED recompute — then pin the new marker. Any future rule change
    // bumps the const and gets exactly one full recompute with no new
    // migration; byte-match with migration 123's tail insert.
    let rule_ver: Option<String> = sqlx::query_scalar(
        "SELECT value FROM appview_feed_settings WHERE key = 'admission_rule_version'",
    )
    .fetch_optional(&mut *tx)
    .await?;
    if rule_ver.as_deref() != Some(ADMISSION_RULE_VERSION) {
        sqlx::query(
            "INSERT INTO appview_feed_settings (key, value) \
             VALUES ('topic_admits_backfill', 'pending') \
             ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value",
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO appview_feed_settings (key, value) \
             VALUES ('admission_rule_version', $1) \
             ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value",
        )
        .bind(ADMISSION_RULE_VERSION)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

/// Chunked one-time backfill driver (migration 123): consumes the
/// `topic_admits_backfill` flag set by `seed_confidence_vocab`. On start it
/// materializes the claim-relevant uri space into `appview_backfill_walk`
/// (DELETE-at-start: deterministic fresh set each run — tag rows matching
/// any claim term, i.e. the only posts rule 1 can admit, UNION existing
/// `post_topic_admits` uris, which cover vocab-removal orphan cleanup),
/// then walks the staging table in 2000-uri keyset chunks and recomputes
/// admits per chunk via `appview_backfill_topic_admits_uris`, returning the
/// total rows inserted
/// (a global recompute total — callers asserting fixture-exact counts must
/// constrain by their own topic/uris). The flag is deleted on success and
/// kept on any error (`?` early-returns) so a failed run retries next boot.
/// A missing flag is a no-op (also covers a TOCTOU delete between main's
/// read and this call). Each chunk call takes the same advisory lock as the
/// ingest evals, so concurrent trigger recomputes are serialized, not lost.
pub(crate) async fn backfill_topic_admits_chunked(pool: &sqlx::PgPool) -> Result<i64, sqlx::Error> {
    // Driver-side guard: the flag is the work order; a missing flag is a
    // no-op (also covers a TOCTOU delete between main's read and this).
    let flag: Option<String> = sqlx::query_scalar(
        "SELECT value FROM appview_feed_settings WHERE key = 'topic_admits_backfill'",
    )
    .fetch_optional(pool)
    .await?;
    if flag.is_none() {
        return Ok(0);
    }
    // Materialize the walk set once: tag rows whose tag matches any claim
    // term (only those posts can pass rule 1) UNION existing admits rows
    // (orphan cleanup after vocab removals). DELETE-at-start makes the set
    // deterministic; a crashed run's leftovers are overwritten next boot.
    sqlx::query("DELETE FROM appview_backfill_walk")
        .execute(pool)
        .await?;
    sqlx::query(
            "INSERT INTO appview_backfill_walk (uri) \
         SELECT DISTINCT pt.uri FROM appview_post_tags pt \
         WHERE EXISTS (SELECT 1 FROM appview_posts p WHERE p.uri = pt.uri) \
           AND EXISTS (SELECT 1 FROM topic_key_terms k \
                       WHERE k.kterm = appview_topic_claim_term(pt.tag)) \
         UNION \
         SELECT DISTINCT uri FROM post_topic_admits",
    )
    .execute(pool)
    .await?;
    let mut total: i64 = 0;
    let mut last: Option<String> = None;
    loop {
        // Keyset pagination over the materialized staging set in bounded
        // chunks (cheap per iteration — the live-CTE version re-DISTINCTed
        // the whole tag table every chunk).
        let uris: Vec<String> = sqlx::query_scalar(
            "SELECT uri FROM appview_backfill_walk \
             WHERE ($1::text IS NULL OR uri > $1) \
             ORDER BY uri LIMIT 2000",
        )
        .bind(&last)
        .fetch_all(pool)
        .await?;
        if uris.is_empty() {
            break;
        }
        last = Some(uris.last().unwrap().clone());
        let n: i64 = sqlx::query_scalar("SELECT appview_backfill_topic_admits_uris($1)")
            .bind(&uris)
            .fetch_one(pool)
            .await?;
        total += n;
        if uris.len() < 2000 {
            break;
        }
    }
    sqlx::query("DELETE FROM appview_feed_settings WHERE key = 'topic_admits_backfill'")
        .execute(pool)
        .await?;
    Ok(total)
}

/// Bump when the kw: row derivation RULE changes (not merely the regex
/// text): the repair marker is `"vN|" + regex`, so a rule change alone
/// mismatches the stored marker and self-triggers repair on the first boot
/// after deploy — no manual DB writes. Migration 118 (>=2 bare occurrences,
/// >=1 multi-word phrases, `#` occurrences excluded from the count) = v118.
const KW_RULE_VERSION: &str = "v118";

/// Bump when the topic-admission RULE changes (issue #103 round-2
/// mechanism): the boot seed (seed_confidence_vocab) compares this against
/// the `admission_rule_version` row in `appview_feed_settings` and, on
/// mismatch, self-sets the `topic_admits_backfill` work-order flag exactly
/// once (`ON CONFLICT DO UPDATE`) so every stored admits row recomputes
/// under the new rule. Must byte-match migration 123's tail insert.
const ADMISSION_RULE_VERSION: &str = "v2";

/// Purge the stale `kw:` rows and re-derive keyword rows for the 7-day
/// window readers use (`query_feed_rows`). Day-chunked so each scan is
/// bounded and the firehose ingest trigger gets pool time between chunks —
/// one giant scan here once froze the ingest pipeline. Out of band per
/// migration 068; guarded by a crash-safe marker in `appview_feed_settings`
/// whose value is `KW_RULE_VERSION + "|" + regex`: a vocabulary edit (regex
/// text change) OR a rule-version bump re-runs this on the next boot, and
/// the version prefix is what makes a threshold-rule-only change
/// self-trigger (migration 118 changed the HAVING rule, not the regex, so
/// an unversioned regex marker would have matched and left the old lenient
/// rows visible for the whole 7-day window). The visible window re-scores;
/// rows older than 7 days are never read by the feed, so nothing else needs
/// a backfill.
async fn repair_kw_rows(pool: &sqlx::PgPool, re: &str, marker: &str) {
    // One dedicated connection for the entire repair, carrying a SESSION-level
    // `appview.skip_admits = 'on'` (NOT SET LOCAL: each day chunk is a
    // separate implicit transaction, so a tx-scoped SET would die at the
    // first COMMIT). While the GUC is set, migration 123's statement trigger
    // on appview_post_tags skips the per-uri topic-admission recompute that
    // the bulk `DELETE ... tag LIKE 'kw:%'` plus day-chunked re-INSERT would
    // otherwise fire for every touched uri in every chunk. On completion one
    // `appview_backfill_topic_admits()` pass recomputes admits over the
    // final tag state — exactly once instead of per-uri per-chunk. Any early
    // exit RESETs the GUC first so the pooled connection is never reused
    // with skip_admits still set.
    let mut conn = match pool.acquire().await {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!("kw repair could not acquire a connection: {}", e);
            return;
        }
    };
    if let Err(e) = sqlx::query("SET appview.skip_admits = 'on'")
        .execute(&mut *conn)
        .await
    {
        tracing::warn!("kw repair could not set appview.skip_admits: {}", e);
        return;
    }
    if let Err(e) = sqlx::query("DELETE FROM appview_post_tags WHERE tag LIKE 'kw:%'")
        .execute(&mut *conn)
        .await
    {
        tracing::warn!("kw row purge failed: {}", e);
        if let Err(e) = sqlx::query("RESET appview.skip_admits")
            .execute(&mut *conn)
            .await
        {
            tracing::warn!("kw repair skip_admits reset failed: {}", e);
        }
        return;
    }
    for day in 0..7 {
        // Per-chunk scan gate (same rule as query_feed_rows): long scans
        // must not hold pool capacity unguarded — that starved login. The
        // permit is per chunk, not per repair, so feed scans interleave.
        let _permit = SCAN_SLOTS
            .acquire()
            .await
            .expect("semaphore closed");
        // Same threshold rule as the ingest trigger (migration 118): group
        // 2 carries the term, group 1 the leading boundary (a '#' boundary
        // marks a hashtag occurrence — excluded, hashtags qualify via their
        // literal rows), require >= 2 bare occurrences for single-word
        // keywords, >= 1 for multi-word phrases.
        let inserted = sqlx::query(
            r#"INSERT INTO appview_post_tags (tag, uri, created_at)
               SELECT 'kw:' || lower(m[2]), p.uri, p.created_at
               FROM appview_posts p,
                    LATERAL regexp_matches(p.text, $1, 'gi') AS m
               WHERE p.text IS NOT NULL
                 AND p.created_at >= now() - ($2 + 1) * interval '1 day'
                 AND p.created_at <  now() -  $2      * interval '1 day'
                 AND m[1] NOT LIKE '#%'
               GROUP BY lower(m[2]), p.uri, p.created_at
               HAVING count(*) >= CASE WHEN lower(m[2]) LIKE '% %' THEN 1 ELSE 2 END
               ON CONFLICT DO NOTHING"#,
        )
        .bind(re)
        .bind(day)
        .execute(&mut *conn)
        .await;
        match inserted {
            Ok(r) => tracing::info!("[FEEDGEN] kw repair day {day}: {} rows", r.rows_affected()),
            Err(e) => {
                tracing::warn!("kw row re-derive failed (day {day}): {e}");
                if let Err(e) = sqlx::query("RESET appview.skip_admits")
                    .execute(&mut *conn)
                    .await
                {
                    tracing::warn!("kw repair skip_admits reset failed: {}", e);
                }
                return;
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
    // Repair complete: recompute topic admits over the repaired tag state
    // exactly once, then release the session GUC before the connection
    // returns to the pool. A failed backfill leaves admits stale, so it
    // aborts BEFORE the marker write: the next boot re-runs the whole
    // repair (chunk rows are ON CONFLICT DO NOTHING idempotent), keeping
    // the crash-safe marker contract — marker only after full success.
    if let Err(e) = sqlx::query("SELECT appview_backfill_topic_admits()")
        .execute(&mut *conn)
        .await
    {
        tracing::warn!("kw repair topic-admit backfill failed: {}", e);
        if let Err(e) = sqlx::query("RESET appview.skip_admits")
            .execute(&mut *conn)
            .await
        {
            tracing::warn!("kw repair skip_admits reset failed: {}", e);
        }
        return;
    }
    if let Err(e) = sqlx::query("RESET appview.skip_admits")
        .execute(&mut *conn)
        .await
    {
        tracing::warn!("kw repair skip_admits reset failed: {}", e);
    }
    // Written only after every day chunk AND the admit backfill succeeded: a
    // crash mid-repair leaves the marker stale, so the next boot re-runs the
    // whole repair.
    if let Err(e) = sqlx::query(
        "INSERT INTO appview_feed_settings (key, value) VALUES ('kw_rows_repaired', $1) \
         ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value",
    )
    .bind(marker)
    .execute(&mut *conn)
    .await
    {
        tracing::warn!("kw repair marker failed: {}", e);
    }
}

/// The published identity of this feed service — ALWAYS the production did:web,
/// even in dev: generator records must claim the endpoint the network can
/// actually reach.
const SERVICE_DID: &str = "did:web:feeds.bytescape.social";

fn service_did(_state: &AppState) -> &'static str {
    SERVICE_DID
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
            "handle": row.author_handle.clone().unwrap_or_else(|| row.author_did.clone()),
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
pub struct AppviewRow {
    uri: String,
    cid: String,
    author_did: String,
    author_handle: Option<String>,
    author_avatar: Option<String>,
    author_display_name: Option<String>,
    text: Option<String>,
    created_at: Option<chrono::DateTime<chrono::Utc>>,
    embeds: Option<Value>,
    labels: Option<Value>,
    like_count: Option<i64>,
    repost_count: Option<i64>,
    reply_count: Option<i64>,
}

/// GET /xrpc/app.bsky.feed.describeFeedGenerator — required AT Protocol
/// self-description. The AppView validates feed generators against this; a
/// missing/404 response makes every feed show as "improperly configured".
/// Returns the service DID plus the full list of published feed URIs.
async fn describe_feed_generator(State(state): State<AppState>) -> Json<Value> {
    let feeds: Vec<Value> = TOPICS
        .iter()
        .map(|t| json!({ "uri": topic_feed_uri(t), "name": t.name }))
        .collect();
    Json(json!({
        "did": service_did(&state),
        "feeds": feeds,
    }))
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
    let topics = topics_for_rkey(&state.db, rkey).await.ok_or_else(|| {
        (
            axum::http::StatusCode::NOT_FOUND,
            Json(json!({ "error": "UnknownFeed", "message": format!("Unknown feed: {}", rkey) })),
        )
    })?;

    let limit = q.limit.unwrap_or(50).clamp(1, 100) as i64;
    let offset = decode_cursor(q.cursor.as_deref().unwrap_or("")) as i64;
    let mut rows = query_feed_rows(&state.db, &topic_terms(&topics), limit, offset)
        .await
        .map_err(|e| {
            (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "InternalError", "message": e.to_string() })),
            )
        })?;

    // Amazon spam exclusion (owner rule): never serve product-link-only posts,
    // even in the ranked topic feed. This handler builds JSON straight from
    // SQL rows, so the classifier runs on the raw row here.
    rows.retain(|r| {
        !crate::api::feed::filter::is_amazon_spam_raw(
            r.text.as_deref().unwrap_or(""),
            r.embeds.as_ref(),
        )
    });

    // Global NSFW exclusion (owner decision: Option 1 GLOBAL EXCLUDE). AT/xrpc
    // clients carry no Bytescape viewer preference, so no per-viewer pref is
    // consulted here — the policy is unconditionally Exclude on this surface.
    // Covers all three detection paths: labels, inline hashtag text, then the
    // appview_post_tags index for hashtags stored only outside the post text.
    global_exclude_nsfw(&state.db, &mut rows).await;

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

/// Global NSFW exclusion for the xrpc feedgen surface (owner decision: always
/// `NsfwPref::Exclude` — AT clients have no viewer pref, so filter-off=show
/// does not apply here). Rows come straight from SQL, so detection runs on the
/// raw row exactly as the `FeedPost` gate does: labels + hashtag text via
/// `is_nsfw_content`, then the `appview_post_tags` tag index for hashtags
/// living only outside the post text. Fail-open on the tag-index lookup
/// (text/label detection still applies).
pub(crate) async fn global_exclude_nsfw(db: &sqlx::PgPool, rows: &mut Vec<AppviewRow>) {
    if rows.is_empty() {
        return;
    }
    rows.retain(|r| {
        !crate::api::feed::filter::is_nsfw_content(
            r.text.as_deref().unwrap_or(""),
            &crate::api::feed::normalize::labels_from_json(&r.labels),
        ) && !crate::api::feed::filter::embeds_json_have_adult_link(r.embeds.as_ref())
    });
    if rows.is_empty() {
        return;
    }
    let uris: Vec<&str> = rows.iter().map(|r| r.uri.as_str()).collect();
    let tagged = crate::api::feed::filter::nsfw_tag_index_uris(db, &uris).await;
    if tagged.is_empty() {
        return;
    }
    rows.retain(|r| !tagged.contains(&r.uri));
}

// ── Generated feed registry: combos + publication ─────────────────────────

#[derive(sqlx::FromRow, serde::Serialize)]
pub struct ComboRow {
    pub rkey: String,
    pub name: String,
    pub topics: Vec<String>,
}

pub async fn combo_by_rkey(db: &sqlx::PgPool, rkey: &str) -> Option<ComboRow> {
    sqlx::query_as::<_, ComboRow>("SELECT rkey, name, topics FROM feed_combos WHERE rkey = $1")
        .bind(rkey)
        .fetch_optional(db)
        .await
        .ok()
        .flatten()
}

/// True when the rkey names one of our generated feeds (topic or combo).
pub async fn is_our_feed(db: &sqlx::PgPool, rkey: &str) -> bool {
    find_topic(rkey).is_some() || combo_by_rkey(db, rkey).await.is_some()
}

/// Resolve a feed rkey to its topic rule sets (single topic, or a combo's).
pub async fn topics_for_rkey(db: &sqlx::PgPool, rkey: &str) -> Option<Vec<&'static TopicDef>> {
    if let Some(t) = find_topic(rkey) {
        return Some(vec![t]);
    }
    let combo = combo_by_rkey(db, rkey).await?;
    let list: Vec<&'static TopicDef> = combo.topics.iter().filter_map(|k| find_topic(k)).collect();
    if list.is_empty() {
        None
    } else {
        Some(list)
    }
}

/// Shared feed query: newest-first topic-matched rows, NSFW excluded.
/// One or two scans at a time: parallel full-table regex scans on the
/// 4.5M-row firehose index thrash the 1GB box (each concurrent scan made the
/// next slower — 2.8s escalating to 27.9s under two concurrent feeds loads).
pub(crate) static SCAN_SLOTS: std::sync::LazyLock<tokio::sync::Semaphore> =
    std::sync::LazyLock::new(|| tokio::sync::Semaphore::new(2));

pub async fn query_feed_rows(
    db: &sqlx::PgPool,
    terms: &[String],
    limit: i64,
    offset: i64,
) -> Result<Vec<AppviewRow>, sqlx::Error> {
    // Per-key lookup on the extracted tag table (tag, created_at DESC) —
    // the old shape matched a regex against post text and its candidate
    // set was every matching row in history (12-60s). A post matching
    // several terms appears once (DISTINCT ON uri). And `tag = ANY(...)`
    // across many terms materializes millions of tag rows before the LIMIT
    // (measured 21s+ on the 11M-row table), so walk each key's index with
    // its own LIMIT and merge — same pattern as feed::sources.
    let window = (limit.max(0) + offset.max(0)).max(8) as i64;
    let mut candidates: Vec<(String, Option<chrono::DateTime<chrono::Utc>>)> = Vec::new();
    let mut first_err: Option<sqlx::Error> = None;
    for batch in terms.chunks(32) {
        let futs = batch.iter().map(|tag| async move {
            // topic-confidence gate: a tag row is dropped unless some topic claiming that term admits the post; non-topic tags pass through
            sqlx::query_as::<_, (String, Option<chrono::DateTime<chrono::Utc>>)>(
                r#"SELECT uri, created_at FROM appview_post_tags
                   WHERE tag = $1 AND created_at > now() - interval '7 days'
                     AND appview_topic_admitted(uri, tag)
                     AND EXISTS (SELECT 1 FROM appview_posts p
                                 WHERE p.uri = appview_post_tags.uri)
                   ORDER BY created_at DESC NULLS LAST
                   LIMIT $2"#,
            )
            .bind(tag)
            .bind(window)
            .fetch_all(db)
            .await
        });
        for rows in futures::future::join_all(futs).await {
            match rows {
                Ok(rows) => candidates.extend(rows),
                Err(e) => first_err = Some(e),
            }
        }
    }
    if let Some(e) = first_err {
        return Err(e);
    }
    // One row per uri, keeping the newest match; then the requested page.
    candidates.sort_by(|a, b| b.1.cmp(&a.1));
    candidates.dedup_by(|a, b| a.0 == b.0);
    let page: Vec<String> = candidates
        .into_iter()
        .skip(offset.max(0) as usize)
        .take(limit.max(0) as usize)
        .map(|(uri, _)| uri)
        .collect();
    if page.is_empty() {
        return Ok(Vec::new());
    }
    let sql = format!(
        r#"SELECT p.uri, p.cid, p.author_did, p.author_handle, p.author_avatar, p.author_display_name, p.text, p.created_at, p.embeds, p.labels,
                  p.like_count::bigint, p.repost_count::bigint, p.reply_count::bigint
           FROM appview_posts p
           WHERE p.uri = ANY($1::text[])
             AND p.reply_parent IS NULL AND p.text IS NOT NULL AND p.text != ''
             AND {}"#,
        crate::api::feed::filter::sql_labels_clean("p.labels"),
    );
    let mut rows = sqlx::query_as::<_, AppviewRow>(&sql)
        .bind(&page)
        .fetch_all(db)
        .await?;
    // Hydration may drop filtered rows; keep the newest-first page order.
    rows.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(rows)
}

/// Feed rows as internal FeedPosts (for the in-process feeds tier).
pub fn rows_to_feed_posts(rows: Vec<AppviewRow>) -> Vec<crate::api::feed::FeedPost> {
    rows.into_iter()
        .filter_map(|r| {
            crate::api::feed::normalize::normalize_appview_post(
                r.uri,
                r.cid,
                r.author_did,
                r.author_handle,
                r.author_avatar,
                r.author_display_name,
                r.text,
                r.created_at,
                r.embeds,
                crate::api::feed::normalize::labels_from_json(&r.labels),
                r.like_count.unwrap_or(0) as i32,
                r.repost_count.unwrap_or(0) as i32,
                r.reply_count.unwrap_or(0) as i32,
            )
        })
        .collect()
}

fn slugify(name: &str) -> String {
    let mut s: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    while s.contains("--") {
        s = s.replace("--", "-");
    }
    s.trim_matches('-').chars().take(24).collect()
}

/// Publish (idempotently) an `app.bsky.feed.generator` record into the
/// user's own repo via their linked account — "easiest for the user": no new
/// accounts, no client-side record writing. Returns the followable AT URI.
async fn publish_record(
    db: &sqlx::PgPool,
    user_id: uuid::Uuid,
    rkey: &str,
    display_name: &str,
    description: &str,
) -> Result<String, String> {
    use crate::db::accounts::LinkedAccountRow;

    let accounts = LinkedAccountRow::find_by_provider(db, user_id, "bluesky")
        .await
        .map_err(|e| e.to_string())?;
    let acct = accounts.first().ok_or("Link a Bluesky account to publish feeds")?;

    let at_uri = format!("at://{}/app.bsky.feed.generator/{}", acct.external_id, rkey);
    let record = json!({
        "$type": "app.bsky.feed.generator",
        "did": SERVICE_DID,
        "displayName": display_name,
        "description": description,
        "createdAt": chrono::Utc::now().to_rfc3339(),
        "acceptsInteractions": false,
    });
    let body = json!({
        "repo": acct.external_id,
        "collection": "app.bsky.feed.generator",
        "rkey": rkey,
        "record": record,
    });

    let recorded = at_uri.clone();
    // putRecord: re-publishing a topic updates its record in place (and the
    // #update event makes the AppView re-resolve the feed service details).
    let result = match crate::oauth::bluesky::repo_write(db, acct, "com.atproto.repo.putRecord", &body).await {
        Ok(_) => Ok(at_uri),
        Err(e) if e.contains("RecordAlreadyExists") => Ok(at_uri),
        Err(e) => Err(format!("Publish failed: {}", e)),
    };

    // Record the real record URI (publisher repo) — the resolvable form for
    // savedFeedsPrefV2 exports. Re-publishing is idempotent and backfills.
    if result.is_ok() {
        let _ = sqlx::query(
            "INSERT INTO published_feeds (rkey, at_uri) VALUES ($1, $2) \
             ON CONFLICT (rkey) DO UPDATE SET at_uri = EXCLUDED.at_uri, published_at = now()",
        )
        .bind(rkey)
        .bind(&recorded)
        .execute(db)
        .await;
    }

    result
}

/// The real record URI of a published topic feed (from the publisher's repo),
/// captured at publish time.
pub async fn published_uri(db: &sqlx::PgPool, rkey: &str) -> Option<String> {
    sqlx::query_scalar::<_, String>("SELECT at_uri FROM published_feeds WHERE rkey = $1")
        .bind(rkey)
        .fetch_optional(db)
        .await
        .ok()
        .flatten()
}

#[derive(Deserialize)]
struct PublishReq {
    rkey: String,
}

#[derive(Deserialize)]
struct ComboReq {
    name: String,
    topics: Vec<String>,
}

/// GET /api/feedgen/topics — the generated feed catalog.
async fn list_topics(State(_state): State<AppState>) -> Json<Value> {
    let topics: Vec<Value> = TOPICS
        .iter()
        .map(|t| {
            json!({
                "rkey": t.rkey,
                "name": t.name,
                "description": t.description,
                "tags": t.tags,
            })
        })
        .collect();
    Json(json!({ "topics": topics }))
}

/// POST /api/feedgen/publish — publish one topic's generator record.
async fn publish_topic(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<PublishReq>,
) -> Result<Json<Value>, (axum::http::StatusCode, Json<Value>)> {
    let user_id =
        crate::api::feed::extract_user_id(&headers, &state.config.jwt_secret).map_err(|e| {
            (
                axum::http::StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "AuthRequired", "message": e.to_string() })),
            )
        })?;
    let topic = find_topic(&req.rkey).ok_or_else(|| {
        (
            axum::http::StatusCode::NOT_FOUND,
            Json(json!({ "error": "UnknownFeed", "message": format!("Unknown topic: {}", req.rkey) })),
        )
    })?;
    let at_uri = publish_record(&state.db, user_id, topic.rkey, topic.name, topic.description)
        .await
        .map_err(|e| {
            (
                axum::http::StatusCode::BAD_GATEWAY,
                Json(json!({ "error": "PublishFailed", "message": e })),
            )
        })?;
    Ok(Json(json!({ "at_uri": at_uri, "rkey": topic.rkey })))
}

/// POST /api/feedgen/combos — create + publish a combined topic feed.
async fn create_combo(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ComboReq>,
) -> Result<Json<Value>, (axum::http::StatusCode, Json<Value>)> {
    let user_id =
        crate::api::feed::extract_user_id(&headers, &state.config.jwt_secret).map_err(|e| {
            (
                axum::http::StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "AuthRequired", "message": e.to_string() })),
            )
        })?;
    if !(2..=20).contains(&req.topics.len()) {
        return Err((
            axum::http::StatusCode::BAD_REQUEST,
            Json(json!({ "error": "BadCombo", "message": "Pick between 2 and 20 topics" })),
        ));
    }
    if req.topics.iter().any(|t| find_topic(t).is_none()) {
        return Err((
            axum::http::StatusCode::BAD_REQUEST,
            Json(json!({ "error": "BadCombo", "message": "Unknown topic in selection" })),
        ));
    }
    let name = req.name.trim().chars().take(60).collect::<String>();
    if name.is_empty() {
        return Err((
            axum::http::StatusCode::BAD_REQUEST,
            Json(json!({ "error": "BadCombo", "message": "Name required" })),
        ));
    }

    let suffix = uuid::Uuid::new_v4().simple().to_string()[..6].to_string();
    let rkey = format!("{}-{}", slugify(&name), suffix);
    let topic_names: Vec<&str> = req
        .topics
        .iter()
        .filter_map(|k| find_topic(k).map(|t| t.name))
        .collect();
    let description = format!("A combined Bytescape feed: {}", topic_names.join(", "));

    let at_uri = publish_record(&state.db, user_id, &rkey, &name, &description)
        .await
        .map_err(|e| {
            (
                axum::http::StatusCode::BAD_GATEWAY,
                Json(json!({ "error": "PublishFailed", "message": e })),
            )
        })?;

    sqlx::query(
        "INSERT INTO feed_combos (user_id, rkey, name, topics, at_uri) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(user_id)
    .bind(&rkey)
    .bind(&name)
    .bind(&req.topics)
    .bind(&at_uri)
    .execute(&state.db)
    .await
    .map_err(|e| {
        (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "DbError", "message": e.to_string() })),
        )
    })?;

    Ok(Json(json!({ "at_uri": at_uri, "rkey": rkey, "name": name })))
}

/// The public feedgen surface (unauthenticated by design — feeds are for
/// everyone; catalog reads too, so clients can browse before signing in).
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/xrpc/app.bsky.feed.describeFeedGenerator", get(describe_feed_generator))
        .route("/xrpc/app.bsky.feed.getFeedGenerator", get(get_feed_generator))
        .route("/xrpc/app.bsky.feed.getFeed", get(get_feed))
        .route("/api/feedgen/topics", get(list_topics))
        .route("/api/feedgen/publish", post(publish_topic))
        .route("/api/feedgen/combos", post(create_combo))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pin the kw-repair marker to the current versioned value
    /// ("vN|<regex>") BEFORE sync_topic_terms so its stale-marker spawn of
    /// repair_kw_rows — whose global kw: purge races sibling tests — never
    /// fires. Same rationale as kw_threshold_gates_idioms_but_not_hashtags.
    async fn pin_kw_repair_marker(pool: &sqlx::PgPool) {
        let mut kw_terms: Vec<String> = TOPICS
            .iter()
            .flat_map(|t| t.keywords.iter().map(|x| x.to_lowercase()))
            .collect();
        kw_terms.sort();
        kw_terms.dedup();
        let re = kw_regex(&kw_terms);
        sqlx::query(
            "INSERT INTO appview_feed_settings (key, value) VALUES ('kw_rows_repaired', $1) \
             ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value",
        )
        .bind(format!("{KW_RULE_VERSION}|{re}"))
        .execute(pool)
        .await
        .expect("pin kw repair marker");
    }

    /// Ingest a probe post the way the appview consumer does: an
    /// appview_posts INSERT, which fires the 064 hashtag extractor and the
    /// migration-123 admission triggers end to end.
    async fn confidence_insert_post(
        pool: &sqlx::PgPool,
        uri: &str,
        cid: &str,
        did: &str,
        text: &str,
        labels_json: Option<&str>,
    ) {
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, text, labels, created_at) \
             VALUES ($1, $2, $3, $4, $5::jsonb, now())",
        )
        .bind(uri)
        .bind(cid)
        .bind(did)
        .bind(text)
        .bind(labels_json)
        .execute(pool)
        .await
        .expect("insert confidence probe post");
    }

    async fn confidence_cleanup(pool: &sqlx::PgPool, uris: Vec<String>) {
        // Posts first: migration 123's posts trigger is INSERT/UPDATE-only,
        // so no recompute fires here. Tag rows next (the statement-level
        // recompute finds no post and is a no-op), then a final admits scrub
        // so zero residue survives regardless of eval behavior on missing
        // posts.
        //
        // One transaction, advisory lock FIRST (migration 123's lock-order
        // contract). The admit-gate triggers take the advisory inside each
        // DELETE; without it a failure-injection test holding the advisory and
        // waiting on an exclusive table lock (column rename) cycles against
        // this cleanup's table lock -> advisory order (observed deadlocks).
        let mut tx = pool.begin().await.expect("begin cleanup tx");
        sqlx::query("SELECT pg_advisory_xact_lock(1230640)")
            .execute(&mut *tx)
            .await
            .expect("cleanup takes topic-admit advisory lock first");
        sqlx::query("DELETE FROM appview_posts WHERE uri = ANY($1)")
            .bind(&uris)
            .execute(&mut *tx)
            .await
            .expect("cleanup probe posts");
        sqlx::query("DELETE FROM appview_post_tags WHERE uri = ANY($1)")
            .bind(&uris)
            .execute(&mut *tx)
            .await
            .expect("cleanup probe tag rows");
        sqlx::query("DELETE FROM post_topic_admits WHERE uri = ANY($1)")
            .bind(&uris)
            .execute(&mut *tx)
            .await
            .expect("cleanup probe admit rows");
        tx.commit().await.expect("commit cleanup tx");
    }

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

    /// The trigger writes 'kw:' || m[2] (group 2 is the term; group 1 is
    /// the leading boundary, which the trigger reads to spot `#`-prefixed
    /// occurrences). The trailing boundary is non-capturing so a later shape
    /// change cannot silently shift the group indices again (an earlier bug
    /// captured the boundary instead of the term and filled the tag table
    /// with 'kw:', 'kw:#' garbage, leaving keyword matching dead).
    #[test]
    fn kw_regex_captures_the_term() {
        let terms: Vec<String> = vec!["outer space".to_string(), "spaceflight".to_string()];
        let re = regex::Regex::new(&kw_regex(&terms)).unwrap();
        let caps = re.captures("we love outer space tonight").unwrap();
        assert_eq!(caps.get(1).unwrap().as_str(), " ");
        assert_eq!(caps.get(2).unwrap().as_str(), "outer space");
        let caps = re.captures("a spaceflight launch").unwrap();
        assert_eq!(caps.get(2).unwrap().as_str(), "spaceflight");
        // A '#' boundary flags a hashtag occurrence (excluded from the
        // threshold) while group 2 still carries the bare term.
        let caps = re.captures("#spaceflight builders").unwrap();
        assert_eq!(caps.get(1).unwrap().as_str(), "#");
        assert_eq!(caps.get(2).unwrap().as_str(), "spaceflight");
        // start-of-string boundary is the empty capture.
        let caps = re.captures("spaceflight launch").unwrap();
        assert_eq!(caps.get(1).unwrap().as_str(), "");
        // whole-word only
        assert!(!re.is_match("outer spaces"));
    }

    /// "space" as a bare keyword is absent (interior prose like "adorn your
    /// space" is not the cosmos); phrases and the #space tag still match.
    #[test]
    fn space_keyword_is_not_bare_space() {
        let t = find_topic("space").unwrap();
        assert!(!t.keywords.contains(&"space"));
        let re = regex::Regex::new(&topic_regex(t)).unwrap();
        assert!(!re.is_match("adorn your space with art"));
        assert!(re.is_match("the outer space station"));
        assert!(re.is_match("#space"));
    }

    /// `#ink` is not a tattoo topic tag (owner order 2026-12-15): a post
    /// carrying only `#ink` gets NO tattoo-topic admit, and the tattoo term
    /// set carries no `ink` / `kw:ink` key. `#inked` neighbours stay clean.
    #[test]
    fn ink_tag_is_not_a_tattoo_topic_tag() {
        let t = find_topic("tattoos").unwrap();
        let re = regex::Regex::new(&topic_regex(t)).unwrap();
        assert!(!re.is_match("#ink on skin"));
        assert!(!re.is_match("fresh ink today"));
        assert!(!t.tags.contains(&"ink"));
        assert!(!t.keywords.contains(&"ink"));
        let terms = topic_terms(&[t]);
        assert!(!terms.iter().any(|x| x == "ink"), "no plain ink key");
        assert!(!terms.iter().any(|x| x == "kw:ink"), "no kw:ink key");
        // clean neighbour topic tags still admit
        assert!(re.is_match("#tattooart sleeve"));
        assert!(re.is_match("#tattoo flash"));
        assert!(re.is_match("#tattoos plural"));
    }

    /// Keywords are emitted twice: the plain key (an exact tag token, so a
    /// post carrying only the literal `#camp` hashtag joins a keyword
    /// subscription) and the `kw:` key (the threshold-gated rows written by
    /// the ingest trigger / repair).
    #[test]
    fn topic_terms_emit_plain_and_kw_keys() {
        let terms = topic_terms(&[find_topic("camping").unwrap()]);
        assert!(terms.iter().any(|x| x == "camp"), "plain keyword key");
        assert!(terms.iter().any(|x| x == "kw:camp"), "thresholded kw: key");
        assert!(terms.iter().any(|x| x == "camping"), "hashtag tag key stays plain");
    }

    /// End-to-end ingest-trigger precision (migration 118 rows; migration
    /// 123 admission): one idiomatic "camp" derives no `kw:camp` row and
    /// never joins the camping feed; two bare mentions derive the `kw:camp`
    /// row but (rule 1) still never admit without a literal claim tag; a
    /// lone #camp hashtag admits through its literal tag row.
    #[tokio::test]
    async fn kw_threshold_gates_idioms_but_not_hashtags() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        // sync_topic_terms spawns repair_kw_rows when the stored marker is
        // stale; its global kw: purge would race these assertions (and
        // sibling tests). Pin the marker to the current versioned value
        // ("vN|<regex>") so the spawn is skipped — classification under test
        // happens in the trigger.
        let mut kw_terms: Vec<String> = TOPICS
            .iter()
            .flat_map(|t| t.keywords.iter().map(|x| x.to_lowercase()))
            .collect();
        kw_terms.sort();
        kw_terms.dedup();
        let re = kw_regex(&kw_terms);
        sqlx::query(
            "INSERT INTO appview_feed_settings (key, value) VALUES ('kw_rows_repaired', $1) \
             ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value",
        )
        .bind(format!("{KW_RULE_VERSION}|{re}"))
        .execute(&pool)
        .await
        .expect("pin repair marker");
        // The trigger reads kw_regex from appview_feed_settings — sync it so
        // the probe inserts are classified with the current rule.
        sync_topic_terms(&pool).await;

        let u = crate::ap::testutil::unique();
        let posts = [
            ("idiom", "I am not really in that camp, though"),
            ("genuine", "Camping trip: we set up camp by the lake and broke camp at dawn"),
            ("hashtag", "#camp is where I will be all weekend"),
        ];
        let mut uris = Vec::new();
        for (label, text) in posts {
            let uri = format!("at://did:plc:kwt{u}/app.bsky.feed.post/{label}");
            sqlx::query(
                "INSERT INTO appview_posts (uri, cid, author_did, text, created_at) \
                 VALUES ($1, $2, $3, $4, now())",
            )
            .bind(&uri)
            .bind(format!("cid_{u}_{label}"))
            .bind(format!("did:plc:kwt{u}"))
            .bind(text)
            .execute(&pool)
            .await
            .expect("insert probe post");
            uris.push(uri);
        }

        // (a) single bare idiom mention: no kw:camp row.
        let idiom_kw: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM appview_post_tags WHERE tag = 'kw:camp' AND uri = $1",
        )
        .bind(&uris[0])
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(idiom_kw, 0, "one idiomatic 'camp' must not qualify");
        // (b) two bare mentions: kw:camp row exists.
        let genuine_kw: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM appview_post_tags WHERE tag = 'kw:camp' AND uri = $1",
        )
        .bind(&uris[1])
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(genuine_kw, 1, "two bare mentions must qualify");
        // (c) hashtag-only post: literal `camp` row, no kw: row.
        let (literal, hashtag_kw): (i64, i64) = (
            sqlx::query_scalar(
                "SELECT count(*) FROM appview_post_tags WHERE tag = 'camp' AND uri = $1",
            )
            .bind(&uris[2])
            .fetch_one(&pool)
            .await
            .unwrap(),
            sqlx::query_scalar(
                "SELECT count(*) FROM appview_post_tags WHERE tag = 'kw:camp' AND uri = $1",
            )
            .bind(&uris[2])
            .fetch_one(&pool)
            .await
            .unwrap(),
        );
        assert_eq!(literal, 1, "#camp writes its literal tag row");
        assert_eq!(hashtag_kw, 0, "a hashtag occurrence never counts as a bare mention");

        // Feed level: same classification through query_feed_rows.
        let terms = topic_terms(&[find_topic("camping").unwrap()]);
        let rows = query_feed_rows(&pool, &terms, 100, 0).await.expect("feed query");
        let seen = |uri: &str| rows.iter().any(|r| r.uri == uri);
        assert!(!seen(&uris[0]), "idiom post must not join the camping feed");
        // Rule 1 (migration 123): a bare keyword claim alone never admits —
        // the kw: row derives (assertion (b)) but the feed gate requires a
        // literal claim tag.
        assert!(
            !seen(&uris[1]),
            "bare-claim post must not join the camping feed (rule 1)"
        );
        assert!(seen(&uris[2]), "#camp post must join via its literal tag row");
    }

    /// Global Exclude on the xrpc feedgen surface (owner decision: AT clients
    /// carry no viewer pref, so getFeed always excludes): the NSFW-labeled row
    /// and the tag-index-only #nsfw row are absent from the response feed
    /// while the normal row survives. Rows are what `get_feed` maps 1:1 into
    /// `feed[]` via `post_view`, so absence here is absence in the response.
    #[tokio::test]
    async fn global_exclude_drops_nsfw_rows_from_xrpc_feed() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        let u = crate::ap::testutil::unique();
        let mk = |i: usize, text: &str, labels: Option<Value>| AppviewRow {
            uri: format!("at://did:plc:gfx{u}/app.bsky.feed.post/{i}"),
            cid: format!("cid_{u}_{i}"),
            author_did: format!("did:plc:gfx{u}"),
            author_handle: None,
            author_avatar: None,
            author_display_name: None,
            text: Some(text.to_string()),
            created_at: Some(chrono::Utc::now()),
            embeds: None,
            labels,
            like_count: None,
            repost_count: None,
            reply_count: None,
        };
        // Tag-index-only class: no #nsfw anywhere in the text — the hashtag
        // lives solely in appview_post_tags (the leak this gate closes).
        let tagged = mk(0, "photoset from the woods", None);
        // Explicit label, no text marker.
        let labeled = mk(1, "mature short story excerpt", Some(json!(["NSFW"])));
        // Inline text-marker class.
        let in_text = mk(2, "drawing #nsfw study", None);
        // Normal post.
        let normal = mk(3, "trail report: the lake loop is open", None);
        let tagged_uri = tagged.uri.clone();
        let labeled_uri = labeled.uri.clone();
        let in_text_uri = in_text.uri.clone();
        let normal_uri = normal.uri.clone();

        sqlx::query(
            "INSERT INTO appview_post_tags (uri, tag, created_at) VALUES ($1, 'nsfw', now())",
        )
        .bind(&tagged_uri)
        .execute(&pool)
        .await
        .expect("insert nsfw tag row");

        let mut rows = vec![tagged, labeled, in_text, normal];
        super::global_exclude_nsfw(&pool, &mut rows).await;
        // Same mapping get_feed applies when building the xrpc response.
        let feed: Vec<Value> = rows.iter().map(|r| json!({ "post": post_view(r) })).collect();
        let body = serde_json::to_string(&feed).expect("serialize feed");
        assert!(
            !body.contains(&tagged_uri),
            "tag-index-only #nsfw post must be absent from the xrpc feed"
        );
        assert!(
            !body.contains(&labeled_uri),
            "NSFW-labeled post must be absent from the xrpc feed"
        );
        assert!(
            !body.contains(&in_text_uri),
            "inline #nsfw text post must be absent from the xrpc feed"
        );
        assert!(
            body.contains(&normal_uri),
            "normal post must be present in the xrpc feed"
        );

        // Deterministic reruns: drop the fixture tag row (uri is unique per
        // run, but keep the table clean for sibling tests).
        let _ = sqlx::query("DELETE FROM appview_post_tags WHERE uri = $1")
            .bind(&tagged_uri)
            .execute(&pool)
            .await;
    }

    // ---- Topic-confidence admission rule (migration 123) regression tests ----
    // Every DB-backed case runs sync_topic_terms first (seeds topic_key_terms
    // key/keyword/related rows and the NSFW policy tables), with the kw-repair
    // marker pinned beforehand so no spawned repair's global kw: purge races
    // these assertions.

    async fn confidence_admit_count(pool: &sqlx::PgPool, topic: &str, uri: &str) -> i64 {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM post_topic_admits WHERE topic = $1 AND uri = $2",
        )
        .bind(topic)
        .bind(uri)
        .fetch_one(pool)
        .await
        .expect("count admits rows")
    }

    async fn confidence_any_admit_count(pool: &sqlx::PgPool, uri: &str) -> i64 {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM post_topic_admits WHERE uri = $1")
            .bind(uri)
            .fetch_one(pool)
            .await
            .expect("count all admits rows for uri")
    }

    /// Backfill covers posts stored BEFORE migration 123: posts inserted
    /// under `SET LOCAL appview.skip_admits='on'` (tags land, admits eval is
    /// skipped — exactly the shape of pre-migration data) must be admitted
    /// by a single `appview_backfill_topic_admits()` call with the same
    /// (a)/(b)/(c)/NSFW outcomes the live triggers give. Fixture vocabulary
    /// is foreign (`bfu3`/`ttu3`/`bbu3`/`bxu3`/`bfu4`) so sibling tests'
    /// topics and URIs are untouched; `bxu3` is a kind 'key' row of the
    /// sibling fixture topic `bfu4`, so the extra post (`#ttu3 #bxu3`) now
    /// admits to BOTH `bfu3` and `bfu4` (rule (c) removed, issue #103).
    #[tokio::test]
    async fn t_backfill_covers_preexisting_posts() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        // Same deterministic setup as every confidence test: pin the kw
        // marker (no global repair race) and seed the vocabulary. The seed
        // matters twice over here — fail-closed NSFW (migration 123 blocks
        // everything while either policy table is empty) and the boot-owned
        // claim rows the backfill joins against.
        pin_kw_repair_marker(&pool).await;
        sync_topic_terms(&pool).await;
        // Foreign fixture vocabulary claimed before the posts so the
        // backfill's claim join has rows to match (same shape
        // sync_topic_terms seeds for real topics).
        sqlx::query(
            "INSERT INTO topic_key_terms (topic, kterm, kind) VALUES \
             ('bfu3', 'ttu3', 'key'), ('bfu3', 'bbu3', 'related'), \
             ('bfu4', 'bxu3', 'key') \
             ON CONFLICT (topic, kterm, kind) DO NOTHING",
        )
        .execute(&pool)
        .await
        .expect("insert bfu3/bfu4 fixture claims");
        let u = crate::ap::testutil::unique();
        let mk = |i: u8| format!("https://conf.test/bf/{u}/{i}");
        let (alone, paired, extra, nsfw) = (mk(1), mk(2), mk(3), mk(4));
        let uris = vec![alone.clone(), paired.clone(), extra.clone(), nsfw.clone()];
        // Pre-migration simulation: posts + extracted tags land inside one
        // tx whose admits eval is GUC-skipped, so `post_topic_admits` looks
        // exactly like data stored before migration 123.
        let mut tx = pool.begin().await.expect("begin pre-gate fixture tx");
        sqlx::query("SET LOCAL appview.skip_admits='on'")
            .execute(&mut *tx)
            .await
            .expect("skip admits eval for pre-gate inserts");
        for (i, uri, text, labels) in [
            (1u8, alone.as_str(), "probe #ttu3", None),
            (2, paired.as_str(), "probe #ttu3 #bbu3", None),
            (3, extra.as_str(), "probe #ttu3 #bxu3", None),
            // Claim-clean tags + an nsfw label: the zero-row outcome below
            // can only come from the backfill's NSFW short-circuit,
            // never from rule 1 (its tags are claim-clean).
            (4, nsfw.as_str(), "probe #ttu3 #bbu3", Some(r#"["nsfw"]"#)),
        ] {
            sqlx::query(
                "INSERT INTO appview_posts (uri, cid, author_did, text, labels, created_at) \
                 VALUES ($1, $2, $3, $4, $5::jsonb, now())",
            )
            .bind(uri)
            .bind(format!("cid{u}-{i}"))
            .bind(format!("did:plc:bf{u}"))
            .bind(text)
            .bind(labels)
            .execute(&mut *tx)
            .await
            .expect("insert pre-gate fixture post");
        }
        let pre: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM post_topic_admits WHERE uri = ANY($1)",
        )
        .bind(&uris)
        .fetch_one(&mut *tx)
        .await
        .expect("count pre-gate admits rows");
        assert_eq!(pre, 0, "skip_admits inserts must leave zero admits rows");
        tx.commit().await.expect("commit pre-gate fixture tx");
        // One-shot recompute over the whole uri space (p_topic NULL).
        let n: i64 = sqlx::query_scalar("SELECT appview_backfill_topic_admits()")
            .fetch_one(&pool)
            .await
            .expect("run one-shot admits backfill");
        assert!(
            n >= 2,
            "backfill must insert at least the solo + paired admits (shared test DB may add more), got {n}"
        );
        assert_eq!(
            confidence_admit_count(&pool, "bfu3", &alone).await,
            1,
            "backfill must admit the pre-existing solo topic post"
        );
        assert_eq!(
            confidence_admit_count(&pool, "bfu3", &paired).await,
            1,
            "backfill must admit the pre-existing topic + related post"
        );
        assert_eq!(
            confidence_any_admit_count(&pool, &extra).await,
            2,
            "cross-topic key post now admits to BOTH topics (rule (c) removed)"
        );
        assert_eq!(
            confidence_admit_count(&pool, "bfu4", &extra).await,
            1,
            "bfu4 admits the extra post that carries its key tag"
        );
        assert_eq!(
            confidence_any_admit_count(&pool, &nsfw).await,
            0,
            "backfill must give the NSFW-failing post no admits rows"
        );
        confidence_cleanup(&pool, uris).await;
        sqlx::query("DELETE FROM topic_key_terms WHERE topic IN ('bfu3', 'bfu4')")
            .execute(&pool)
            .await
            .expect("cleanup bfu3/bfu4 fixture claims");
    }

    /// (a) Eval-error fail-stale: when the recompute errors, the post's
    /// admission rows must be deleted and STAY deleted — the pre-edit
    /// admission must not survive the error (the old single-block eval
    /// restored it via subtransaction rollback). Forcing mechanism, per the
    /// owner's "rename post_topic_admits inside a transaction to force an
    /// error": a whole-table rename was empirically ruled out (plpgsql
    /// plans re-resolve the relation BY NAME on replan, so the rename breaks
    /// the delete path too and the row set becomes unreachable — "not
    /// admitted" could never be observed). `RENAME COLUMN created_at` on
    /// `post_topic_admits` forces the same kind of schema error precisely
    /// where the recompute fails (its INSERT names the column) while the
    /// fail-stale delete (`DELETE … WHERE uri = p_uri`) stays operable. The
    /// final ROLLBACK restores the column, keeping the shared test DB whole.
    #[tokio::test]
    async fn t_eval_error_leaves_post_not_admitted() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        pin_kw_repair_marker(&pool).await;
        sync_topic_terms(&pool).await;
        sqlx::query(
            "INSERT INTO topic_key_terms (topic, kterm, kind) VALUES \
             ('fsu4', 'ttu4', 'key'), ('fsu4', 'bbu4', 'related'), \
             ('fsu6', 'bxu4', 'key') \
             ON CONFLICT (topic, kterm, kind) DO NOTHING",
        )
        .execute(&pool)
        .await
        .expect("insert fsu4/fsu6 fixture claims");
        let u = crate::ap::testutil::unique();
        let uri = format!("https://conf.test/fs/{u}/1");
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, text, created_at) \
             VALUES ($1, $2, $3, $4, now())",
        )
        .bind(&uri)
        .bind(format!("cidfs-{u}"))
        .bind(format!("did:plc:fs{u}"))
        .bind("probe #ttu4")
        .execute(&pool)
        .await
        .expect("insert fail-stale fixture post");
        assert_eq!(
            confidence_admit_count(&pool, "fsu4", &uri).await,
            1,
            "solo topic post must be admitted before the forced error"
        );
        // (a), owner's literal steps: the rename (here column-level) inside
        // a transaction forces the eval error; the edit adds an outsider
        // tag, which must leave the post NOT admitted afterwards.
        let mut tx = pool.begin().await.expect("begin fail-stale tx");
        // Lock-order contract (migration 123): every tx touching the nsfw/
        // kterms/admits/tags tables takes the advisory recompute lock FIRST.
        // The schema poke below grabs ACCESS EXCLUSIVE on an admits table
        // before the trigger chain demands the advisory - take the advisory
        // at the tx head so the poke serializes instead of deadlocking (ABBA)
        // against concurrent advisory-first writers.
        sqlx::query("SELECT pg_advisory_xact_lock(1230640)")
            .execute(&mut *tx)
            .await
            .expect("take topic-admit recompute advisory lock first");
        sqlx::query("ALTER TABLE post_topic_admits RENAME COLUMN created_at TO created_at_x")
            .execute(&mut *tx)
            .await
            .expect("force recompute error via column rename");
        sqlx::query("UPDATE appview_posts SET text = 'probe #ttu4 #bxu4' WHERE uri = $1")
            .bind(&uri)
            .execute(&mut *tx)
            .await
            .expect("edit post under forced eval error");
        let post_error: i64 =
            sqlx::query_scalar("SELECT count(*) FROM post_topic_admits WHERE uri = $1")
                .bind(&uri)
                .fetch_one(&mut *tx)
                .await
                .expect("query admits row set under the rename");
        assert_eq!(
            post_error, 0,
            "forced eval error must leave the post's admits rows deleted (fail-stale)"
        );
        tx.rollback().await.expect("rollback rename + edit");
        // The same edit on the clean path (schema restored) lands the
        // outcome the rule itself now produces: fsu4's literal key ttu4 and
        // fsu6's literal key bxu4 are both present (rule (c) removed), so
        // both topics admit — pinning that the fail-stale empty row set is
        // the error's doing, not the rule.
        sqlx::query("UPDATE appview_posts SET text = 'probe #ttu4 #bxu4' WHERE uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await
            .expect("re-apply reject edit on the clean path");
        assert_eq!(
            confidence_any_admit_count(&pool, &uri).await,
            2,
            "clean path admits both topics claiming their literal keys (rule (c) removed); fail-stale empty set is the error's doing"
        );
        confidence_cleanup(&pool, vec![uri]).await;
        sqlx::query("DELETE FROM topic_key_terms WHERE topic IN ('fsu4', 'fsu6')")
            .execute(&pool)
            .await
            .expect("cleanup fsu4/fsu6 fixture claims");
    }

    /// (b) Edit-to-reject fail-stale: same forced error, opposite edit. A
    /// post admitted with T + R(T) is edited to drop the related tag (the
    /// edit demands rejection under rule 1 — the literal claim tag alone is
    /// gone from the text, so its swept tag row stops qualifying). The eval
    /// errors mid-recompute; the fail-stale handler must still leave the
    /// post NOT admitted — the pre-error admission must never be restored.
    #[tokio::test]
    async fn t_eval_error_edit_to_reject_leaves_not_admitted() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        pin_kw_repair_marker(&pool).await;
        sync_topic_terms(&pool).await;
        sqlx::query(
            "INSERT INTO topic_key_terms (topic, kterm, kind) VALUES \
             ('fsu5', 'ttu5', 'key'), ('fsu5', 'bbu5', 'related') \
             ON CONFLICT (topic, kterm, kind) DO NOTHING",
        )
        .execute(&pool)
        .await
        .expect("insert fsu5 fixture claims");
        let u = crate::ap::testutil::unique();
        let uri = format!("https://conf.test/fs/{u}/2");
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, text, created_at) \
             VALUES ($1, $2, $3, $4, now())",
        )
        .bind(&uri)
        .bind(format!("cidfs-{u}"))
        .bind(format!("did:plc:fs{u}"))
        .bind("probe #ttu5 #bbu5")
        .execute(&pool)
        .await
        .expect("insert edit-to-reject fixture post");
        assert_eq!(
            confidence_admit_count(&pool, "fsu5", &uri).await,
            1,
            "topic + related post must be admitted before the forced error"
        );
        let mut tx = pool.begin().await.expect("begin edit-to-reject tx");
        // Lock-order contract (migration 123): every tx touching the nsfw/kterms/
        // admits/tags tables takes the advisory recompute lock FIRST. The schema
        // poke below grabs ACCESS EXCLUSIVE on an admits table before the trigger
        // chain demands the advisory - take the advisory at the tx head so the
        // poke serializes instead of deadlocking (ABBA) against concurrent
        // advisory-first writers.
        sqlx::query("SELECT pg_advisory_xact_lock(1230640)")
            .execute(&mut *tx)
            .await
            .expect("take topic-admit recompute advisory lock first");
        sqlx::query("ALTER TABLE post_topic_admits RENAME COLUMN created_at TO created_at_x")
            .execute(&mut *tx)
            .await
            .expect("force recompute error via column rename");
        // Drop the topic tag from the text: the row trigger's stale-tag sweep
        // deletes its tag row (that DELETE is what fires the stmt trigger and
        // the eval under the rename), so the edit's demanded outcome is
        // "no topic claim left -> not admitted".
        sqlx::query("UPDATE appview_posts SET text = 'probe #bbu5' WHERE uri = $1")
            .bind(&uri)
            .execute(&mut *tx)
            .await
            .expect("edit-to-reject under forced eval error");
        let post_error: i64 =
            sqlx::query_scalar("SELECT count(*) FROM post_topic_admits WHERE uri = $1")
                .bind(&uri)
                .fetch_one(&mut *tx)
                .await
                .expect("query admits row set under the rename");
        assert_eq!(
            post_error, 0,
            "forced eval error on a reject-demanded edit must leave no admits rows (fail-stale)"
        );
        tx.rollback().await.expect("rollback rename + edit");
        // Same edit on the clean path lands the reject the edit demands
        // (rule 1: no literal claim tag left) — fail-stale matches the rule.
        sqlx::query("UPDATE appview_posts SET text = 'probe #bbu5' WHERE uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await
            .expect("re-apply edit-to-reject on the clean path");
        assert_eq!(
            confidence_any_admit_count(&pool, &uri).await,
            0,
            "the edit's demanded outcome is reject (rule 1)"
        );
        confidence_cleanup(&pool, vec![uri]).await;
        sqlx::query("DELETE FROM topic_key_terms WHERE topic = 'fsu5'")
            .execute(&pool)
            .await
            .expect("cleanup fsu5 fixture claims");
    }

    /// Chunked driver recompute under the pre-gate simulation: 2001 posts
    /// stored with `appview.skip_admits='on'` carry tag rows but zero admits
    /// rows; `backfill_topic_admits_chunked` must walk the uri space in
    /// 2000-uri chunks, recompute all 2001 fixture posts (>= because the
    /// walk is global and re-inserts every walked uri's rows), leave exactly
    /// 2001 admits rows for the unique fixture topic, delete the
    /// `topic_admits_backfill` work-order flag on success, and no-op on a
    /// second run (presence-only guard).
    #[tokio::test]
    async fn t_backfill_chunked_driver_recomputes_under_skip() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        pin_kw_repair_marker(&pool).await;
        sync_topic_terms(&pool).await;
        let u = crate::ap::testutil::unique();
        let topic = format!("chk{u}");
        // Foreign fixture claim (same shape as the boot seed's rows) so the
        // recompute's claim join has rows to match. The topic is unique per
        // run, so the exact fixture-topic count below cannot be perturbed by
        // sibling tests' posts.
        sqlx::query(
            "INSERT INTO topic_key_terms (topic, kterm, kind) VALUES ($1, $1, 'key') \
             ON CONFLICT (topic, kterm, kind) DO NOTHING",
        )
        .bind(&topic)
        .execute(&pool)
        .await
        .expect("insert fixture topic claim");
        // Pre-gate simulation: 2001 posts + extracted tag rows land in one
        // tx whose admits eval is GUC-skipped (064's extractor still runs),
        // so `post_topic_admits` looks exactly like data stored before
        // migration 123.
        let mut tx = pool.begin().await.expect("begin pre-gate tx");
        sqlx::query("SET LOCAL appview.skip_admits='on'")
            .execute(&mut *tx)
            .await
            .expect("set skip_admits");
        sqlx::query(&format!(
            "INSERT INTO appview_posts (uri, cid, author_did, text, created_at) \
             SELECT format('https://conf.test/chk{u}/id/%s', i), \
                    format('cid{u}-%s', i), 'did:plc:gfx{u}', 'probe #chk{u}', now() \
             FROM generate_series(1, 2001) AS t(i)"
        ))
        .execute(&mut *tx)
        .await
        .expect("insert 2001 pre-gate posts");
        tx.commit().await.expect("commit pre-gate tx");
        let pre: i64 = sqlx::query_scalar("SELECT count(*) FROM post_topic_admits WHERE topic = $1")
            .bind(&topic)
            .fetch_one(&pool)
            .await
            .expect("count pre-gate admits rows");
        assert_eq!(pre, 0, "pre-gate inserts must produce zero admits rows");
        // Flag the work order (force-set: a sibling's first-ever seed may
        // race the flag window; overwriting is idempotent and correct).
        sqlx::query(
            "INSERT INTO appview_feed_settings (key, value) \
             VALUES ('topic_admits_backfill', 'pending') \
             ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value",
        )
        .execute(&pool)
        .await
        .expect("set topic_admits_backfill flag");
        let n = backfill_topic_admits_chunked(&pool)
            .await
            .expect("run chunked backfill driver");
        assert!(
            n >= 2001,
            "chunked driver must recompute at least the 2001 pre-gate posts, got {n}"
        );
        let fixture: i64 =
            sqlx::query_scalar("SELECT count(*) FROM post_topic_admits WHERE topic = $1")
                .bind(&topic)
                .fetch_one(&pool)
                .await
                .expect("count fixture-topic admits rows");
        assert_eq!(
            fixture, 2001,
            "chunked driver must admit every pre-gate post for the fixture topic"
        );
        // Flag consumed on success...
        let flags: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM appview_feed_settings WHERE key = 'topic_admits_backfill'",
        )
        .fetch_one(&pool)
        .await
        .expect("count work-order flag rows");
        assert_eq!(flags, 0, "driver must delete the work-order flag on success");
        // ...and a second run is a no-op (presence-only guard).
        let n2 = backfill_topic_admits_chunked(&pool)
            .await
            .expect("run chunked backfill driver again");
        assert_eq!(n2, 0, "second driver call must be a no-op (flag gone)");
        // Cleanup: uri-prefix deletes (the exact-uri helper is for small
        // fixtures), posts -> tags -> admits so no recompute runs mid-teardown
        // against rows that are half-gone. One transaction, advisory lock
        // FIRST (migration 123's lock-order contract): the admit-gate
        // triggers take the advisory inside each DELETE, so autocommit
        // deletes cycled against failure-injection tests holding the
        // advisory while waiting on an admits-table column rename.
        let mut tx = pool.begin().await.expect("begin teardown tx");
        sqlx::query("SELECT pg_advisory_xact_lock(1230640)")
            .execute(&mut *tx)
            .await
            .expect("teardown takes topic-admit advisory lock first");
        for table in ["appview_posts", "appview_post_tags", "post_topic_admits"] {
            sqlx::query(&format!("DELETE FROM {table} WHERE uri LIKE $1"))
                .bind(format!("https://conf.test/chk{u}/id/%"))
                .execute(&mut *tx)
                .await
                .expect("delete fixture rows");
        }
        tx.commit().await.expect("commit teardown tx");
        sqlx::query("DELETE FROM topic_key_terms WHERE topic = $1")
            .bind(&topic)
            .execute(&pool)
            .await
            .expect("cleanup fixture topic claim");
        // Defensive: also cover the second-run state if an assert above panics.
        sqlx::query("DELETE FROM appview_feed_settings WHERE key = 'topic_admits_backfill'")
            .execute(&pool)
            .await
            .expect("delete work-order flag");
    }

    /// (a) A solo topic hashtag must land an admits row for the topic that
    /// claims it.
    #[tokio::test]
    async fn t_solo_admits_post() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        pin_kw_repair_marker(&pool).await;
        sync_topic_terms(&pool).await;
        let u = crate::ap::testutil::unique();
        let uri = format!("at://did:plc:gfx{u}/app.bsky.feed.post/1");
        confidence_insert_post(&pool, &uri, &format!("cid{u}"), &format!("did:plc:gfx{u}"), "#tattoos", None).await;
        assert_eq!(
            confidence_admit_count(&pool, "tattoos", &uri).await,
            1,
            "solo topic hashtag must admit its topic"
        );
        confidence_cleanup(&pool, vec![uri.clone()]).await;
    }

    /// (b) Topic hashtag + only related-set tags must still admit.
    #[tokio::test]
    async fn t_plus_related_admits_post() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        pin_kw_repair_marker(&pool).await;
        sync_topic_terms(&pool).await;
        let u = crate::ap::testutil::unique();
        let uri = format!("at://did:plc:gfx{u}/app.bsky.feed.post/1");
        confidence_insert_post(
            &pool,
            &uri,
            &format!("cid{u}"),
            &format!("did:plc:gfx{u}"),
            "#tattoos #tattooart",
            None,
        )
        .await;
        assert_eq!(
            confidence_admit_count(&pool, "tattoos", &uri).await,
            1,
            "topic tag plus R(T) tag must admit"
        );
        confidence_cleanup(&pool, vec![uri.clone()]).await;
    }

    /// (c) Topic hashtag + another topic's key hashtag both admit — each
    /// topic's literal key tag is present and rule (c) is gone (issue #103
    /// round 2); a bare unrelated (non-key) co-tag also admits.
    #[tokio::test]
    async fn t_plus_unrelated_and_cross_key_both_admit() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        pin_kw_repair_marker(&pool).await;
        sync_topic_terms(&pool).await;
        let u = crate::ap::testutil::unique();
        let uri = format!("at://did:plc:gfx{u}/app.bsky.feed.post/1");
        confidence_insert_post(
            &pool,
            &uri,
            &format!("cid{u}"),
            &format!("did:plc:gfx{u}"),
            "#tattoos #feetmen",
            None,
        )
        .await;
        assert_eq!(
            confidence_admit_count(&pool, "tattoos", &uri).await,
            1,
            "a bare unrelated (non-key) co-tag must no longer reject the topic (issue #103)"
        );
        confidence_cleanup(&pool, vec![uri.clone()]).await;
        // Contamination walk: travel is a real topic's key tag — beside
        // #tattoos it must reject the tattoos claim (and travel itself).
        let uri2 = format!("at://did:plc:gfx{u}/app.bsky.feed.post/2");
        confidence_insert_post(
            &pool,
            &uri2,
            &format!("cid{u}"),
            &format!("did:plc:gfx{u}"),
            "#tattoos #travel",
            None,
        )
        .await;
        assert_eq!(
            confidence_admit_count(&pool, "tattoos", &uri2).await,
            1,
            "cross-topic key no longer rejects the topic (rule (c) removed)"
        );
        assert_eq!(
            confidence_any_admit_count(&pool, &uri2).await,
            2,
            "both topics now claim the cross-topic key post (rule (c) removed)"
        );
        confidence_cleanup(&pool, vec![uri2]).await;
    }

    /// Shared-key behavior (issue #103 round 2): `coldwave` is a kind 'key'
    /// term of BOTH post-punk and darkwave in TOPICS. With rule (c) removed
    /// neither topic self-rejects, and each topic whose literal key tag is
    /// present admits — `#postpunk #coldwave` lands in BOTH feeds.
    #[tokio::test]
    async fn t_shared_own_key_never_self_rejects() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        pin_kw_repair_marker(&pool).await;
        sync_topic_terms(&pool).await;
        let u = crate::ap::testutil::unique();
        let uri = format!("at://did:plc:gfx{u}/app.bsky.feed.post/1");
        confidence_insert_post(
            &pool,
            &uri,
            &format!("cid{u}"),
            &format!("did:plc:gfx{u}"),
            "#postpunk #coldwave",
            None,
        )
        .await;
        assert_eq!(
            confidence_admit_count(&pool, "post-punk", &uri).await,
            1,
            "a key term shared with another topic must never self-reject its own topic"
        );
        assert_eq!(
            confidence_admit_count(&pool, "darkwave", &uri).await,
            1,
            "coldwave is darkwave's literal key tag, so darkwave admits too (rule (c) removed)"
        );
        confidence_cleanup(&pool, vec![uri.clone()]).await;
        // Own related term that is another topic's key: `hiking` ∈ R(camping)
        // AND a kind 'key' term of topic hiking, and `camping` ∈ R(hiking)
        // AND a key of topic camping — a bare rule (c) used to reject #camping
        // #hiking from BOTH admits sets (total starvation, issue #103's
        // class); with rule (c) gone both admit.
        let uri2 = format!("at://did:plc:gfx{u}/app.bsky.feed.post/2");
        confidence_insert_post(
            &pool,
            &uri2,
            &format!("cid{u}"),
            &format!("did:plc:gfx{u}"),
            "#camping #hiking",
            None,
        )
        .await;
        assert_eq!(
            confidence_admit_count(&pool, "camping", &uri2).await,
            1,
            "an own R(T) term that is another topic's key must not self-reject"
        );
        assert_eq!(
            confidence_admit_count(&pool, "hiking", &uri2).await,
            1,
            "the partner topic's own related view must admit too (symmetric pair)"
        );
        confidence_cleanup(&pool, vec![uri2]).await;
    }

    /// Foot-flood probes (#feetmen and kin) must fail the confidence gate:
    /// no admits row for the #tattoos post, and the walk for the `tattoos`
    /// tag returns the clean control post but never the flood. Mechanism
    /// note (issue #103 rule (c) removed): the foot co-tags no longer gate
    /// anything — the flood is gated because
    /// `#daddykink`/`#footfetish` are NSFW vocabulary terms, so
    /// `appview_post_is_nsfw` gives the post no admits rows at all.
    #[tokio::test]
    async fn foot_leak_fails_topic_confidence_gate() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        pin_kw_repair_marker(&pool).await;
        sync_topic_terms(&pool).await;
        let u = crate::ap::testutil::unique();
        let clean_uri = format!("at://did:plc:gfx{u}/app.bsky.feed.post/1");
        let leak_uri = format!("at://did:plc:gfx{u}/app.bsky.feed.post/2");
        // 064's extractor is hashtag-only, so each foot term is written as a
        // real hashtag - a text-only flood would never become tag rows and
        // could not exercise the recompute.
        confidence_insert_post(
            &pool,
            &clean_uri,
            &format!("cid{u}a"),
            &format!("did:plc:gfx{u}a"),
            "#tattoos",
            None,
        )
        .await;
        confidence_insert_post(
            &pool,
            &leak_uri,
            &format!("cid{u}b"),
            &format!("did:plc:gfx{u}b"),
            "#tattoos #feetmen #soles #malefeet #guyfeet #daddyfeet #footfet #toes #feet #daddykink #footfetish #mensfeet #footmen #menfeet #feetmale #beard",
            None,
        )
        .await;
        assert_eq!(
            confidence_admit_count(&pool, "tattoos", &leak_uri).await,
            0,
            "foot-flooded post must not be admitted to the topic (NSFW vocab gate)"
        );
        let rows = query_feed_rows(&pool, &["tattoos".to_string()], 100, 0)
            .await
            .expect("walk tattoos tag");
        let uris: Vec<&str> = rows.iter().map(|r| r.uri.as_str()).collect();
        assert!(
            uris.contains(&clean_uri.as_str()),
            "clean #tattoos control post must survive the walk"
        );
        assert!(
            !uris.contains(&leak_uri.as_str()),
            "foot-flooded post must be dropped by the NSFW vocabulary gate"
        );
        confidence_cleanup(&pool, vec![clean_uri, leak_uri]).await;
    }

    /// An NSFW-labeled post gets NO admits rows at all, even for a solo
    /// topic hashtag.
    #[tokio::test]
    async fn nsfw_post_gets_no_admit_rows() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        pin_kw_repair_marker(&pool).await;
        sync_topic_terms(&pool).await;
        let u = crate::ap::testutil::unique();
        let uri = format!("at://did:plc:gfx{u}/app.bsky.feed.post/1");
        confidence_insert_post(
            &pool,
            &uri,
            &format!("cid{u}"),
            &format!("did:plc:gfx{u}"),
            "#tattoos",
            Some(r#"["nsfw"]"#),
        )
        .await;
        assert_eq!(
            confidence_any_admit_count(&pool, &uri).await,
            0,
            "NSFW post must have zero admits rows for every topic"
        );
        confidence_cleanup(&pool, vec![uri.clone()]).await;
    }

    /// Pin migration-123's guard clauses verbatim: the fail-closed NSFW gate
    /// (empty policy vocabulary blocks everything), rule (c)'s permanent
    /// removal (issue #103 round 2), the stale-tag sweep escape hatch, the
    /// chunked recompute entry point, and its staging walk table are
    /// contract — editing the migration must consciously change them
    /// (drift pin, same shape as `nsfw_label_list_matches_migration`).
    #[test]
    fn migration_fail_closed_and_sweep_guards_present() {
        let m = include_str!("../../migrations/123_topic_confidence.sql");
        assert!(
            m.contains("NOT EXISTS (SELECT 1 FROM appview_nsfw_tags)"),
            "migration must keep the fail-closed empty-NSFW-vocab gate"
        );
        assert!(
            !m.contains("k2.kterm = o.tag AND k2.kind = 'key'"),
            "rule (c) must stay removed (issue #103)"
        );
        assert!(
            m.contains("appview.skip_stale_tag_sweep"),
            "migration must keep the stale-tag sweep escape hatch"
        );
        assert!(
            m.contains("appview_backfill_topic_admits_uris"),
            "migration must keep the chunked backfill entry point"
        );
        assert!(
            m.contains("appview_backfill_walk"),
            "migration must keep the backfill staging-walk table"
        );
    }

    /// Fail-closed on an empty NSFW policy vocabulary (work order C): with
    /// an empty policy vocabulary the gate must block admission entirely —
    /// the same post that admits normally gets zero admits rows while both
    /// vocab tables are empty — and admission resumes once the vocab is back.
    #[tokio::test]
    async fn t_empty_nsfw_vocab_blocks_admission() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        pin_kw_repair_marker(&pool).await;
        sync_topic_terms(&pool).await;
        let u = crate::ap::testutil::unique();
        let p1 = format!("at://did:plc:gfx{u}/app.bsky.feed.post/1");
        let mut tx = pool.begin().await.expect("begin empty-vocab tx");
        // Serialize against concurrent evals for the whole probe.
        sqlx::query("SELECT pg_advisory_xact_lock(1230640)")
            .execute(&mut *tx)
            .await
            .expect("take topic-admit recompute lock");
        sqlx::query("TRUNCATE appview_nsfw_tags, appview_adult_domains")
            .execute(&mut *tx)
            .await
            .expect("empty the NSFW policy vocab");
        // Raw INSERT so the full trigger path runs against the
        // truncated-vocab transaction (same shape as every other fixture).
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, text, created_at) \
             VALUES ($1, $2, $3, $4, now())",
        )
        .bind(&p1)
        .bind(format!("cid{u}"))
        .bind(format!("did:plc:gfx{u}"))
        .bind("#tattoos")
        .execute(&mut *tx)
        .await
        .expect("insert post under empty vocab");
        // Count on &mut *tx: the helpers pool a second connection which
        // cannot see this tx's uncommitted TRUNCATE or INSERT.
        let in_tx: i64 = sqlx::query_scalar("SELECT count(*) FROM post_topic_admits WHERE uri = $1")
            .bind(&p1)
            .fetch_one(&mut *tx)
            .await
            .expect("count admits rows in-tx");
        assert_eq!(
            in_tx, 0,
            "empty NSFW vocab must fail closed and block admission entirely"
        );
        tx.rollback().await.expect("roll back empty-vocab probe");
        // Control: the same post shape with the vocab restored admits.
        let p2 = format!("at://did:plc:gfx{u}/app.bsky.feed.post/2");
        confidence_insert_post(
            &pool,
            &p2,
            &format!("cid{u}-2"),
            &format!("did:plc:gfx{u}"),
            "#tattoos",
            None,
        )
        .await;
        assert_eq!(
            confidence_admit_count(&pool, "tattoos", &p2).await,
            1,
            "admission must resume once the NSFW vocabulary is back"
        );
        confidence_cleanup(&pool, vec![p2]).await;
    }

    /// Re-evaluation across an edit lifecycle, pinning both the escape hatch
    /// and the default stale-tag sweep. 064's extractor is INSERT-ONLY (never
    /// deletes tag rows), so dropping a hashtag leaves a stale tag row that
    /// still claims the post — the wrong outcome after the drop — unless the
    /// row fn's sweep deletes it (the default) or `skip_stale_tag_sweep`
    /// preserves it.
    #[tokio::test]
    async fn t_edit_reevaluates_topic_admission() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        pin_kw_repair_marker(&pool).await;
        sync_topic_terms(&pool).await;
        let u = crate::ap::testutil::unique();
        let uri = format!("at://did:plc:gfx{u}/app.bsky.feed.post/1");
        confidence_insert_post(&pool, &uri, &format!("cid{u}"), &format!("did:plc:gfx{u}"), "#tattoos", None).await;
        assert_eq!(
            confidence_admit_count(&pool, "tattoos", &uri).await,
            1,
            "clean post must be admitted"
        );
        // (2) Text edit adds another topic's key hashtag: 064 extracts the
        // new tag row and the migration-123 statement trigger re-evaluates
        // -> still admitted (travel is its own topic's key; rule (c) is
        // gone, issue #103 round 2).
        sqlx::query("UPDATE appview_posts SET text = text || ' #travel' WHERE uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await
            .expect("edit post text");
        assert_eq!(
            confidence_admit_count(&pool, "tattoos", &uri).await,
            1,
            "cross-topic key tag no longer retracts admission (rule (c) removed)"
        );
        // (3) Escape hatch: 064 is INSERT-ONLY; under `skip_stale_tag_sweep`
        // a hashtag dropped from the text leaves its tag row in place, so the
        // recompute still sees the claim and admission persists — the
        // documented 064 deviation's preservation path. First add #travel so
        // both tag rows exist, then drop #tattoos from the text.
        let mut tx = pool.begin().await.expect("begin escape-hatch edit tx");
        sqlx::query("SET LOCAL appview.skip_stale_tag_sweep='on'")
            .execute(&mut *tx)
            .await
            .expect("set skip_stale_tag_sweep");
        sqlx::query("UPDATE appview_posts SET text = '#tattoos #travel' WHERE uri = $1")
            .bind(&uri)
            .execute(&mut *tx)
            .await
            .expect("add travel tag row under escape hatch");
        sqlx::query("UPDATE appview_posts SET text = '#travel' WHERE uri = $1")
            .bind(&uri)
            .execute(&mut *tx)
            .await
            .expect("drop the topic tag from the text under escape hatch");
        tx.commit().await.expect("commit escape-hatch edit tx");
        assert_eq!(
            confidence_admit_count(&pool, "tattoos", &uri).await,
            1,
            "escape hatch preserves the stale claim row: dropped #tattoos tag row still admits"
        );
        // (4) Removing the stale tag row is itself a tag-write: the
        // statement trigger re-evaluates and the post stops claiming
        // tattoos (no tag row left for rule 1).
        sqlx::query("DELETE FROM appview_post_tags WHERE uri = $1 AND tag = 'tattoos'")
            .bind(&uri)
            .execute(&pool)
            .await
            .expect("delete stale tag row");
        assert_eq!(
            confidence_admit_count(&pool, "tattoos", &uri).await,
            0,
            "tag-row change must re-evaluate and retract admission once the claim row is gone"
        );
        // (5) Restore the claim: both literal keys present -> re-admit.
        sqlx::query("UPDATE appview_posts SET text = '#tattoos #travel' WHERE uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await
            .expect("re-add the topic tag");
        assert_eq!(
            confidence_admit_count(&pool, "tattoos", &uri).await,
            1,
            "literal topic tag back -> re-admitted"
        );
        // (6) Default sweep path (no escape hatch): drop #tattoos from the
        // text — the row fn's sweep deletes the stale row within the same
        // edit (unlike step 3's hatch) -> admission retracts.
        sqlx::query("UPDATE appview_posts SET text = '#travel' WHERE uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await
            .expect("drop the topic tag on the default path");
        assert_eq!(
            confidence_admit_count(&pool, "tattoos", &uri).await,
            0,
            "default stale-tag sweep must delete the dropped hashtag row and retract admission"
        );
        confidence_cleanup(&pool, vec![uri.clone()]).await;
    }

    /// A keyword claim admits a topic through a related-set tag: #tent alone
    /// claims nothing (tent is related to camping, not a claim tag), and
    /// rule 1 needs a literal topic tag, so the `kw:camp` keyword row plus
    /// the literal `#camp` tag admits camping with tent ∈ R(camping). This
    /// focuses the claim path on keyword-kind rows.
    #[tokio::test]
    async fn t_plus_keyword_claim_admits_topic() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        pin_kw_repair_marker(&pool).await;
        sync_topic_terms(&pool).await;
        let u = crate::ap::testutil::unique();
        let uri = format!("at://did:plc:gfx{u}/app.bsky.feed.post/1");
        confidence_insert_post(
            &pool,
            &uri,
            &format!("cid{u}"),
            &format!("did:plc:gfx{u}"),
            "#tent tent under stars",
            None,
        )
        .await;
        assert_eq!(
            confidence_any_admit_count(&pool, &uri).await,
            0,
            "a related-set tag alone must not claim any topic"
        );
        sqlx::query(
            "INSERT INTO appview_post_tags (tag, uri, created_at) VALUES ('kw:camp', $1, now()) \
             ON CONFLICT DO NOTHING",
        )
        .bind(&uri)
        .execute(&pool)
        .await
        .expect("insert keyword claim row");
        // Rule 1: the literal topic tag completes the admission — the kw
        // row claims the topic, #camp is its non-kw key/keyword tag.
        sqlx::query(
            "INSERT INTO appview_post_tags (tag, uri, created_at) VALUES ('camp', $1, now()) \
             ON CONFLICT DO NOTHING",
        )
        .bind(&uri)
        .execute(&pool)
        .await
        .expect("insert literal topic tag row");
        assert_eq!(
            confidence_admit_count(&pool, "camping", &uri).await,
            1,
            "kw:camp keyword claim plus R(camping) tag and the literal #camp tag must admit camping"
        );
        confidence_cleanup(&pool, vec![uri.clone()]).await;
    }

    /// Rule 1 regression: a keyword-kind hashtag alone never admits. For the
    /// ska topic `skanking` is a keyword term (not a key/tag), so a post whose
    /// only hashtag is `#skanking` claims ska but carries no literal topic tag
    /// and must keep zero admits rows.
    #[tokio::test]
    async fn t_keyword_tag_alone_never_admits_topic() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        pin_kw_repair_marker(&pool).await;
        sync_topic_terms(&pool).await;
        let u = crate::ap::testutil::unique();
        let uri = format!("at://did:plc:gfx{u}/app.bsky.feed.post/1");
        confidence_insert_post(
            &pool,
            &uri,
            &format!("cid{u}"),
            &format!("did:plc:gfx{u}"),
            "#skanking",
            None,
        )
        .await;
        assert_eq!(
            confidence_admit_count(&pool, "ska", &uri).await,
            0,
            "a keyword-kind hashtag alone must not admit its topic"
        );
        confidence_cleanup(&pool, vec![uri.clone()]).await;
    }

    /// Owner-reported leak (test server): this topless post showed up in the
    /// tattoos feed. `#tattoos` is a tattoos key tag; the other hashtags
    /// (`#topless` and five more) are NSFW vocabulary terms, so the NSFW
    /// gate must give the post no admits rows — rule (c) is gone (issue
    /// #103 round 2); the label/vocab path gates it.
    #[tokio::test]
    async fn t_leaked_topless_post_never_admits_tattoos() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        pin_kw_repair_marker(&pool).await;
        sync_topic_terms(&pool).await;
        let u = crate::ap::testutil::unique();
        let uri = format!("at://did:plc:gfx{u}/app.bsky.feed.post/1");
        confidence_insert_post(
            &pool,
            &uri,
            &format!("cid{u}"),
            &format!("did:plc:gfx{u}"),
            "That booty nice and round! #fucktographer #hotel #butt #bigpoppamexmodels #culo #hotelfun #savannah #booty #thong #tattoos #topless",
            None,
        )
        .await;
        assert_eq!(
            confidence_admit_count(&pool, "tattoos", &uri).await,
            0,
            "the leaked topless post must not be admitted to the tattoos topic"
        );
        confidence_cleanup(&pool, vec![uri.clone()]).await;
    }

    /// Rule 1 regression: a bare keyword mention never admits. `kw:camp`
    /// claims camping and tent ∈ R(camping), but with no literal non-kw
    /// topic tag the post must carry zero admits rows — a keyword claim
    /// alone (bare mention) must not admit.
    #[tokio::test]
    async fn t_keyword_claim_requires_topic_tag() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        pin_kw_repair_marker(&pool).await;
        sync_topic_terms(&pool).await;
        let u = crate::ap::testutil::unique();
        let uri = format!("at://did:plc:gfx{u}/app.bsky.feed.post/1");
        confidence_insert_post(
            &pool,
            &uri,
            &format!("cid{u}"),
            &format!("did:plc:gfx{u}"),
            "#tent tent under stars",
            None,
        )
        .await;
        sqlx::query(
            "INSERT INTO appview_post_tags (tag, uri, created_at) VALUES ('kw:camp', $1, now()) \
             ON CONFLICT DO NOTHING",
        )
        .bind(&uri)
        .execute(&pool)
        .await
        .expect("insert keyword claim row");
        assert_eq!(
            confidence_any_admit_count(&pool, &uri).await,
            0,
            "a keyword claim alone (bare mention) must not admit any topic"
        );
        confidence_cleanup(&pool, vec![uri.clone()]).await;
    }

    /// Non-topic tag names pass through the gate: with no topic claiming
    /// `somenontopictag`, the function admits regardless of the post's
    /// admits rows.
    #[tokio::test]
    async fn gate_passes_through_non_topic_tags() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        pin_kw_repair_marker(&pool).await;
        sync_topic_terms(&pool).await;
        let u = crate::ap::testutil::unique();
        let uri = format!("at://did:plc:gfx{u}/app.bsky.feed.post/1");
        // No hashtags and no keyword terms: no tag rows, no claims, no
        // admits rows.
        confidence_insert_post(
            &pool,
            &uri,
            &format!("cid{u}"),
            &format!("did:plc:gfx{u}"),
            "a quiet spot by the river",
            None,
        )
        .await;
        assert_eq!(
            confidence_any_admit_count(&pool, &uri).await,
            0,
            "non-topic post must have no admits rows"
        );
        let passes = sqlx::query_scalar::<_, bool>("SELECT appview_topic_admitted($1, $2)")
            .bind(&uri)
            .bind("somenontopictag")
            .fetch_one(&pool)
            .await
            .expect("gate check");
        assert!(passes, "non-topic tag names must pass through the gate");
        confidence_cleanup(&pool, vec![uri.clone()]).await;
    }

    /// Every TOPIC_RELATED_SETS key must resolve to a real topic, and the
    /// seeded related rows for tattoos must exclude `ink` (owner
    /// 2026-12-15).
    #[tokio::test]
    async fn t_related_sets_resolve_and_tattoo_excludes_ink() {
        for (key, _) in TOPIC_RELATED_SETS {
            assert!(
                find_topic(key).is_some(),
                "related set for unknown topic key {key:?}"
            );
        }
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        pin_kw_repair_marker(&pool).await;
        sync_topic_terms(&pool).await;
        let related: Vec<String> = sqlx::query_scalar(
            "SELECT kterm FROM topic_key_terms WHERE topic = 'tattoos' AND kind = 'related'",
        )
        .fetch_all(&pool)
        .await
        .expect("read seeded related rows");
        assert!(
            !related.iter().any(|t| t == "ink"),
            "ink must not be in tattoos' related set"
        );
    }

    /// T1 — sync path: re-ingesting the same Note with a shrunken tag set
    /// reconciles `appview_post_tags` through `appview_sync_post_tags`
    /// (stray tag row deleted) while the topic admission stays admitted
    /// under rule (c) removal.
    #[tokio::test]
    async fn t_reingest_sync_shrinks_tag_set() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        unsafe { std::env::set_var("AP_INGEST_ENABLED", "true") };
        pin_kw_repair_marker(&pool).await;
        sync_topic_terms(&pool).await;
        let u = crate::ap::testutil::unique();
        let uri = format!("https://conf.test/p/{u}");
        let activity = |tags: &[&str]| {
            let tag: Vec<serde_json::Value> = tags
                .iter()
                .map(|t| serde_json::json!({"type": "Hashtag", "name": format!("#{t}")}))
                .collect();
            let content = tags
                .iter()
                .map(|t| format!("#{t}"))
                .collect::<Vec<_>>()
                .join(" ");
            serde_json::json!({
                "type": "Create",
                "actor": format!("https://conf.test/u/{u}"),
                "object": {
                    "id": uri,
                    "type": "Note",
                    "attributedTo": format!("https://conf.test/u/{u}"),
                    "content": format!("<p>{content}</p>"),
                    "published": "2026-12-15T09:00:00Z",
                    "tag": tag
                }
            })
        };
        let mut conn = pool.acquire().await.expect("acquire conn");
        let n = crate::ap::ingest::ingest_activity(&mut conn, &activity(&["tattoos", "travel"]), None)
            .await
            .expect("ingest tagged Note");
        assert_eq!(n, 1);
        assert_eq!(
            confidence_admit_count(&pool, "tattoos", &uri).await,
            1,
            "cross-topic key extra tag no longer retracts (rule (c) removed)"
        );
        let n = crate::ap::ingest::ingest_activity(&mut conn, &activity(&["tattoos"]), None)
            .await
            .expect("re-ingest edited Note");
        assert_eq!(n, 1);
        let stray: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM appview_post_tags WHERE uri = $1 AND tag = 'travel'",
        )
        .bind(&uri)
        .fetch_one(&pool)
        .await
        .expect("stray tag count");
        assert_eq!(stray, 0, "sync must delete the shrunken-away tag row");
        assert_eq!(
            confidence_admit_count(&pool, "tattoos", &uri).await,
            1,
            "tag-set shrink through the sync must leave the post admitted"
        );
        confidence_cleanup(&pool, vec![uri.clone()]).await;
    }

    /// T2 — delete-cleanup trigger: deleting the `appview_posts` row must
    /// take its `appview_post_tags` and `post_topic_admits` child rows with
    /// it (belt-and-braces: tags DELETE re-eval plus a direct admits scrub).
    #[tokio::test]
    async fn t_delete_cleanup_removes_child_rows() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        pin_kw_repair_marker(&pool).await;
        sync_topic_terms(&pool).await;
        let u = crate::ap::testutil::unique();
        let uri = format!("at://did:plc:gfx{u}/app.bsky.feed.post/1");
        confidence_insert_post(
            &pool,
            &uri,
            &format!("cid{u}"),
            &format!("did:plc:gfx{u}"),
            "probe #tattoos",
            None,
        )
        .await;
        assert_eq!(
            confidence_admit_count(&pool, "tattoos", &uri).await,
            1,
            "precondition: clean post is admitted"
        );
        sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await
            .expect("delete post");
        let tags: i64 = sqlx::query_scalar("SELECT count(*) FROM appview_post_tags WHERE uri = $1")
            .bind(&uri)
            .fetch_one(&pool)
            .await
            .expect("tag count");
        assert_eq!(tags, 0, "delete-cleanup trigger must remove tag rows");
        assert_eq!(
            confidence_any_admit_count(&pool, &uri).await,
            0,
            "delete-cleanup trigger must remove admits rows"
        );
    }

    /// T3 — fail-soft wrap: the eval body is wrapped in `EXCEPTION WHEN
    /// OTHERS -> WARNING`. With a pathological tx-local `search_path` the
    /// body's unqualified table references are unresolvable (42P01) — the
    /// wrap must swallow that into a WARNING: the call returns normally,
    /// no rows land, and nothing errors at the caller. Zero locking, zero
    /// destructive DDL.
    #[tokio::test]
    async fn t_fail_soft_wrap_survives_pathological_eval() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        let u = crate::ap::testutil::unique();
        let uri = format!("at://did:plc:gfx{u}/app.bsky.feed.post/1");
        let mut tx = pool.begin().await.expect("begin fail-soft tx");
// Lock-order contract (migration 123): every tx touching the nsfw/kterms/
// admits/tags tables takes the advisory recompute lock FIRST. The schema
// pokes below grab ACCESS EXCLUSIVE on those tables before the trigger
// chain demands the advisory - take the advisory at the tx head so the
// poke serializes instead of deadlocking (ABBA) against concurrent
// advisory-first writers.
sqlx::query("SELECT pg_advisory_xact_lock(1230640)")
    .execute(&mut *tx)
    .await
    .expect("take topic-admit recompute advisory lock first");
        sqlx::query("SET LOCAL search_path = pg_catalog")
            .execute(&mut *tx)
            .await
            .expect("set pathological search_path");
        sqlx::query("SELECT public.appview_eval_topic_admits($1)")
            .bind(&uri)
            .execute(&mut *tx)
            .await
            .expect("eval must fail-soft (WARNING), not error, on unresolvable tables");
        tx.rollback().await.expect("rollback fail-soft tx");
        assert_eq!(
            confidence_any_admit_count(&pool, &uri).await,
            0,
            "the swallowed failure must leave no admits rows behind"
        );
    }

    /// Drift pin: migration 123 mirrors the Rust NSFW_LABELS list as ILIKE
    /// fragments; every label must appear in the SQL file's text.
    #[test]
    fn nsfw_label_list_matches_migration() {
        let sql = include_str!("../../migrations/123_topic_confidence.sql");
        for label in crate::api::feed::filter::NSFW_LABELS {
            assert!(
                sql.contains(label),
                "migration 123 missing NSFW_LABELS entry {label:?}"
            );
        }
    }

    #[test]
    fn cursor_roundtrip() {
        assert_eq!(decode_cursor(&encode_cursor(150)), 150);
    }
}
