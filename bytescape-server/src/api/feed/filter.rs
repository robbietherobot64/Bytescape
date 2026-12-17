//! Uniform filtering pipeline for all feed posts.
//!
//! Applied uniformly to ALL posts regardless of source or sort mode.
//!
//! Amazon spam exclusion (owner rule): posts that are only an Amazon product
//! link and possibly the listing's own title/description text are blocked from
//! every feed surface, even when they match an interest. [`is_amazon_spam`]
//! implements the classifier; [`apply_nsfw_policy`] folds the exclusion in
//! unconditionally (it is viewer-independent), so every NSFW-gated surface
//! gates Amazon spam too. Post-returning handler surfaces go through
//! [`apply_nsfw_policy_indexed`], which additionally consults the
//! `appview_post_tags` tag index (hashtags stored only in `tags[]` never
//! appear in post text) before folding in [`apply_nsfw_policy`]. Comment
//! surfaces run [`apply_comment_nsfw_policy`] (text + tag index; no Amazon
//! fold — Amazon link spam is a post-level rule).

use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;

use axum::http::HeaderMap;
use regex::Regex;
use uuid::Uuid;

use super::{CommentItem, FeedPost};
use crate::auth;
use crate::db::users::NsfwPref;

/// NSFW label values (from self-labels in appview_posts.labels JSON array).
pub(crate) const NSFW_LABELS: &[&str] = &[
    "nsfw",
    "porn",
    "sexual",
    "nudity",
    "graphic-media",
    "adult",
    "!warn",
    "!hide",
    "!no-unspecified",
];

/// SQL predicate: "this row's own `labels` column carries no NSFW value".
///
/// Generated from [`NSFW_LABELS`] so the database pre-filter and the in-memory
/// policy cannot drift — an earlier hand-copied set omitted `nudity`,
/// `graphic-media`, `adult`, `!hide` and `!no-unspecified`, letting those rows
/// through every query. `ILIKE` keeps the match case-insensitive because the
/// firehose stores self-labels verbatim (`NSFW` is as valid as `nsfw`).
///
/// `labels_column` is the (optionally qualified) column name, e.g. `labels`
/// or `p.labels`. Splice the result into a query as `AND {predicate}`.
///
/// This is the `exclude` predicate — it keeps only rows free of NSFW labels.
/// Prefer [`sql_labels_filter`] when the viewer's [`NsfwPref`] is known; this
/// wrapper is the `exclude` default used by call sites with no viewer context.
pub fn sql_labels_clean(labels_column: &str) -> String {
    sql_labels_filter(labels_column, NsfwPref::Exclude)
}

/// NSFW SQL pre-filter for a given three-state preference.
///
/// Only `exclude` restricts the SQL result set (NSFW rows never leave the
/// database). `blur` and `show` must FETCH the marked rows — the in-memory
/// [`apply_nsfw_policy`] then marks (blur) or unmarks (show) them — so both
/// return a no-op `TRUE` predicate here.
pub fn sql_labels_filter(labels_column: &str, pref: NsfwPref) -> String {
    if pref != NsfwPref::Exclude {
        return "TRUE".to_string();
    }
    let checks: Vec<String> = NSFW_LABELS
        .iter()
        .map(|l| format!("{labels_column}::text ILIKE '%{l}%'"))
        .collect();
    format!("({labels_column} IS NULL OR NOT ({}))", checks.join(" OR "))
}

/// NSFW hashtag patterns (checked against post text).
pub const NSFW_TAGS: &[&str] = &[
    "#nsfw",
    "#porn",
    "#adultcontent",
    "#sexual",
    "#nude",
    "#lewd",
    "#18plus",
    "#xxx",
    "#boobs",
    "#nipples",
    "#pussy",
    "#dick",
    "#anal",
    "#cum",
    "#gayporn",
    "#furrynsfw",
    "#rule34",
    "#onlyfans",
    "#gay",
    "#sex",
    "#erotica",
    "#mature",
    "#explicit",
    "#horny",
    "#fetish",
    "#kink",
    "#nsfwcontent",
    "#adult",
    "#xxxcontent",
    "#hardcore",
    "#nsfwart",
    "#bdsm",
    "#sexy",
    "#nsfwpost",
    "#nsfwpic",
    "#afterdark",
    "#pornhub",
    "#naked",
    "#nudist",
    // Issue #101: common blatant tags missing from the list — owner report:
    // common and blatant nsfw hashtags are still showing up. Evidence:
    // live tag-index row counts — hentai 3957, milf prefix ~4.8k, slut 2610,
    // tits 8707, ass 8101, cumshot, blowjob, goon 15985, penis/vagina/
    // dildo/vibrator below the top-400 count floor but unambiguous. Owner
    // rule 2026-12-14: whole-name matching only — the mid-token names the
    // old prefix rule flagged (`#titans`/`#titanic`/`#titanium`/`#title`,
    // `#assembly`/`#association`/`#asset`, `#goonies`) are clean now.
    "#milf",
    "#hentai",
    "#slut",
    "#cock",
    "#ass",
    "#tit",
    "#tits",
    "#nud",
    "#nudity",
    "#erotic",
    "#blowjob",
    "#handjob",
    "#orgasm",
    "#penis",
    "#vagina",
    "#dildo",
    "#vibrator",
    "#cumshot",
    "#goon",
    // Owner report 2026-12-13 (test build 82741dd6): an unlabelled
    // body-paint video reached the feed through `#tattoo`. Owner rule:
    // `#bodypaint` is likely an NSFW post, so a post carrying it is
    // blocked; `#bodyart`, `#advent`, `#tattoo`, `#black`, `#inked` are
    // not. `#bodypainting` (the stored tag) is an explicit entry too —
    // whole-name matching has no prefix rule.
    "#bodypaint",
    "#bodypainting",
    // Owner-observed leaks (NSFW root-cause report §E) not matched above:
    // neither a prefix nor a listed suffix stem reaches them.
    "#r34",
    "#striptease",
    "#spicysky",
    "#thicc",
    "#ecchi",
    "#lingerie",
    "#cuckold",
    "#webslut",
    "#cocktribute",
    "#zeigegeil",
    "#exibitionist",
    "#nudemale",
    // Proven leak (root-cause report §D post 3): no upstream label ever
    // arrives — text/tag gate is the only catch. These entries gate
    // `#SexToys #Striptease #Upskirt #Spanking` whole-name: `#sextoys` and
    // `#spanking` are explicit entries (owner rule 2026-12-14), `#upskirt`
    // and `#spank` are entries in their own right.
    "#upskirt",
    "#spank",
    // Owner rule 2026-12-14: whole-tag equality only — no prefix matching,
    // no suffix stems. Every full tag the old prefix rule covered is an
    // explicit entry: `#spank` -> #spanking, `#bodypaint` -> #bodypainting,
    // `#sex` -> #sextoys, `#tit`/`#tits` -> #titties #titjob, `#nud`/`#nudity`
    // -> #nudes #nudism, `#hentai` -> #hentaiart, `#milf` -> #milfsoftcore.
    "#spanking",
    "#sextoys",
    "#titties",
    "#titjob",
    "#nudes",
    "#nudism",
    "#hentaiart",
    "#milfsoftcore",
    // The enumerated common tags the old suffix-stem rule covered (issue
    // #8 "kink"/"fetish", issue #101 stems) are explicit too — the stems'
    // unbounded reach is gone (enumeration only): `cock` -> #bigcock,
    // `milf` -> #realmilf, `hentai` -> #aihentai, `slut` -> #cumslut,
    // `tits` -> #bigtits, `boobs` -> #bigboobs, `nudity` -> #zulunudity,
    // `kink`/`fetish` -> #daddykink #footfetish #gayfetish #fetishes.
    "#bigcock",
    "#realmilf",
    "#aihentai",
    "#cumslut",
    "#bigtits",
    "#bigboobs",
    "#zulunudity",
    "#daddykink",
    "#footfetish",
    "#gayfetish",
    "#fetishes",
    // Issue #101 round 3 (2026-12-14): the owner's rule "common and
    // blatant" still leaked after the additions above — these tags were
    // served on hashtag feeds with `nsfw=false`. Test-DB survey (48h
    // window, row counts + sampled texts, recorded before every entry):
    //   creampie 91 (unanimous porn), femdom 113 / findom 134 /
    //   hotwife 132 (fetish spam + explicit cuck/hotwife content),
    //   breasts 147 (porn spam dominant; SFW art/naturist minority is a
    //   documented accepted FP), femboy 192 (mixed porn spam + SFW art —
    //   accepted FP under the owner's blatant standard), sissy 123
    //   (fetish porn/spam dominant), incest 11 (explicit taboo erotica;
    //   `#fdincest`/`#sisterkink` already caught — exact entry only,
    //   no prefix reach: #incestporn would over-flag), teen 127
    //   (porn-spam co-tag pattern; English-word FP accepted under the
    //   owner's blatant standard), shota 9 (explicit, CSAM-adjacent —
    //   flagged deliberately).
    // Surveyed and deliberately NOT added: `rape` (48h sample = news /
    // Epstein-thread hashtags, zero porn rows), `loli` (wholesome anime
    // SFW art, no adult rows — prefix would also reach `#lollipop`),
    // `tranny` (7 rows: trans reclamation/SFW usage — flagging would
    // hide trans users' posts), `exposed` (111 rows but generic English
    // word with observed SFW news/politics usage — FP risk outweighs),
    // `#breast` (bare singular never observed; the `#breasts` entry
    // prefix-reaches the plural — add the singular only when surveyed).
    "#creampie",
    "#femdom",
    "#findom",
    "#hotwife",
    "#breasts",
    "#femboy",
    "#sissy",
    "#incest",
    "#teen",
    "#shota",
    // 2026-12-14 lost-tag restoration (owner order "restore coverage" +
    // reviewer >=100-row survey): the whole-name switch had dropped every
    // compound the old prefix/suffix stems caught beyond the enumerated
    // entries. Restored by enumeration - 201 unambiguous adult tags from
    // the survey's >=100-row list plus 37 owner-requested plurals and
    // variant spellings of entries above. Coverage is enumerated, not
    // exhaustive: a tag absent here is not evidence. Ambiguous names
    // (#cocktail #analytics #cumulusmx ...), identity/lifestyle tags (gay*
    // community tags) and the owner's clean examples stay out - owner
    // call, reported with the change.
    // Goon-family kink community (`#goon` was already an entry).
    "#goonbait", "#gooncave", "#gooned", "#gooner", "#gooneraddict", "#goonerchallenge",
    "#goonercommunity", "#goonercontent", "#goonerenergy", "#goonerheaven", "#goonerlife", "#gooners",
    "#goonersessions", "#goonerslife", "#goonersonly", "#goonerstate", "#goonertraining", "#goonertube",
    "#goonerworld", "#goonette", "#goonfuel", "#gooning", "#goons", "#goonsky",
    // Self-declared NSFW communities - the name itself says NSFW.
    "#ainsfw", "#blueskynsfw", "#bskynsfw", "#ffxivnsfw", "#gaynsfw", "#gposensfw",
    "#gposersnsfw", "#homonsfw", "#irlnsfw", "#nsfwai", "#nsfwartist", "#nsfwbluesky",
    "#nsfwbsky", "#nsfwcommunity", "#nsfwfurry", "#nsfwgames", "#nsfwgay", "#nsfwrp",
    "#nsfws", "#nsfwsky", "#nsfwtwt", "#nsfwx", "#ocnsfw", "#realnsfw",
    "#transnsfw", "#vrchatnsfw", "#xivnsfw",
    // Pornography compounds (old suffix stem `porn`; `#foodporn`,
    // `#unixporn` and the like stay clean).
    "#aiporn", "#amateurporn", "#cuckoldporn", "#furryporn", "#gayinterracial", "#hotwifeporn",
    "#muscleporn", "#pornaddict", "#pornart", "#pornfeed", "#porngay", "#porngifs",
    "#porno", "#pornography", "#pornstar", "#transporn", "#vintagegayporn", "#vintageporn",
    "#xxxhardcore", "#xxxtremecomixxx",
    // Sexual-body-part compounds (`#cockline`, `#cockies` ambiguous,
    // not listed; `#cocktail` stays clean - owner case).
    "#bigblackcock", "#blackcock", "#cockcage", "#cockring", "#cocks", "#cocksucker",
    "#cocksucking", "#cocktributes", "#cockworship", "#cutcock", "#fatcock", "#gaycock",
    "#gaydick", "#hardcock", "#hugecock", "#lockedcock", "#monstercock", "#shecock",
    "#smallcock", "#softcock", "#supremecock", "#thickcock", "#uncutcock",
    // Cum compounds (`#cumshots`/`#cumshot`, `#cumex` variants;
    // `#cumbria`, `#cumulusmx` etc. stay clean).
    "#cumdump", "#cumex", "#cumming", "#cumonface", "#cums", "#cumshots",
    "#cumsluts", "#cumtribute", "#gaycum", "#gaycumdump",
    // Tits/boobs compounds (`#titans`, `#titles` stay clean).
    "#boobsky", "#faketits", "#hugeboobs", "#hugetits", "#naturalboobs", "#naturaltits",
    "#smallboobs", "#smalltits", "#tities", "#titjobs", "#titsnthat", "#titsout",
    "#titss", "#titts", "#tittydrop", "#tittyfuck", "#tittytuesday", "#titz",
    // Slut family (`#cumslut` was already an entry).
    "#bbcslut", "#camslut", "#gayslut", "#sissyslut", "#sluts", "#slutwife",
    "#tslut", "#websluts",
    // Cuckold family (`#cuckold` was already an entry).
    "#cuckoldbrasil", "#cuckoldhusband", "#cuckolding", "#cuckoldloser", "#cuckolds",
    // Anal/ass/dick compounds (`#analog`, `#analysis`, `#assen`,
    // `#assault`, `#dickies` are not sexual evidence).
    "#analplay", "#analsex", "#analstretching", "#analz", "#asses", "#assfuck",
    "#assfucking", "#asshole", "#assplay", "#asss", "#assworship", "#dickgirl",
    "#dicks", "#gayass", "#gayfuck", "#gayfucking",
    // Sex/sexy compounds (old prefix stems `sex`/`#sexy`).
    "#gaysexy", "#sexcam", "#sexchat", "#sexe", "#sexo", "#sext",
    "#sexting", "#sextoy", "#sexuales", "#sexwork", "#sexycam", "#sexycouple",
    "#sexygirl", "#sexymen",
    // Hentai compounds.
    "#hentaicommunity", "#hentaidealer", "#hentaigames", "#hentais",
    // Lewd family.
    "#lewdrp", "#lewds", "#lewdsky", "#lewdtuber", "#lewdvr", "#lewdz",
    // Erotica compounds (`#eroticart`/`#eroticfiction`/
    // `#eroticphotography`/`#eroticromance` are genre/profession names
    // - not listed).
    "#gayerotica",
    // Nude/naked compounds (`#nudeart`, `#nudemodel`, `#nudephotography`
    // are the art/profession false-positive class - not listed).
    "#femalenudity", "#gaynaked", "#gaynude", "#malenudity", "#nakedgay", "#nakedinpublic",
    "#nakedman", "#nakedmen", "#nudemen", "#nudesky", "#nudewoman", "#nudex",
    "#nudez", "#nudies", "#nudists", "#nuds",
    // Kink/fetish compounds (issue #8 kink/fetish, old suffix stems;
    // `#kinks` is the plural of the `#kink` entry).
    "#adultbaby", "#cosplayfetish", "#feetfetish", "#freezefetish", "#gaybdsm", "#gaycest",
    "#gaychastity", "#gayexhib", "#gayexhibitionist", "#gayfeet", "#gayfisting", "#gayfoot",
    "#gaykink", "#gaylocked", "#gaypiss", "#gaypup", "#gayscat", "#gayslave",
    "#gaysoles", "#gaysub", "#hypnokink", "#kinks", "#kinksky", "#kinktober",
    "#malefootfetish", "#pissfetish", "#rapekink", "#sizekink", "#statuefetish", "#timestopfetish",
    // Camming/sex-work and adult-content (`#adultart`, `#adultcommunity`,
    // `#adultcat` ambiguous - not listed).
    "#adultgames", "#adultlive", "#adultwebcams", "#gaywebcam",
    // Sexualised-content tags (the vocabulary already lists `#sexy`).
    "#hornycouple", "#hornygirl", "#onlyfansgirl",
    // Plurals and variant spellings of entries above (owner request:
    // blowjobs, dildos, orgasms, handjobs, vibrators, milfs, titts ...).
    "#18pluss", "#blowjobs", "#dildos", "#handjobs", "#milfs", "#orgasms",
    "#penises", "#vibrators", "#xxxx",
    // 2026-12-15 review-verdict vocabulary extension (owner work order),
    // audited the same day against test-DB row counts + up to 15 sample post
    // texts per tag: 387 listed additions - the 379 residual `genuine` tags
    // of judgment_full.tsv (388 minus the 9 clean-context names pruned in
    // 0fa6cc42), the 6 owner-rated adult tags of the leaked topless post
    // 3n4nx4e3ncs2p (`#topless` `#thong` `#booty` `#butt` `#culo`
    // `#fucktographer`), and the 2 DB-surveyed tags (`#findomme` 230 rows,
    // `#hotwifebrasil` 165 rows). The 2026-12-15 sample-and-name audit then
    // removed 40 of the 387 (predominantly non-adult/mixed usage, or a name
    // that is not an unambiguous sexual-act/sex-organ term where samples were
    // missing); a review pass later the same day restored 8 of the removed
    // names (`#hornyasfuck` `#penisfunfacts` `#pornograf`
    // `#pornografiaesesso` `#pornografiainfantil` `#pornografic`
    // `#pornographie` `#pornos`) as unambiguous porn/sex-organ names under
    // the name-fallback rule (`#penisfunfacts` had been pruned with the 9
    // clean-context names), and a further same-day review pass restored
    // `#peniseducation` and `#penishealth` under the same name rule (both
    // had been pruned with the 9 clean-context names): 357 additions remain
    // (396 audited - 39 pruned overall).
    // Classification table and per-removal samples:
    // docs/reports/nsfw-whole-name-matching-2026-12-14.md. The leak's clean
    // neighbour tags (`#bigpoppamexmodels` `#hotel` `#hotelfun` `#savannah`
    // `#tattoos`) stay out. Alphabetical; mirrored 1:1 in
    // `SWEEP_PRIORITY_TAGS`.
    "#adultfuck", "#anal_creampie", "#analcreampie", "#analdildo", "#analdildoplay", "#analfuck", "#analfucking", "#analgangbang",
    "#analmasturbation", "#analorgasm", "#analsquirt", "#assfucked", "#assistedmasturbation", "#bbwcumslut", "#blowjob_art",
    "#blowjob_face", "#blowjobcumshot", "#blowjobencouragement", "#blowjobfun", "#blowjobpov", "#blowjobqueen", "#blowjobsforever", "#blowjobvideo",
    "#booty", "#butt", "#cockfucking", "#creampiefetish", "#creampieporn", "#creampieslut", "#culo", "#cum_in_vagina",
    "#cumdumpaholic", "#cumdumpberlin", "#cumdumplover", "#cumdumpparis", "#cumdumpparty", "#cumdumppig", "#cumdumps", "#cumdumpslut",
    "#cumdumpsluts", "#cumdumpster", "#cumdumpwhore", "#cumshotcleanup", "#cumslutt", "#cumtributes", "#cumtributeswelcome", "#deepthroatcock",
    "#deepthroatslut", "#dickclit", "#dicknipples", "#dildoass", "#dildoboy", "#dildocollection", "#dildocontrol", "#dildodirty",
    "#dildoezelk", "#dildofag", "#dildofuck", "#dildofucking", "#dildogagging", "#dildoinass", "#dildolecken", "#dildomachine",
    "#dildoorvibrator", "#dildoplay", "#dildoride", "#dildoriding", "#dildosex", "#dildoslut", "#dildospiel",
    "#dildosucking", "#dildosuckingdildoblowjob", "#dildotour", "#dildovibrator", "#dildovideo", "#eroticliterature", "#fanslynsfw", "#fanslyporn",
    "#fanslyslut", "#findomme", "#fuckmilf", "#fuckslut", "#fucktographer", "#gay_yiff", "#gayblowjob",
    "#gayblowjobs", "#gaybukkake", "#gaycreampie", "#gaycumshot", "#gaycumslut", "#gaycumtribute", "#gaydeepthroat", "#gaydildo",
    "#gayfacialejaculation", "#gayfansly", "#gaygangbang", "#gaygettingdildoed", "#gayhairyfucks", "#gayhandjob", "#gayiff", "#gaymasturbate",
    "#gaymasturbating", "#gaymasturbation", "#gaymenfuck", "#gaynipple", "#gaynippleplay", "#gaynipplepumping", "#gaynipples", "#gayonlyfans",
    "#gayorgasm", "#gaypenis", "#gaypornstar", "#gaypornstarhopeful", "#gaypornstars", "#gayrimjob", "#gayrule34", "#gaysextoy",
    "#gaysextoys", "#gaysmallpenishumiliation", "#gaysquirt", "#gaythroatfucking", "#gayyiff", "#goonermasturbator", "#hentaicumtribute", "#hornyasfuck",
    "#hotwifebrasil", "#hugefuckingcock", "#invertednipplefetish", "#iwanttofuckherhentai", "#kinkymasturbate", "#matureshemalemasturbation", "#milfcreampie", "#nipplefetish",
    "#nipplesat1020", "#nipplesthesizeofbollocks", "#nipplestickers", "#nipplestimulation", "#nipplestorture", "#nipplestretching", "#nipplesuckers", "#nipplesucking",
    "#nipplesuction", "#nsfwdoujin", "#nsfwonlyfans", "#nsfwrule34", "#onlyfans18",
    "#onlyfansalternative", "#onlyfansamateur", "#onlyfansbabe", "#onlyfansbabes", "#onlyfansbbwbabe",
    "#onlyfansbeach", "#onlyfansblonde", "#onlyfansblondes", "#onlyfansbr", "#onlyfansbrasil", "#onlyfanscommunity",
    "#onlyfanscreator", "#onlyfanscreators", "#onlyfansdeal", "#onlyfansespa", "#onlyfansexclusive",
    "#onlyfansgay", "#onlyfansgirls", "#onlyfansgoth", "#onlyfansgwiazdy", "#onlyfansireland", "#onlyfanslink",
    "#onlyfansmale", "#onlyfansmilf", "#onlyfansmodel", "#onlyfansmom", "#onlyfansmoms", "#onlyfansnatural",
    "#onlyfanso", "#onlyfansoutdoors", "#onlyfanspics", "#onlyfanspromo", "#onlyfanspromote", "#onlyfanspromotion", "#onlyfansraw", "#onlyfansreal",
    "#onlyfanssale", "#onlyfansstars", "#onlyfanst", "#onlyfanstiktok", "#onlyfanstips", "#onlyfansusa",
    "#onlyfansvideo", "#onlyfanswhite", "#onlyfansx", "#orgasmatron", "#orgasmcompilation", "#orgasmconfession", "#orgasmcontractions",
    "#orgasmcontrol", "#orgasmdenial", "#orgasmdenied", "#orgasme", "#orgasmfree", "#orgasmic", "#orgasming", "#orgasmo",
    "#orgasmotron", "#orgasmsforothers", "#penisaboutit", "#penisarrhythmia", "#penisart", "#penisbate", "#penisbonding", "#peniscage",
    "#penischeck", "#peniseducation", "#penisejaculation", "#penisenlargement", "#penisfunfacts", "#penisgate", "#penisglans",
    "#penisgrande", "#penisgrowth", "#penishead", "#penishealth", "#penisjob", "#penisk", "#penislove",
    "#penislover", "#penismarriage", "#penismasturbation", "#penismasturbator", "#penispenispenis",
    "#penisphotography", "#penispic", "#penisplay", "#penispleasure", "#penisplug", "#penispottery", "#penispower",
    "#penispride", "#penispump", "#penispumper", "#penispumping", "#penisqc", "#penisquebec", "#penisquebecois", "#penisrock",
    "#penisscent", "#penissex", "#penisshape", "#penissize", "#penissleeve", "#penissnatcher", "#penistaboo", "#penistattoo",
    "#penistovagina", "#penistower", "#penistscoretest", "#penisvergleich", "#penisvsbrain", "#penisworship", "#pornoamatoriale", "#pornoban",
    "#pornobr", "#pornocasero", "#pornoenzo", "#pornoestrella", "#pornogay", "#pornogirl", "#pornogra",
    "#pornograf", "#pornografiaesesso", "#pornografiainfantil", "#pornografic", "#pornografie", "#pornograhised", "#pornographic", "#pornographicart",
    "#pornographicfiction", "#pornographie", "#pornographypresident", "#pornogrophy", "#pornogrpahy", "#pornonatvaberta",
    "#pornopalace", "#pornos", "#pornosexual", "#pornounpalace", "#pornovideo",
    "#pornovideos", "#pornstarbambilaflore", "#pornstarcock", "#pornstardeepfake", "#pornstarexperience", "#pornstarfeet", "#pornstarfilipino", "#pornstarmartini",
    "#pornstars", "#pornstarwife", "#pussycreampie", "#pussyfuck", "#pussyfucking", "#pussymasturbation", "#pussyorgasm", "#pussysquirt",
    "#pussysquirting", "#rule34art", "#rule34artist", "#rule34at34", "#rule34disney", "#rule34fanart", "#rule34fortnite", "#rule34furry",
    "#rule34gay", "#rule34overwatch", "#rule34xxx", "#sexiestpornstars", "#sextoydeals", "#sextoyfactory", "#sextoyman",
    "#sextoypig", "#sextoyreviews", "#sextoysaturday", "#sextoytour", "#sexysquirt",
    "#sissycumslut", "#slutsofonlyfans", "#sluttypornstar", "#squirtmilf", "#squirtporn", "#teasingcumslut", "#thong", "#titfuck",
    "#titfuckdream", "#titfucktuesdai", "#titsuckingnipplefetish", "#tittyfucking", "#tittyfucktuesday", "#topless", "#tscumslut", "#vaginacloseup",
    "#vaginadentata", "#vaginal", "#vaginalcanal", "#vaginalfingering", "#vaginalfisting", "#vaginalfootjob", "#vaginalfootplay",
    "#vaginalintercourse", "#vaginalpenetration", "#vaginalpentration", "#vaginalplay", "#vaginals", "#vaginalsex", "#vaginanoise", "#vibratorclitorgasm",
    "#vibratortease", "#yiffnsfw", "#yiffporn",
];

/// Leading `#` stripped from [`NSFW_TAGS`] for `appview_post_tags` lookups —
/// the tag index stores lowercase hashtags without the `#` prefix.
const NSFW_TAG_STRIP: usize = 1;

/// Hashtag token: `#` followed by word characters (Unicode-aware `\w`).
static HASHTAG_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"#\w+").expect("valid hashtag regex"));

/// NSFW match for a single hashtag token (text form `#tag` or index form
/// `tag`, any casing). Owner rule 2026-12-14: NSFW evidence is **whole-name
/// only** — the token matches when it equals the name of a [`NSFW_TAGS`]
/// entry (leading `#` stripped, case-insensitive). A tag that merely *contains*
/// a listed name is never evidence: `#titans` is not `#tit`, `#cumulative` is
/// not `#cum`, `#skink` is not `#kink`. There is no prefix or suffix rule;
/// the enumerated common tags the old prefix/suffix rules covered are
/// explicit entries (see the [`NSFW_TAGS`] notes) — unbounded compound
/// coverage is not exhaustive (the 2026-12-14 lost-tag restoration
/// enumerates 238 more), and ambiguous/identity tags are deliberately not
/// listed (owner call).
///
/// Adult-site name hashtags (`#xcams`) come from the same domain list as the
/// link check, matched whole-name the same way.
///
/// Both the post-text gate and the `appview_post_tags` index lookup use this
/// one predicate, so the two paths can't drift apart again.
pub fn is_nsfw_tag(tag: &str) -> bool {
    let lower = tag.to_lowercase();
    let token = lower.trim_start_matches('#');
    if token.is_empty() {
        return false;
    }
    // Adult-site name hashtags (`#xcams`) come from the same domain list
    // as the link check, so the tag index and the text gate share it.
    if adult_site_hashtag(token) {
        return true;
    }
    NSFW_TAGS.iter().any(|nst| token == &nst[NSFW_TAG_STRIP..])
}

/// True when `text` contains any hashtag token that [`is_nsfw_tag`] flags.
pub fn text_has_nsfw_hashtag(text: &str) -> bool {
    lower_has_nsfw_hashtag(&text.to_lowercase())
}

fn lower_has_nsfw_hashtag(lower: &str) -> bool {
    HASHTAG_RE.find_iter(lower).any(|m| is_nsfw_tag(m.as_str()))
}

/// Adult sites: a link to any of these registered domains, or a hashtag
/// naming one (`#xcams`), is NSFW evidence (owner rule, 2026-12-13: "links
/// to adult websites, and hashtags naming them, should be blocked").
///
/// Every entry must be a registered domain shown to appear in stored posts.
/// The test-DB survey of 2026-12-13 (link hosts in stored posts, count >= 30,
/// name unambiguously adult) is the source of the list; the count is the
/// number of stored posts linking it. To extend it, survey first, then add:
/// a guess blocks clean posts under Exclude. Keep the list to registered
/// domains only (no `www.`), lower-case, with a unique first label.
pub const ADULT_SITE_DOMAINS: &[&str] = &[
    "chaturbate.com",      // 1729
    "ftmporn.top",         // 1497
    "bigtits.top",         // 1474
    "manporn.top",         // 1454
    "rawporn.top",         // 1438
    "bigporn.top",         // 1416
    "malefeetporn.com",    // 1368
    "roughporn.top",       // 1316
    "sheporn.top",         // 911
    "adultvideo.info",     // 878 stored posts mention it, text or embeds (test DB 2026-12-13)
    "onlyfans.com",        // 442
    "gayporno.top",        // 373
    "slutty.city",         // 310 via cdn.slutty.city
    "pornanime.club",      // 273
    "girldick.gay",        // 158
    "gaysex.cloud",        // 104
    "xporn.red",           // 94
    "e-hentai.org",        // 87
    "hookupers.fun",       // 70
    "easyporn.top",        // 68
    "gayporntube.com",     // 68
    "momporns.top",        // 68
    "pornohub.top",        // 64
    "pornotoy.top",        // 61
    "pornosilo.top",       // 60
    "fansly.com",          // 59
    "sexclips.top",        // 58
    "eroticartxx.com",     // 57
    "mporno.top",          // 55
    "allpornotube.top",    // 49
    "pornodick.top",       // 48
    "free-hentai.com",     // 47
    "amateurpornos.top",   // 41
    "alfaporno.top",       // 41
    "3dporndude.com",      // 39
    "girlcock.club",       // 38 via media.girlcock.club
    "pornokoks.top",       // 30
    "realpornblogger.com", // 30
    "xcams.com",           // 4 (owner's example: "Dew Model Alert" promos)
];

/// Fediverse instances whose domain name contains an adult word (owner rule,
/// 2026-12-13: "include any fediverse instance whose domain name contains
/// 'nsfw' or a related adult word"). Surveyed like [`ADULT_SITE_DOMAINS`]
/// (test DB, stored posts linking the instance) and matched the same way by
/// [`host_is_adult_site`]: exact registered domain or a subdomain of it.
///
/// A hashtag names an instance by the label that carries the adult word
/// ([`ADULT_INSTANCE_LABELS`]): `#fedinsfw`, `#kinky`, `#porn`.
/// The other labels are not hashtags (`mastodon.baucum.me` does not make
/// `#mastodon` NSFW).
///
/// Owner rule 2026-12-14: the domain name must carry the adult word whole —
/// a name that merely contains one is not NSFW evidence. `mastodon.baucum.me`
/// ("cum" inside "baucum") was removed: the instance is not NSFW.
///
/// `the.bisexuals.town` (4 stored links) was removed 2026-12-13: "sex" inside
/// "bisexuals" is not an adult name, and including it made `#bisexuals` NSFW
/// evidence on an LGBTQ+ instance.
pub const ADULT_FEDIVERSE_INSTANCES: &[&str] = &[
    "fedinsfw.app",                  // 59 (+8 via media.fedinsfw.app); "nsfw"
    "kinky.social",                  // 17; "kinky" (owner-named; no nodeinfo)
    "nsfw.social",                   // 1; "nsfw"
    "lemmy.porn",                    // 3; "porn"
    "social.fetish.click",           // 263; "fetish"
    "social.illegalpornography.com", // 5; "porn"
    "social.teb.sex.pl",             // 23; "sex"
];

/// Labels that name a fediverse instance in a hashtag. A label counts only
/// when it **is** one of these tokens — whole label, never a substring — so an
/// adult word buried inside an ordinary word never counts: `bisexuals` holds
/// "sex" but is not an adult name, so `#bisexuals` and a link to
/// `the.bisexuals.town` stay clean.
///
/// The first six are the adult words themselves (`#kinky`, `#nsfw`, `#porn`).
/// The rest are coined instance names whose adult word is fused rather than
/// standing alone — `fedinsfw` (fedi + nsfw), `illegalpornography` — listed
/// explicitly so whole-word matching does not lose their hashtags. A generic
/// software label that happens to hold an adult word (`mastodon`) is not a
/// hashtag for the instance either. Owner rule 2026-12-14: a name merely
/// containing an adult word is not evidence — `baucum` ("cum" inside "baucum")
/// was removed with `mastodon.baucum.me`.
static ADULT_INSTANCE_LABELS: &[&str] = &[
    "nsfw",
    "kinky",
    "cum",
    "porn",
    "fetish",
    "sex",
    "fedinsfw",
    "illegalpornography",
];

/// Instance labels that name software, not the instance: never a hashtag.
static GENERIC_INSTANCE_LABELS: &[&str] = &[
    "mastodon", "misskey", "pleroma", "calckey", "sharkey", "lemmy", "piefed",
];

/// Registered-domain match: `host` is the listed domain itself or one of
/// its subdomains. A lookalike never matches — `notxcams.com` does not end
/// in `.xcams.com`, and `xcams.example.com` / `xcams.com.evil.net` are not
/// `xcams.com` nor a subdomain of it.
pub fn host_is_adult_site(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    ADULT_SITE_DOMAINS
        .iter()
        .chain(ADULT_FEDIVERSE_INSTANCES)
        .any(|d| host == *d || host.strip_suffix(d).is_some_and(|rest| rest.ends_with('.')))
}

/// `link` is a URL (with or without a scheme, bare `www.xcams.com/x`
/// included) whose host is an adult site. Any path matches.
pub fn link_is_adult_site(link: &str) -> bool {
    let trimmed = link.trim_end_matches([',', '.', ';', ':', '!', '?', ')', ']', '}', '\'', '"']);
    if trimmed.is_empty() {
        return false;
    }
    let candidate = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("http://{trimmed}")
    };
    url::Url::parse(&candidate)
        .ok()
        .and_then(|u| u.host_str().map(host_is_adult_site))
        .unwrap_or(false)
}

/// Domain-shaped token in free text: `https://host/path`, `www.host/path`
/// or a bare `host/path`. Only hosts on [`ADULT_SITE_DOMAINS`] ever count,
/// so an innocent token (`www.patreon.com/x`, `e.g.`) is harmless.
static LINK_TOKEN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)\b(?:[a-z0-9](?:[a-z0-9-]*[a-z0-9])?\.)+[a-z]{2,}(?::[0-9]+)?(?:/[^\s<>"'\]]*)?"#,
    )
    .expect("valid link token regex")
});

/// True when `text` carries a link to an adult site (owner rule: the link
/// is evidence even when the post has no adult hashtag and no label).
pub fn text_has_adult_link(text: &str) -> bool {
    lower_has_adult_link(&text.to_lowercase())
}

fn lower_has_adult_link(lower: &str) -> bool {
    // Fast reject: a listed domain must appear verbatim somewhere.
    if !ADULT_SITE_DOMAINS
        .iter()
        .chain(ADULT_FEDIVERSE_INSTANCES)
        .any(|d| lower.contains(d))
    {
        return false;
    }
    LINK_TOKEN_RE
        .find_iter(lower)
        .any(|m| link_is_adult_site(m.as_str()))
}

/// True when the stored embed JSON of a raw row (any shape) carries an
/// adult-site link — a link card `url`/`uri`, or a bare domain in a
/// title/description/alt. Raw-row surfaces that never build a
/// [`FeedPost`] (XRPC, quoted-post passthrough) use this; [`FeedPost`]
/// surfaces go through [`post_has_adult_link`].
pub fn embeds_json_have_adult_link(embeds: Option<&serde_json::Value>) -> bool {
    fn walk(v: &serde_json::Value) -> bool {
        match v {
            serde_json::Value::String(s) => text_has_adult_link(s),
            serde_json::Value::Array(a) => a.iter().any(walk),
            serde_json::Value::Object(m) => m.values().any(walk),
            _ => false,
        }
    }
    embeds.is_some_and(walk)
}

/// True when `post` links to an adult site: a bare URL in its text, or an
/// embed (link card or media) whose URL is on the list.
pub fn post_has_adult_link(post: &FeedPost) -> bool {
    text_has_adult_link(&post.content) || post.embeds.iter().any(|e| link_is_adult_site(&e.url))
}

/// True when `tag` (text form `#xcams` or index form `xcams`) is the name of
/// an adult site on [`ADULT_SITE_DOMAINS`] — the domain's first label — or
/// of an instance on [`ADULT_FEDIVERSE_INSTANCES`] — the label carrying the
/// adult word.
pub fn adult_site_hashtag(tag: &str) -> bool {
    let token = tag.trim_start_matches('#').to_lowercase();
    if ADULT_SITE_DOMAINS
        .iter()
        .any(|d| d.split('.').next() == Some(token.as_str()))
    {
        return true;
    }
    ADULT_FEDIVERSE_INSTANCES.iter().any(|d| {
        d.split('.')
            .any(|label| label == token && instance_label_is_adult(label))
    })
}

/// The label of a fediverse instance that names it in a hashtag: the whole
/// label is an adult token ([`ADULT_INSTANCE_LABELS`]) and not a generic
/// software label. Substring matching is deliberately absent: it made
/// `#bisexuals` NSFW through "sex" inside "bisexuals".
fn instance_label_is_adult(label: &str) -> bool {
    ADULT_INSTANCE_LABELS.contains(&label) && !GENERIC_INSTANCE_LABELS.contains(&label)
}

pub struct FeedFilters {
    pub muted_dids: HashSet<String>,
    pub muted_handles: HashSet<String>,
}

impl FeedFilters {
    /// Build filters from the authenticated user's mute list.
    pub async fn from_user(
        db: &sqlx::PgPool,
        headers: &HeaderMap,
        secret: &str,
    ) -> Result<Self, crate::error::AppError> {
        let mut muted_dids = HashSet::new();
        let mut muted_handles = HashSet::new();

        if let Ok(user_id) = extract_user_id(headers, secret) {
            // Load muted DIDs
            let dids: Vec<String> = sqlx::query_scalar(
                "SELECT muted_did FROM muted_accounts WHERE user_id = $1 AND muted_did IS NOT NULL",
            )
            .bind(user_id)
            .fetch_all(db)
            .await
            .unwrap_or_default();
            muted_dids.extend(dids);

            // Load muted handles
            let handles: Vec<String> =
                sqlx::query_scalar("SELECT muted_handle FROM muted_accounts WHERE user_id = $1 AND muted_handle IS NOT NULL")
                    .bind(user_id)
                    .fetch_all(db)
                    .await
                    .unwrap_or_default();
            muted_handles.extend(handles.into_iter().map(|h| h.to_lowercase()));
        }

        Ok(FeedFilters {
            muted_dids,
            muted_handles,
        })
    }

    /// Check if a post should be NSFW-filtered (labels + text hashtags).
    pub fn is_nsfw(text: &Option<String>, labels: &Option<serde_json::Value>) -> bool {
        // Check labels JSON array: ["nsfw", "porn", ...]
        if let Some(lbl) = labels {
            if let Some(arr) = lbl.as_array() {
                if arr
                    .iter()
                    .filter_map(|v| v.as_str())
                    .any(|l| NSFW_LABELS.contains(&l))
                {
                    return true;
                }
            }
        }
        // Check text for NSFW hashtag tokens (see `is_nsfw_tag` edge rule)
        if let Some(t) = text {
            if text_has_nsfw_hashtag(t) {
                return true;
            }
        }
        false
    }

    /// Apply ALL filters uniformly to a post.
    /// Returns false if the post should be filtered out.
    pub fn should_keep(&self, post: &FeedPost) -> bool {
        // 1. NULL handles — skip, don't show @unknown
        let handle_clean = post.author.handle.trim_start_matches('@').to_lowercase();
        if handle_clean.is_empty() || handle_clean == "unknown" {
            return false;
        }

        // 2. Muted accounts (by DID)
        if let Some(ref ext_id) = post.author_external_id {
            if self.muted_dids.contains(ext_id) {
                return false;
            }
        }

        // 3. Muted accounts (by handle)
        if self.muted_handles.contains(&handle_clean) {
            return false;
        }
        // Also check raw muted_dids against handle (the old code stored handles in muted_dids)
        if self
            .muted_dids
            .iter()
            .any(|m| m.to_lowercase() == handle_clean)
        {
            return false;
        }

        // 4. Future-dated posts
        if !post.created_at.is_empty() {
            if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&post.created_at) {
                if dt.with_timezone(&chrono::Utc) > chrono::Utc::now() {
                    return false;
                }
            }
        }

        true
    }
}

/// Burst ceiling for [`apply_burst_gate`]: more than this many posts from one
/// author inside the trailing window marks the author as bursting.
const BURST_LIMIT: i64 = 10;

/// Discovery burst gate: drop posts whose author indexed more than
/// [`BURST_LIMIT`] posts inside the trailing 2 minutes.
///
/// Counted from `appview_posts.indexed_at` (ingestion time), not
/// `created_at`, so a spammer cannot dodge the gate by backdating posts.
/// Applied only on the discovery surfaces (`discover_feed`,
/// `interest_feed`); the combined feed keeps its curated scope ungated.
pub async fn apply_burst_gate(db: &sqlx::PgPool, posts: &mut Vec<FeedPost>) {
    let hot: Vec<String> = match sqlx::query_scalar(
        "SELECT author_did FROM appview_posts
         WHERE indexed_at > now() - interval '2 minutes'
         GROUP BY author_did
         HAVING count(*) > $1",
    )
    .bind(BURST_LIMIT)
    .fetch_all(db)
    .await
    {
        Ok(dids) => dids,
        Err(e) => {
            // Never fail the feed over the gate; serve ungated on DB error.
            tracing::warn!("[FEED] burst gate query failed: {}", e);
            return;
        }
    };
    if hot.is_empty() {
        return;
    }
    let hot: HashSet<String> = hot.into_iter().collect();
    posts.retain(|p| {
        !p.author_external_id
            .as_ref()
            .is_some_and(|did| hot.contains(did))
    });
}

/// Extract user ID from Authorization header.
fn extract_user_id(headers: &HeaderMap, secret: &str) -> Result<Uuid, crate::error::AppError> {
    let auth_header = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| {
            crate::error::AppError::Auth("Missing or invalid Authorization header".into())
        })?;

    let claims = auth::validate_token(auth_header, secret)?;
    Uuid::parse_str(&claims.sub)
        .map_err(|_| crate::error::AppError::Auth("Invalid user ID in token".into()))
}

/// Get the user's interest tags for popular feed filtering.
/// Returns lowercased hashtags and search terms.
pub async fn get_interest_tags(
    db: &sqlx::PgPool,
    headers: &HeaderMap,
    secret: &str,
) -> Vec<String> {
    // Subscription rows are the truth: interests expand into hashtag
    // subscriptions at bootstrap time. The old path resolved user.interests
    // through a hand-maintained side map — the "picked interests get ignored"
    // bug.
    let mut tags = Vec::new();
    if let Ok(user_id) = extract_user_id(headers, secret) {
        if let Ok(rows) = crate::db::subscriptions::SubscriptionRow::find_by_user(db, user_id).await
        {
            for row in rows
                .iter()
                .filter(|r| r.enabled && r.category == "hashtags")
            {
                let tag = row
                    .source_id
                    .trim_start_matches("mastodon:")
                    .trim_start_matches('#')
                    .to_lowercase();
                if !tag.is_empty() && !tags.contains(&tag) {
                    tags.push(tag);
                }
            }
        }
    }
    tags
}

/// NSFW policy — three-state (`users.nsfw_pref`), always marking suspect
/// content first:
///
/// - `Exclude` (default): hide NSFW entirely (post-marking retain).
/// - `Blur`: keep NSFW items and leave them marked (`nsfw = true`) so the
///   frontend renders its blur + click-to-reveal layer.
/// - `Show`: treat NSFW as clean — clear the flag so nothing is blurred or
///   hidden.
pub fn apply_nsfw_policy(posts: &mut Vec<FeedPost>, pref: NsfwPref) {
    // Owner rule: Amazon product-link-only spam is viewer-independent, so it
    // is excluded unconditionally here — the uniform pipeline chokepoint —
    // and can never survive an interest match on any NSFW-gated surface.
    posts.retain(|p| !is_amazon_spam(p));
    for p in posts.iter_mut() {
        if !p.nsfw && (is_nsfw_content(&p.content, &p.labels) || post_has_adult_link(p)) {
            p.nsfw = true;
        }
    }
    match pref {
        NsfwPref::Exclude => posts.retain(|p| !p.nsfw),
        NsfwPref::Blur => { /* keep marked items for the blur + reveal layer */ }
        NsfwPref::Show => {
            for p in posts.iter_mut() {
                p.nsfw = false;
            }
        }
    }
}

/// NSFW policy for post-returning handler surfaces, with tag-index coverage.
///
/// Text/label detection alone misses posts whose NSFW hashtag lives only in
/// `tags[]` (Mastodon/Lemmy AP ingest) — those tags never appear in
/// `content`, so they sail through [`is_nsfw_content`] and the labels-only
/// SQL pre-filter. This wrapper marks such posts from `appview_post_tags`
/// before folding in [`apply_nsfw_policy`], keeping Exclude/Blur/Show
/// uniform across every surface.
///
/// A tag-index DB error degrades to text/label detection only (fail-open to
/// the pre-existing behavior; never fail-closed on a whole feed page).
pub async fn apply_nsfw_policy_indexed(
    db: &crate::db::DbPool,
    posts: &mut Vec<FeedPost>,
    pref: NsfwPref,
) {
    if posts.is_empty() {
        return;
    }
    mark_nsfw_from_tag_index_posts(db, posts).await;
    apply_nsfw_policy(posts, pref);
}

/// True when the *query itself* is NSFW evidence.
///
/// Live search surfaces hand the user's query straight to Bluesky, and the
/// results include posts whose only NSFW marker is the query that found them:
/// link-only spam (`content: ""`, no embed alt text, no hashtag in text, no
/// tag-index row) returned for `?tag=milf`. Nothing inside such a post flags
/// it, so Exclude kept it - the link-only leak.
///
/// Owner rule: a post returned *through* an NSFW hashtag query is treated
/// exactly like a post that carries that hashtag in its text. Both forms use
/// the one [`is_nsfw_tag`] predicate, so whole-name matching applies to
/// queries too (`?tag=titanic` is not `tit` evidence): an Exclude viewer
/// browsing such a tag gets that tag's page. That is consistent - a post
/// *tagged* `#titanic` is already clean under [`text_has_nsfw_hashtag`].
///
/// Free-text queries count only their `#`-prefixed tokens (`cats #nsfw`), so
/// a multi-word phrase that happens to end in a stem ("my cat porn") stays
/// unflagged. The bare-token form is for `/api/feed/hashtag?tag=X`, which
/// passes the tag without its `#`.
pub fn query_has_nsfw_evidence(query: &str) -> bool {
    let lower = query.trim().to_lowercase();
    if lower.is_empty() {
        return false;
    }
    if HASHTAG_RE
        .find_iter(&lower)
        .any(|m| is_nsfw_tag(m.as_str()))
    {
        return true;
    }
    !lower.chars().any(char::is_whitespace) && is_nsfw_tag(&lower)
}

/// Mark every post NSFW because the query that returned it is NSFW evidence
/// (see [`query_has_nsfw_evidence`]). Returns whether it marked anything, for
/// the caller's log line.
pub fn mark_query_nsfw_evidence(posts: &mut [FeedPost], query: &str) -> bool {
    if !query_has_nsfw_evidence(query) {
        return false;
    }
    for p in posts.iter_mut() {
        p.nsfw = true;
    }
    !posts.is_empty()
}

/// NSFW policy for query-driven search surfaces (`/api/feed/hashtag`,
/// `/api/feed/search`): query evidence first, then the uniform
/// [`apply_nsfw_policy_indexed`] fold, so Exclude/Blur/Show behave exactly as
/// on every other post surface instead of the query evidence being
/// special-cased per handler.
pub async fn apply_query_nsfw_policy(
    db: &crate::db::DbPool,
    posts: &mut Vec<FeedPost>,
    pref: NsfwPref,
    query: &str,
) {
    if !posts.is_empty() && mark_query_nsfw_evidence(posts, query) {
        tracing::debug!(query, "nsfw: marked posts from query evidence");
    }
    apply_nsfw_policy_indexed(db, posts, pref).await;
}

/// NSFW policy for comment surfaces: Exclude drops, Blur keeps + marks,
/// Show clears. No Amazon fold (link spam is a post-level rule). Uses text
/// detection plus the `appview_post_tags` tag index keyed on each comment's
/// own URI (`CommentItem` has no parent-post field).
pub async fn apply_comment_nsfw_policy(
    db: &crate::db::DbPool,
    comments: &mut Vec<CommentItem>,
    pref: NsfwPref,
) {
    if comments.is_empty() {
        return;
    }
    mark_nsfw_from_tag_index_comments(db, comments).await;
    for c in comments.iter_mut() {
        if !c.nsfw {
            c.nsfw = is_nsfw_content(&c.content, &[]);
        }
    }
    match pref {
        NsfwPref::Exclude => comments.retain(|c| !c.nsfw),
        NsfwPref::Blur => { /* keep marked items for the blur + reveal layer */ }
        NsfwPref::Show => {
            for c in comments.iter_mut() {
                c.nsfw = false;
            }
        }
    }
}

/// One shared `appview_post_tags` lookup: the subset of `uris` carrying an
/// NSFW hashtag (stored lowercase, without `#`). Returns the empty set when
/// `uris` is empty or the lookup fails (fail-open to text/label detection —
/// never fail-closed on a whole surface).
pub(crate) async fn nsfw_tag_index_uris(
    db: &crate::db::DbPool,
    uris: &[&str],
) -> std::collections::HashSet<String> {
    if uris.is_empty() {
        return std::collections::HashSet::new();
    }
    // Fetch every tag row for the candidate URIs and apply the same
    // `is_nsfw_tag` predicate the text gate uses — whole-name equality
    // (owner rule 2026-12-14), one shared rule so the two paths can't
    // drift. Row volume stays bounded by the tags of one feed/comment batch.
    match sqlx::query_as::<_, (String, String)>(
        "SELECT uri, tag FROM appview_post_tags WHERE uri = ANY($1)",
    )
    .bind(uris)
    .fetch_all(db)
    .await
    {
        Ok(rows) => rows
            .into_iter()
            .filter(|(_, tag)| is_nsfw_tag(tag))
            .map(|(uri, _)| uri)
            .collect(),
        Err(e) => {
            tracing::warn!(error = %e, "nsfw tag-index lookup failed; text check only");
            std::collections::HashSet::new()
        }
    }
}

/// Mark `p.nsfw` from the tag index for posts text/labels detection missed.
async fn mark_nsfw_from_tag_index_posts(db: &crate::db::DbPool, posts: &mut [FeedPost]) {
    let uris: Vec<&str> = posts
        .iter()
        .filter(|p| !p.nsfw)
        .map(|p| p.id.as_str())
        .collect();
    if uris.is_empty() {
        return;
    }
    let matched = nsfw_tag_index_uris(db, &uris).await;
    if matched.is_empty() {
        return;
    }
    for p in posts.iter_mut() {
        if matched.contains(&p.id) {
            p.nsfw = true;
        }
    }
}

/// Comment-side twin of [`mark_nsfw_from_tag_index_posts`].
async fn mark_nsfw_from_tag_index_comments(db: &crate::db::DbPool, comments: &mut [CommentItem]) {
    let uris: Vec<&str> = comments
        .iter()
        .filter(|c| !c.nsfw)
        .map(|c| c.id.as_str())
        .collect();
    if uris.is_empty() {
        return;
    }
    let matched = nsfw_tag_index_uris(db, &uris).await;
    if matched.is_empty() {
        return;
    }
    for c in comments.iter_mut() {
        if matched.contains(&c.id) {
            c.nsfw = true;
        }
    }
}

/// Network source-mix filter (`users.feed_prefs.source_mix`, request
/// `source_mix=`): "bluesky" keeps only AT-origin items, "mastodon" keeps only
/// AP/fediverse-origin items, absent/"all" keeps everything. The post `source`
/// field is the single network truth (`normalize::source_from_uri`): `"bluesky"`
/// is AT; everything else (`mastodon`, `lemmy`, `pixelfed`, …) is fediverse.
pub fn apply_source_mix(posts: &mut Vec<FeedPost>, mix: Option<&str>) {
    match mix {
        Some("bluesky") => posts.retain(|p| p.source == "bluesky"),
        Some("mastodon") => posts.retain(|p| p.source != "bluesky"),
        // "all" or absent → current behavior (no filtering).
        _ => {}
    }
}

/// Stable client-facing platform bucket keys for the Platforms filter.
pub const PLATFORM_BUCKETS: [&str; 5] = ["bytescape", "bluesky", "mastodon", "lemmy", "pixelfed"];

/// Map a `FeedPost.source` value onto a platform bucket.
///
/// The known multi-network labels map explicitly; every other value — the
/// local/native `bytescape`, `rss`, imported archives (`instagram`,
/// `facebook`, `threads`, `google`), group posts, and any future label — falls
/// back to "bytescape" (local/native), so no post is ever un-bucketable. This
/// is the one authority for the mapping: the frontend never re-derives it.
pub fn platform_bucket(source: &str) -> &'static str {
    match source.trim().to_ascii_lowercase().as_str() {
        "bluesky" | "atproto" | "bsky" => "bluesky",
        "mastodon" | "ap" | "activitypub" | "misskey" | "fediverse" => "mastodon",
        "lemmy" | "piefed" => "lemmy",
        "pixelfed" => "pixelfed",
        _ => "bytescape",
    }
}

/// Parse the `platform=` query parameter. Absent, `all`, or an unrecognised
/// value mean "no filter" — a bad param must never blank the feed.
pub fn parse_platform(raw: Option<&str>) -> Option<&'static str> {
    let value = raw?.trim().to_ascii_lowercase();
    PLATFORM_BUCKETS.iter().copied().find(|b| *b == value)
}

/// Retain only posts whose `source` buckets to the selected platform.
pub fn apply_platform_filter(posts: &mut Vec<FeedPost>, platform: Option<&str>) {
    if let Some(bucket) = parse_platform(platform) {
        posts.retain(|p| platform_bucket(&p.source) == bucket);
    }
}

/// Fold `(source, count)` rows into platform-bucket totals. Every bucket is
/// present, with 0 when it has no posts — the UI shows the honest zero.
pub fn bucket_counts<I>(rows: I) -> BTreeMap<String, i64>
where
    I: IntoIterator<Item = (String, i64)>,
{
    let mut counts: BTreeMap<String, i64> = PLATFORM_BUCKETS
        .iter()
        .map(|b| (b.to_string(), 0))
        .collect();
    for (source, count) in rows {
        *counts
            .entry(platform_bucket(&source).to_string())
            .or_insert(0) += count;
    }
    counts
}

/// SQL for the platform-mix counts over the appview index. `tags_param` binds
/// the interest-tag `text[]` (`$n`) through the tag index; `author_param`
/// binds a single author identifier. The source label CASE comes from
/// [`super::normalize::source_case_sql`], so the aggregate and the per-post
/// label share one rule table.
pub fn platform_counts_sql(
    labels_predicate: &str,
    tags_param: Option<usize>,
    author_param: Option<usize>,
) -> String {
    let mut sql = format!(
        "SELECT {} AS src, COUNT(*)::bigint FROM appview_posts \
         WHERE reply_parent IS NULL AND text IS NOT NULL AND text != '' \
           AND created_at <= now() AND {}",
        super::normalize::source_case_sql("uri"),
        labels_predicate,
    );
    if let Some(i) = tags_param {
        sql.push_str(&format!(
            " AND uri IN (SELECT uri FROM appview_post_tags WHERE tag = ANY(${i}))"
        ));
    }
    if let Some(i) = author_param {
        sql.push_str(&format!(
            " AND (lower(author_handle) = lower(${i}) OR author_did = ${i})"
        ));
    }
    sql.push_str(" GROUP BY 1");
    sql
}

/// Time-window presets for the feed's period filter, in hours.
pub const WINDOW_PRESETS: [(&str, i64); 5] = [
    ("12h", 12),
    ("24h", 24),
    ("48h", 48),
    ("1w", 24 * 7),
    ("1mo", 24 * 30),
];

/// Inclusive time window applied to feed posts before sorting/truncation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeWindow {
    pub start: Option<chrono::DateTime<chrono::Utc>>,
    pub end: Option<chrono::DateTime<chrono::Utc>>,
}

impl TimeWindow {
    pub fn contains(&self, created_at: chrono::DateTime<chrono::Utc>) -> bool {
        self.start.is_none_or(|s| created_at >= s) && self.end.is_none_or(|e| created_at <= e)
    }
}

/// Parse the `window=`/`from=`/`to=` query parameters.
///
/// - preset (`12h`, `24h`, `48h`, `1w`, `1mo`): posts newer than `now - preset`.
/// - `custom`: `from`/`to` are `YYYY-MM-DD` dates; `from` starts that day (UTC)
///   and `to` covers through the end of that day. Either side may be empty for
///   an open-ended range.
/// - absent / `all` / unknown preset: no filter (`None`).
/// - `custom` with neither date, or malformed dates, also means no filter: a
///   partial form is not a reason to blank the feed.
pub fn parse_window(
    preset: Option<&str>,
    from: Option<&str>,
    to: Option<&str>,
    now: chrono::DateTime<chrono::Utc>,
) -> Option<TimeWindow> {
    let preset = preset?.trim().to_ascii_lowercase();
    if preset.is_empty() || preset == "all" {
        return None;
    }
    if preset == "custom" {
        let start = from
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(parse_date_start);
        let end = to
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(parse_date_end);
        if start.is_none() && end.is_none() {
            return None;
        }
        return Some(TimeWindow { start, end });
    }
    let hours = WINDOW_PRESETS
        .iter()
        .find(|(key, _)| *key == preset)
        .map(|(_, hours)| *hours)?;
    Some(TimeWindow {
        start: Some(now - chrono::Duration::hours(hours)),
        end: None,
    })
}

fn parse_date_start(raw: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d")
        .ok()?
        .and_hms_opt(0, 0, 0)
        .map(|t| t.and_utc())
}

fn parse_date_end(raw: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d")
        .ok()?
        .and_hms_opt(23, 59, 59)
        .map(|t| t.and_utc())
}

/// Keep only posts inside the window. Applied BEFORE the sort/truncation stage
/// so the sort sees the filtered pool (a late filter would let high-volume
/// recent posts crowd an old custom range out of the truncated page).
///
/// With a window active, a post whose `created_at` cannot be parsed is dropped:
/// it cannot be proven to be inside the range.
pub fn apply_time_window(posts: &mut Vec<FeedPost>, window: Option<&TimeWindow>) {
    let Some(window) = window else {
        return;
    };
    posts.retain(|p| post_in_window(p, window));
}

/// Pure window membership (see `apply_time_window`): a post whose `created_at`
/// cannot be parsed is OUT - it cannot be proven to be inside the range.
fn post_in_window(p: &FeedPost, window: &TimeWindow) -> bool {
    chrono::DateTime::parse_from_rfc3339(&p.created_at)
        .map(|t| window.contains(t.with_timezone(&chrono::Utc)))
        .unwrap_or(false)
}

/// How many posts survive `apply_time_window` without mutating the pool -
/// the live hashtag fallback's healthy-index gate reads this so a batch of
/// stale rows the window will drop can no longer suppress the top-up
/// (`#tattoos` rendered empty: 5 out-of-window locals masked 81 in-window
/// network posts). `None` counts everything (no window to drop anyone).
pub(crate) fn count_in_window(posts: &[FeedPost], window: Option<&TimeWindow>) -> usize {
    match window {
        Some(w) => posts.iter().filter(|p| post_in_window(p, w)).count(),
        None => posts.len(),
    }
}

/// Combined NSFW check for a fully-built post: moderation/self labels first,
/// then text signals. Labels cover image-only posts that carry no text markers
/// (the gap that put explicit media in feeds).
pub fn is_nsfw_content(text: &str, labels: &[String]) -> bool {
    if labels
        .iter()
        .any(|l| NSFW_LABELS.contains(&l.to_lowercase().as_str()))
    {
        return true;
    }
    let lower = text.to_lowercase();
    lower_has_nsfw_hashtag(&lower) || lower_has_adult_link(&lower)
}

// ---------------------------------------------------------------------------
// Amazon product-link spam (owner rule: "posts that are only an amazon link
// and possibly the text of the description of the product are considered
// spam ... We don't need ads").
//
// Spam iff the post carries >= 1 Amazon product link AND no non-Amazon link
// AND (text left after stripping URLs is empty OR near-identical to the
// listing's title/description). Affiliate tags are irrelevant; hashtags and
// interest matches never exempt. When preview metadata is absent and the
// stripped text is non-empty the post stays visible and is logged for review
// instead of blocked.
// ---------------------------------------------------------------------------

/// Any scheme-ful URL token, plus bare `amazon.…/path` and `amzn.to/…`
/// tokens that federated text sometimes carries without a scheme.
static URL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)\b(?:https?://[^\s<>"']+|www\.[^\s<>"']+|(?:[a-z0-9-]+\.)*amazon\.[a-z]{2,3}(?:\.[a-z]{2})?/[^\s<>"']*|amzn\.to/[^\s<>"']*)"#,
    )
    .expect("valid URL regex")
});

/// Extract URL tokens from free text, trimming common trailing punctuation
/// that is sentence punctuation rather than part of the URL.
fn extract_urls(text: &str) -> Vec<String> {
    URL_RE
        .find_iter(text)
        .map(|m| {
            m.as_str()
                .trim_end_matches([',', '.', ';', ':', '!', '?', ')', ']', '}', '\'', '"'])
                .to_string()
        })
        .collect()
}

/// Amazon product link? Owner rule: product paths (`/dp/`, `/gp/product/`,
/// `/gp/aw/d`) on any `amazon.*` host (all international TLDs, any subdomain),
/// plus any `amzn.to` shortlink.
fn is_amazon_link(raw: &str) -> bool {
    let candidate = if raw.contains("://") {
        raw.to_string()
    } else {
        format!("http://{raw}")
    };
    let Ok(u) = url::Url::parse(&candidate) else {
        return false;
    };
    let Some(host) = u.host_str() else {
        return false;
    };
    let host = host.to_lowercase();
    // Shortlink: any path counts (the redirect resolves to a product page).
    if host == "amzn.to" || host.ends_with(".amzn.to") {
        return true;
    }
    if !host.split('.').any(|seg| seg == "amazon") {
        return false;
    }
    let path = u.path();
    path.contains("/dp/") || path.contains("/gp/product/") || path.contains("/gp/aw/d")
}

/// Post text with URLs replaced and hashtag tokens dropped: this is the text
/// that must be empty or listing-like for the post to count as spam. Hashtags
/// never exempt a post, so `#tag`-only residue is still "empty".
fn visible_text(text: &str) -> String {
    URL_RE
        .replace_all(text, " ")
        .split_whitespace()
        .filter(|w| !w.starts_with('#'))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Normalized for the near-identical check: lowercase, punctuation and
/// whitespace stripped (alphanumeric core only).
fn normalize_for_match(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// Remaining text is "near-identical" to the listing metadata when it is a
/// meaningful (>= 10 normalized chars) substring of the title or description.
fn near_identical(candidate: &str, haystack: &str) -> bool {
    let a = normalize_for_match(candidate);
    let b = normalize_for_match(haystack);
    if a.is_empty() || b.is_empty() {
        return false;
    }
    a.len() >= 10 && b.contains(&a)
}

/// Shared spam decision over an already-scanned post.
///
/// `amazon_count`/`non_amazon` come from both text URLs and link-card embeds;
/// `preview_*` come from the first Amazon link card. Without preview metadata
/// and with non-empty remaining text the post is NOT blocked — logged for
/// review instead (spec).
fn amazon_spam_decision(
    stripped: &str,
    amazon_count: usize,
    non_amazon: bool,
    preview_title: Option<&str>,
    preview_desc: Option<&str>,
) -> bool {
    if amazon_count == 0 || non_amazon {
        return false;
    }
    if stripped.is_empty() {
        return true;
    }
    match (preview_title, preview_desc) {
        (None, None) => {
            tracing::info!(
                "[spam-review] amazon-only candidate without preview metadata; left visible: {}",
                stripped.chars().take(160).collect::<String>()
            );
            false
        }
        (t, d) => {
            t.map(|v| near_identical(stripped, v)).unwrap_or(false)
                || d.map(|v| near_identical(stripped, v)).unwrap_or(false)
        }
    }
}

/// Read path: Amazon product-link spam classifier over a [`FeedPost`].
/// Link cards are the embeds whose `kind` is a link (`normalize` maps AT
/// `embed.external` to `link`); image/video embed URLs are CDN media, not
/// links, and never count.
pub fn is_amazon_spam(p: &FeedPost) -> bool {
    let mut amazon_count = 0usize;
    let mut non_amazon = false;
    for url in extract_urls(&p.content) {
        if is_amazon_link(&url) {
            amazon_count += 1;
        } else {
            non_amazon = true;
        }
    }
    let mut preview_title: Option<String> = None;
    let mut preview_desc: Option<String> = None;
    for e in &p.embeds {
        if e.kind != "link" && e.kind != "external" {
            continue;
        }
        if e.url.is_empty() {
            continue;
        }
        if is_amazon_link(&e.url) {
            amazon_count += 1;
            if preview_title.is_none() && preview_desc.is_none() {
                preview_title = e.title.clone();
                preview_desc = e.description.clone();
            }
        } else {
            non_amazon = true;
        }
    }
    amazon_spam_decision(
        &visible_text(&p.content),
        amazon_count,
        non_amazon,
        preview_title.as_deref(),
        preview_desc.as_deref(),
    )
}

/// Ingest path: same classifier over raw row values before they are written.
/// `embeds` is the ingest JSON array of cards (`{"type":"link"|"external",
/// "url"/"uri", "title", "description"}` or `{"type":"link","url":…}` from
/// AP). Never blocks a post that carries a non-Amazon link.
pub fn is_amazon_spam_raw(text: &str, embeds: Option<&serde_json::Value>) -> bool {
    let mut amazon_count = 0usize;
    let mut non_amazon = false;
    for url in extract_urls(text) {
        if is_amazon_link(&url) {
            amazon_count += 1;
        } else {
            non_amazon = true;
        }
    }
    let mut preview_title: Option<String> = None;
    let mut preview_desc: Option<String> = None;
    if let Some(arr) = embeds.and_then(|v| v.as_array()) {
        for e in arr {
            let ty = e.get("type").and_then(|t| t.as_str()).unwrap_or("");
            if ty != "link" && ty != "external" {
                continue;
            }
            let url = e
                .get("url")
                .or_else(|| e.get("uri"))
                .and_then(|u| u.as_str())
                .unwrap_or("");
            if url.is_empty() {
                continue;
            }
            if is_amazon_link(url) {
                amazon_count += 1;
                if preview_title.is_none() && preview_desc.is_none() {
                    preview_title = e.get("title").and_then(|t| t.as_str()).map(str::to_string);
                    preview_desc = e
                        .get("description")
                        .and_then(|t| t.as_str())
                        .map(str::to_string);
                }
            } else {
                non_amazon = true;
            }
        }
    }
    amazon_spam_decision(
        &visible_text(text),
        amazon_count,
        non_amazon,
        preview_title.as_deref(),
        preview_desc.as_deref(),
    )
}

/// Drop Amazon product-link spam from an assembled feed. Viewer-independent
/// and unconditional — runs after interest/tag assembly, so an interest match
/// can never rescue spam.
pub fn apply_amazon_spam_exclusion(posts: &mut Vec<FeedPost>) {
    posts.retain(|p| !is_amazon_spam(p));
}

/// Deduplicate posts by URI, then by (author + normalized content). Duplicate
/// copies contribute their source provenance to the kept post (feed chips).
/// Parse the `types=` query parameter into canonical filter buckets.
/// Empty/`all` selections mean no filter.
pub fn parse_types(raw: Option<&str>) -> Option<Vec<String>> {
    let v: Vec<String> = raw?
        .split(',')
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty() && s != "all")
        .collect();
    if v.is_empty() {
        None
    } else {
        Some(v)
    }
}

/// Tier-fetch multiplier when a type filter is active: sparse buckets need
/// a wider upstream net to still fill a page after filtering.
pub fn type_boost(raw: Option<&str>) -> i64 {
    if parse_types(raw).is_some() {
        3
    } else {
        1
    }
}

/// Keep only posts matching one of the selected type buckets.
pub fn filter_by_types(posts: &mut Vec<FeedPost>, types: &Option<Vec<String>>) {
    let Some(sel) = types else { return };
    posts.retain(|p| sel.iter().any(|t| bucket_matches(t, &p.content_type)));
}

/// `types=` bucket -> the concrete `content_type` values it covers.
fn bucket_matches(bucket: &str, content_type: &str) -> bool {
    match bucket {
        "text" => content_type == "short",
        "blog" => content_type == "long",
        "image" => content_type == "image",
        "video" => content_type == "video",
        "link" => content_type == "link",
        "event" => content_type == "event",
        "market" => content_type == "market",
        "live" => content_type == "live",
        "audio" => content_type == "audio",
        "poll" => content_type == "poll",
        "list" => content_type == "list",
        "other" => content_type == "other",
        _ => false,
    }
}

pub fn deduplicate(posts: Vec<FeedPost>) -> Vec<FeedPost> {
    use std::collections::HashMap;
    let mut seen_ids: HashMap<String, usize> = HashMap::new();
    let mut seen_content: HashMap<(String, String), usize> = HashMap::new();
    // Secondary cross-protocol key (issue #15): alias -> kept index. The same
    // person mirrors to Bluesky and the fediverse under handles that differ
    // only by protocol suffix (`alice.bsky.social` vs
    // `alice.bsky.social@bridges.todon`), so `author_external_id` (a DID on
    // one side, an actor URL on the other) never matches. Lookups still
    // require an exact text match and a ±2 min `created_at` window before a
    // merge, so distinct authors who post the same words are never merged.
    let mut seen_alias: HashMap<String, (String, usize)> = HashMap::new();
    let mut kept: Vec<FeedPost> = Vec::new();

    for mut p in posts {
        if let Some(&i) = seen_ids.get(&p.id) {
            merge_matched_sources(&mut kept[i], &mut p);
            continue;
        }
        // Content dedup key: (author_external_id + normalized content)
        let author_key = p
            .author_external_id
            .clone()
            .unwrap_or_else(|| p.author.handle.clone());
        let text_key = p.content.to_lowercase();
        let normalized = text_key
            .split_whitespace()
            .filter(|w| !w.starts_with("http"))
            .collect::<Vec<_>>()
            .join(" ");
        // Keep `normalized` owned — it is reused by the alias pass below.
        let key = (author_key, normalized.clone());
        if let Some(&i) = seen_content.get(&key) {
            merge_matched_sources(&mut kept[i], &mut p);
            continue;
        }
        // Cross-protocol pass: any alias of this author matching another
        // kept post with identical normalized text inside the window.
        let aliases = author_aliases(&p.author.handle, p.author_external_id.as_deref());
        let mut merged = false;
        for alias in &aliases {
            if let Some((kept_norm, i)) = seen_alias.get(alias) {
                if *kept_norm == normalized
                    && within_two_minutes(&kept[*i].created_at, &p.created_at)
                {
                    merge_matched_sources(&mut kept[*i], &mut p);
                    merged = true;
                    break;
                }
            }
        }
        if merged {
            continue;
        }
        seen_ids.insert(p.id.clone(), kept.len());
        seen_content.insert(key, kept.len());
        for alias in &aliases {
            seen_alias
                .entry(alias.clone())
                .or_insert((normalized.clone(), kept.len()));
        }
        kept.push(p);
    }
    kept
}

/// Identity aliases for cross-protocol matching (issue #15). Empty when no
/// usable alias exists — a `did:` external id carries no shared identity and
/// a bare single-label handle is too short to correlate safely.
fn author_aliases(handle: &str, external_id: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let h = handle.trim().trim_start_matches('@').to_lowercase();
    if !h.is_empty() && h.contains('.') {
        // Full dotted handle (`alice.bsky.social`) and, for bridge-style
        // `local@domain` handles, the local part (which carries the dot).
        out.push(h.clone());
        if let Some((local, _)) = h.split_once('@') {
            if local.contains('.') {
                out.push(local.to_string());
            }
        }
    }
    if let Some(url) = external_id {
        let u = url.trim().to_lowercase();
        if u.starts_with("http") {
            if let Some(seg) = u.rsplit('/').next() {
                if seg.contains('.') {
                    out.push(seg.to_string());
                }
            }
        }
    }
    // Only dotted aliases bridge protocols — a plain username or a bare
    // `did:` must never merge two people.
    out.retain(|a| a.contains('.') && !a.starts_with("did:"));
    out.sort();
    out.dedup();
    out
}

/// RFC3339 window check for cross-protocol dedup: both timestamps must parse
/// and fall within ±2 minutes. Unparseable timestamps never match (fail
/// closed — a merge must be provable, not assumed).
fn within_two_minutes(a: &str, b: &str) -> bool {
    match (
        chrono::DateTime::parse_from_rfc3339(a),
        chrono::DateTime::parse_from_rfc3339(b),
    ) {
        (Ok(a), Ok(b)) => (a - b).num_seconds().abs() <= 120,
        _ => false,
    }
}

/// Tag posts with the interest tags they contain — without reordering. Used on
/// full-phase batches where a later sort reorders anyway but matching must be
/// reflected as chips. Chip truth is the shared rule ([`crate::tags::chip_claim`]):
/// a `#tag` chip is earned only by the literal hashtag (entire tag), and a bare
/// word match gets a plain `interest` chip (no `#`) — a chip must never claim
/// `#climate` on a post with no `#climate` in it.
pub fn tag_matches(posts: &mut [FeedPost], interest_tags: &[String]) {
    for p in posts.iter_mut() {
        for tag in interest_tags {
            // Shared chip truth (crate::tags) — identical to the events feed.
            if let Some(claim) = crate::tags::chip_claim(&p.content, tag) {
                let kind = match claim {
                    crate::tags::ChipClaim::Hashtag => "hashtag",
                    crate::tags::ChipClaim::Word => "interest",
                };
                // Labels are bare (`cats`); the FE renders `#` for hashtag kind.
                let label = tag.trim_start_matches('#').to_string();
                if !p
                    .matched_sources
                    .iter()
                    .any(|m| m.kind == kind && m.label == label)
                {
                    p.matched_sources.push(super::SourceMatch {
                        label,
                        kind: kind.to_string(),
                        rank: 1,
                    });
                }
            }
        }
        p.matched_sources.sort_by_key(|m| m.rank);
    }
}

fn merge_matched_sources(into: &mut FeedPost, from: &mut FeedPost) {
    for m in from.matched_sources.drain(..) {
        if !into
            .matched_sources
            .iter()
            .any(|x| x.kind == m.kind && x.label == m.label)
        {
            into.matched_sources.push(m);
        }
    }
    into.matched_sources.sort_by_key(|m| m.rank);
    // Counts too: the local index under-counts (incremental counters only
    // see events since indexing), so a stale copy must not clobber an
    // authoritative one during dedup.
    into.likes_count = into.likes_count.max(from.likes_count);
    into.shares_count = into.shares_count.max(from.shares_count);
    into.replies_count = into.replies_count.max(from.replies_count);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::feed::{AuthorInfo, EmbedInfo};

    // --- Cross-protocol dedup (#15) -------------------------------------

    fn mk_post(
        id: &str,
        handle: &str,
        external: Option<&str>,
        content: &str,
        created: &str,
    ) -> FeedPost {
        let mut p = sample_post(content);
        p.id = id.to_string();
        p.author.handle = handle.to_string();
        p.author_external_id = external.map(str::to_string);
        p.created_at = created.to_string();
        p
    }

    #[test]
    fn dedup_merges_same_author_across_protocols_within_window() {
        // Bluesky handle `alice.bsky.social` vs fediverse mirror handle that
        // carries the same dotted local part: aliases intersect, text is the
        // same after normalization, created_at is 1 min apart -> merged.
        let a = mk_post(
            "at://did:plc:a/app.bsky.feed.post/1",
            "@alice.bsky.social",
            Some("did:plc:a"),
            "Same Text Here",
            "2026-11-30T10:00:00Z",
        );
        let b = mk_post(
            "https://example.com/users/alice.bsky.social/updates/1",
            "@alice.bsky.social@bridges.todon",
            Some("https://example.com/users/alice.bsky.social"),
            "same text here",
            "2026-11-30T10:01:00Z",
        );
        assert_eq!(deduplicate(vec![a, b]).len(), 1);
    }

    #[test]
    fn dedup_keeps_cross_protocol_posts_outside_time_window() {
        let a = mk_post(
            "at://did:plc:a/app.bsky.feed.post/1",
            "@alice.bsky.social",
            None,
            "Same Text Here",
            "2026-11-30T10:00:00Z",
        );
        let b = mk_post(
            "https://example.com/users/alice.bsky.social/updates/1",
            "@alice.bsky.social@bridges.todon",
            None,
            "same text here",
            "2026-11-30T10:05:00Z", // > 2 min apart
        );
        assert_eq!(deduplicate(vec![a, b]).len(), 2);
    }

    #[test]
    fn dedup_never_merges_distinct_authors_with_same_text() {
        // No alias intersection (both authors unaliased) -> even identical
        // text inside the window must stay two posts.
        let a = mk_post(
            "at://did:plc:a/app.bsky.feed.post/1",
            "@carol.bsky.social",
            None,
            "Same Text Here",
            "2026-11-30T10:00:00Z",
        );
        let b = mk_post(
            "https://example.com/users/dave.bsky.social/updates/1",
            "@dave.bsky.social",
            None,
            "same text here",
            "2026-11-30T10:01:00Z",
        );
        assert_eq!(deduplicate(vec![a, b]).len(), 2);
    }

    #[test]
    fn dedup_ignores_unparseable_timestamps_conservatively() {
        let a = mk_post(
            "at://did:plc:a/app.bsky.feed.post/1",
            "@alice.bsky.social",
            None,
            "Same Text Here",
            "not-a-timestamp",
        );
        let b = mk_post(
            "https://example.com/users/alice.bsky.social/updates/1",
            "@alice.bsky.social@bridges.todon",
            None,
            "same text here",
            "2026-11-30T10:01:00Z",
        );
        assert_eq!(deduplicate(vec![a, b]).len(), 2);
    }

    /// Issue #81: an explicit cross-post scoring policy. Merged variants
    /// keep ONE row whose counts are the per-count MAX across networks —
    /// the most complete observation wins. Never a sum: summing would
    /// double-count the same audience across the networks it landed on.
    #[test]
    fn dedup_cross_post_counts_take_max_not_sum() {
        let mut a = mk_post(
            "at://did:plc:a/app.bsky.feed.post/1",
            "@alice.bsky.social",
            Some("did:plc:a"),
            "Cross-post text",
            "2026-11-30T10:00:00Z",
        );
        let mut b = mk_post(
            "https://example.com/users/alice.bsky.social/updates/1",
            "@alice.bsky.social@bridges.todon",
            Some("https://example.com/users/alice.bsky.social"),
            "cross-post text",
            "2026-11-30T10:01:00Z",
        );
        // Each network observed a different subset of the engagement.
        a.likes_count = 5;
        a.shares_count = 1;
        a.replies_count = 0;
        b.likes_count = 3;
        b.shares_count = 4;
        b.replies_count = 2;

        let merged = deduplicate(vec![a, b]);
        assert_eq!(merged.len(), 1, "cross-posted variants collapse to one row");
        let m = &merged[0];
        assert_eq!(
            (m.likes_count, m.shares_count, m.replies_count),
            (5, 4, 2),
            "counts merge element-wise max (best observation per count), \
             never summed: sum would double-count one audience"
        );
    }

    #[test]
    fn author_aliases_only_bridges_dotted_identities() {
        // Dotted handle bridges; plain username and did: do not.
        assert_eq!(
            author_aliases("@alice.bsky.social", Some("did:plc:a")),
            vec!["alice.bsky.social".to_string()]
        );
        assert!(author_aliases("@alice", Some("did:plc:a")).is_empty());
        // Bridge-style local@domain handle contributes both full and local.
        assert_eq!(
            author_aliases("@alice.bsky.social@bridges.todon", None),
            vec![
                "alice.bsky.social".to_string(),
                "alice.bsky.social@bridges.todon".to_string()
            ]
        );
        // Actor-URL last segment, only when dotted.
        assert_eq!(
            author_aliases(
                "@alice",
                Some("https://example.com/users/alice.bsky.social")
            ),
            vec!["alice.bsky.social".to_string()]
        );
        assert!(author_aliases("@alice", Some("https://example.com/users/alice")).is_empty());
    }

    #[test]
    fn nsfw_labels_mark_content() {
        let porn = vec!["porn".to_string()];
        assert!(is_nsfw_content("just text", &porn));
        let warn = vec!["!warn".to_string()];
        assert!(is_nsfw_content("just text", &warn));
        let mixed = vec!["cooking".to_string(), "Nudity".to_string()];
        assert!(is_nsfw_content("just text", &mixed));
    }

    #[test]
    fn nsfw_text_hashtags_mark_content() {
        assert!(is_nsfw_content("check this #nsfw drop", &[]));
        assert!(is_nsfw_content("NEW #OnlyFans link in bio", &[]));
    }

    #[test]
    fn clean_content_is_not_marked() {
        assert!(!is_nsfw_content("my cat is adorable #cats", &[]));
        assert!(!is_nsfw_content(
            "the word snafu contains no tag markers",
            &["cooking".to_string()]
        ));
    }

    /// Regression (issue #8, owner 2026-12-09): "Current hashtags making it
    /// into the feed that shouldn't: #daddykink, #footfetish, etc. Anything
    /// with 'kink' or 'fetish' is considered nsfw." The owner rule
    /// 2026-12-14 narrowed matching to whole-name equality, so every
    /// `kink`/`fetish` compound the old suffix rule covered is an explicit
    /// `NSFW_TAGS` entry instead.
    #[test]
    fn compound_hashtags_mark_content() {
        assert!(
            is_nsfw_content("photo dump #daddykink", &[]),
            "suffix compound"
        );
        assert!(
            is_nsfw_content("new #FootFetish drop", &[]),
            "case-insensitive suffix compound"
        );
        assert!(
            is_nsfw_content("cosplay #gayfetish", &[]),
            "fetish compound - explicit entry"
        );
        assert!(
            is_nsfw_content("#fetishes of the deep", &[]),
            "plural fetish tag - explicit entry"
        );
        // Whole-name rule (owner 2026-12-14): no suffix stems - the old rule
        // flagged `skink` (a lizard tag) merely for ending in `kink`.
        assert!(!is_nsfw_tag("skink"), "whole-name rule: no suffix stems");
        // The viewer pref path must see it too, not just is_nsfw_content.
        let mut excluded = vec![sample_post("check #daddykink")];
        apply_nsfw_policy(&mut excluded, NsfwPref::Exclude);
        assert!(
            excluded.is_empty(),
            "exclude drops the compound-hashtag post"
        );
    }

    /// Proven leak (root-cause report §D post 3, 2026-12-12): this exact
    /// post carries NO upstream label (verified via getPosts: labels []),
    /// so the text/tag gate is the only catch. On this base `#striptease`
    /// (from e7536707) already gates it; `#upskirt`/`#spank` widen coverage
    /// to posts carrying only those terms (the deployed binary leaked this
    /// text because its vocabulary lacked all four terms, §E).
    #[test]
    fn proven_unlabeled_leak_post_is_gated() {
        let text = "webcamdreams.com/SexyGirl1____ #SexToys #Striptease #Upskirt #Spanking";
        assert!(
            is_nsfw_content(text, &[]),
            "§D post 3 must be caught by tags alone"
        );
        assert!(text_has_nsfw_hashtag(text));
        assert!(is_nsfw_tag("upskirt"));
        assert!(is_nsfw_tag("spanking"), "#spanking is an explicit entry");
        // The label-less viewer path drops it too, not just raw classification.
        let mut excluded = vec![sample_post(text)];
        apply_nsfw_policy(&mut excluded, NsfwPref::Exclude);
        assert!(excluded.is_empty(), "exclude drops the proven leak post");
    }

    /// Mid-token substrings are never NSFW evidence (owner rule 2026-12-14,
    /// whole-name matching): `#documentary` merely contains `cum`,
    /// `#pansexual` ends with `sexual`, `#sussex` with `sex`, `#scum` with
    /// `cum` — none of them match anything.
    #[test]
    fn mid_token_substrings_stay_clean() {
        assert!(!is_nsfw_content("watching a #documentary today", &[]));
        assert!(!is_nsfw_content("proud #pansexual", &[]));
        assert!(!is_nsfw_content("#sussex and #scum stay clean", &[]));
        assert!(!is_nsfw_tag("documentary"));
        assert!(!is_nsfw_tag("pansexual"));
        // Exact and edge matches still hold in index form (no `#`).
        assert!(is_nsfw_tag("daddykink"));
        assert!(is_nsfw_tag("footfetish"));
        assert!(is_nsfw_tag("nsfw"));
        assert!(is_nsfw_tag("#KINK"));
    }

    /// The SQL pre-filter must cover the whole NSFW label set — the old
    /// hand-copied clause list omitted nudity/graphic-media/adult/!hide.
    #[test]
    fn sql_label_predicate_covers_every_nsfw_label() {
        let predicate = sql_labels_clean("p.labels");
        assert!(predicate.starts_with("(p.labels IS NULL OR NOT ("));
        for label in NSFW_LABELS {
            assert!(
                predicate.contains(&format!("p.labels::text ILIKE '%{label}%'")),
                "predicate missing {label}: {predicate}"
            );
        }
        assert!(!predicate.to_lowercase().contains("ilike '%cooking%'"));
    }

    #[test]
    fn policy_hides_by_default_and_keeps_when_opted_in() {
        let post = sample_post("#nsfw drop");

        // Exclude (default): hidden entirely.
        let mut hidden = vec![post.clone()];
        apply_nsfw_policy(&mut hidden, NsfwPref::Exclude);
        assert!(hidden.is_empty(), "default policy hides NSFW entirely");

        // Blur: kept and marked for the blur + reveal layer.
        let mut blurred = vec![post.clone()];
        apply_nsfw_policy(&mut blurred, NsfwPref::Blur);
        assert_eq!(blurred.len(), 1, "blur keeps the post");
        assert!(blurred[0].nsfw, "blur keeps the post marked");

        // Show: kept and unmarked (treated as clean).
        let mut shown = vec![post];
        apply_nsfw_policy(&mut shown, NsfwPref::Show);
        assert_eq!(shown.len(), 1, "show keeps the post");
        assert!(!shown[0].nsfw, "show unmarks the post");
    }

    /// Regression (owner report): a hashtag-NSFW post with no self-label must
    /// obey the viewer's pref — text detection sees inline hashtags with any
    /// casing, exactly like the inline-text leak the tag-index work covers.
    #[test]
    fn hashtag_ns_fw_post_without_label_follows_pref() {
        let post = sample_post("check this #NSFW drop");

        let mut excluded = vec![post.clone()];
        apply_nsfw_policy(&mut excluded, NsfwPref::Exclude);
        assert!(excluded.is_empty(), "exclude drops the hashtag-NSFW post");

        let mut blurred = vec![post.clone()];
        apply_nsfw_policy(&mut blurred, NsfwPref::Blur);
        assert_eq!(blurred.len(), 1, "blur keeps the post");
        assert!(blurred[0].nsfw, "blur keeps it marked");

        let mut shown = vec![post];
        apply_nsfw_policy(&mut shown, NsfwPref::Show);
        assert_eq!(shown.len(), 1, "show keeps the post");
        assert!(!shown[0].nsfw, "show keeps it unflagged");
    }

    /// Regression (the actual leak): hashtags that live ONLY in the
    /// `appview_post_tags` index (AP `tags[]` ingest — never in post text)
    /// must still be caught by the indexed wrapper. Inserts fixture rows into
    /// the shared test DB (skipped when `DATABASE_URL` is unset); the table
    /// has no FK, so a synthetic URI is safe.
    #[tokio::test]
    async fn tag_index_only_ns_fw_marked_by_indexed_wrapper() {
        let pool = match std::env::var("DATABASE_URL") {
            Ok(url) => sqlx::PgPool::connect(&url).await.expect("db connect"),
            Err(_) => {
                eprintln!("DATABASE_URL unset — skipping tag-index regression test");
                return;
            }
        };
        let uri = format!(
            "at://did:plc:nsfwtest{}/app.bsky.feed.post/tagidx",
            uuid::Uuid::new_v4().simple()
        );
        sqlx::query("INSERT INTO appview_post_tags (tag, uri) VALUES ('nsfw', $1)")
            .bind(&uri)
            .execute(&pool)
            .await
            .expect("fixture insert");

        // Clean text, no labels — only the tag index knows this is NSFW.
        let mut post = sample_post("perfectly innocent text");
        assert!(!is_nsfw_content(&post.content, &post.labels));
        post.id = uri.clone();

        let mut excluded = vec![post.clone()];
        apply_nsfw_policy_indexed(&pool, &mut excluded, NsfwPref::Exclude).await;
        assert!(excluded.is_empty(), "exclude drops index-only NSFW post");

        let mut blurred = vec![post.clone()];
        apply_nsfw_policy_indexed(&pool, &mut blurred, NsfwPref::Blur).await;
        assert_eq!(blurred.len(), 1, "blur keeps the post");
        assert!(blurred[0].nsfw, "blur keeps it marked");

        let mut shown = vec![post];
        apply_nsfw_policy_indexed(&pool, &mut shown, NsfwPref::Show).await;
        assert_eq!(shown.len(), 1, "show keeps the post");
        assert!(!shown[0].nsfw, "show keeps it unflagged");

        sqlx::query("DELETE FROM appview_post_tags WHERE uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await
            .expect("fixture cleanup");
    }

    /// Regression (issue #8): compound stems live in the tag index — at
    /// report time prod held `daddykink` (16 rows) and `footfetish` (43) —
    /// and the old exact `tag = ANY($2)` list missed every one. The index
    /// path now applies the same edge rule as the text path, while a plain
    /// non-NSFW tag (`documentary`) must stay visible under exclude.
    #[tokio::test]
    async fn tag_index_compound_stem_gated_plain_tag_kept() {
        let pool = match std::env::var("DATABASE_URL") {
            Ok(url) => sqlx::PgPool::connect(&url).await.expect("db connect"),
            Err(_) => {
                eprintln!("DATABASE_URL unset — skipping tag-index regression test");
                return;
            }
        };
        let suffix = uuid::Uuid::new_v4().simple().to_string();
        let nsfw_uri = format!("at://did:plc:nsfwtest{suffix}/app.bsky.feed.post/compound");
        let plain_uri = format!("at://did:plc:nsfwtest{suffix}/app.bsky.feed.post/plain");
        sqlx::query(
            "INSERT INTO appview_post_tags (tag, uri) VALUES ('daddykink', $1), ('documentary', $2)",
        )
        .bind(&nsfw_uri)
        .bind(&plain_uri)
        .execute(&pool)
        .await
        .expect("fixture insert");

        let mut nsfw_post = sample_post("perfectly innocent text");
        nsfw_post.id = nsfw_uri.clone();
        let mut plain_post = sample_post("perfectly innocent text");
        plain_post.id = plain_uri.clone();
        let mut posts = vec![nsfw_post, plain_post];

        apply_nsfw_policy_indexed(&pool, &mut posts, NsfwPref::Exclude).await;
        assert_eq!(posts.len(), 1, "compound-stem tag must drop its post");
        assert_eq!(posts[0].id, plain_uri, "non-NSFW tag must stay visible");

        sqlx::query("DELETE FROM appview_post_tags WHERE uri = ANY($1)")
            .bind(vec![nsfw_uri, plain_uri])
            .execute(&pool)
            .await
            .expect("fixture cleanup");
    }

    /// Regression (issue #101): "common and blatant nsfw hashtags are still
    /// showing up" — the vocabulary simply lacked `#hentai`/`#milf`/`#slut`/
    /// `#ass`/`#tit`/… and the old prefix rule missed compounds that *end*
    /// in adult stems (`bigcock` 2741 rows, `realmilf`, `aihentai`). Guards
    /// the entries, the explicit compounds, and the whole-name boundary
    /// (owner 2026-12-14): `class`/`glass`/`sussex`/`locum`/`titans` must
    /// NOT match — a tag that merely contains an entry is never evidence.
    #[test]
    fn nsfw_vocab_covers_blunt_tags_and_edge_compounds() {
        // Blatant entries, exact.
        for t in [
            "#hentai",
            "#milf",
            "#slut",
            "#ass",
            "#tit",
            "#tits",
            "#cock",
            "#blowjob",
            "#handjob",
            "#orgasm",
            "#penis",
            "#vagina",
            "#dildo",
            "#vibrator",
            "#cumshot",
            "#goon",
            "#nud",
            "#nudity",
            "#erotic",
        ] {
            assert!(is_nsfw_tag(t), "blatant tag must flag: {t}");
        }
        // Compounds the old suffix-stem rule covered - explicit entries now.
        for t in [
            "#bigcock",
            "#realmilf",
            "#aihentai",
            "#cumslut",
            "#bigtits",
            "#bigboobs",
            "#zulunudity",
        ] {
            assert!(is_nsfw_tag(t), "suffix compound must flag: {t}");
        }
        // Full tags the old prefix rule covered - explicit entries now.
        for t in [
            "#titties",
            "#titjob",
            "#nudes",
            "#nudist",
            "#nudism",
            "#nudity",
            "#hentaiart",
            "#milfsoftcore",
        ] {
            assert!(is_nsfw_tag(t), "explicit entry must flag: {t}");
        }
        // Documented non-NSFW words that merely share a substring with an entry.
        for t in [
            "#class",
            "#glass",
            "#grass",
            "#sussex",
            "#locum",
            "#documentary",
        ] {
            assert!(!is_nsfw_tag(t), "must not flag (whole-name rule): {t}");
        }
        // Former prefix/suffix collisions - whole-name matching makes them
        // clean (owner 2026-12-14), pinned as regressions.
        for t in [
            "#assembly",
            "#association",
            "#cocktail",
            "#peacock",
            "#goonies",
        ] {
            assert!(!is_nsfw_tag(t), "whole-name rule: clean: {t}");
        }
        // Text path: hashtag tokens only — prose containing a bare stem stays clean.
        assert!(text_has_nsfw_hashtag("look at these #bigboobs"));
        assert!(text_has_nsfw_hashtag("more #hentai drops tomorrow"));
        assert!(!text_has_nsfw_hashtag(
            "a glass act, sussex coast, locum tenens"
        ));
    }

    /// Owner rule (2026-12-14): NSFW evidence is whole-name only. A tag whose
    /// name merely contains a listed tag (`#titans` holds `tit`) and a link
    /// whose host merely contains an adult word (`mastodon.baucum.me` holds
    /// `cum`) are clean; real evidence keeps blocking - whole listed tags
    /// (`#spanking`), adult-site links, and the owner-named instances
    /// (`fedinsfw.app`, `kinky.social`).
    #[test]
    fn whole_name_rule_regression_2026_12_14() {
        // Hashtag FP: substring-in-name is not evidence.
        assert!(!is_nsfw_tag("#titans"), "#titans merely contains 'tit'");
        assert!(!is_nsfw_tag("titans"), "index form");
        assert!(!text_has_nsfw_hashtag("who else is watching #titans"));
        assert!(!is_nsfw_content("#titans game day #art", &[]));
        // Domain FP: substring-in-hostname is not evidence.
        assert!(!host_is_adult_site("mastodon.baucum.me"));
        assert!(!text_has_adult_link("see https://mastodon.baucum.me/@user #art"));
        assert!(!is_nsfw_content("see https://mastodon.baucum.me/@user #art", &[]));
        // Real evidence keeps blocking.
        assert!(is_nsfw_tag("#spanking"), "whole listed tag stays blocked");
        assert!(is_nsfw_content("#Spanking #SexToys", &[]), "leak-post vocabulary");
        assert!(host_is_adult_site("fedinsfw.app"), "owner-named instance");
        assert!(host_is_adult_site("kinky.social"), "owner-named instance");
        assert!(
            is_nsfw_content("moved to kinky.social/@artist #art", &[]),
            "bare instance mention in text"
        );
    }

    /// Owner report (2026-12-15): a topless photo ("That booty nice and
    /// round! 🖤", Bluesky post 3n4nx4e3ncs2p) reached the tattoo-topic feed
    /// and stayed live under Exclude - none of its hashtags was a listed tag.
    /// The six adult tags of that post are explicit entries now, along with
    /// the 379 residual genuine tags of the 2026-12-14 review and the two
    /// DB-surveyed tags `findomme`/`hotwifebrasil`; the post's clean
    /// neighbour tags and bare prose stay clean.
    #[test]
    fn leaked_topless_post_and_reviewed_vocab_2026_12_15() {
        // The leaked post's caption, verbatim, with all eleven hashtags.
        assert!(
            is_nsfw_content(
                "That booty nice and round! 🖤\n\n#fucktographer #hotel #butt #bigpoppamexmodels #culo #hotelfun #savannah #booty #thong #tattoos #topless",
                &[]
            ),
            "the leaked topless post must be gated"
        );
        for t in ["#topless", "#thong", "#booty", "#butt", "#culo", "#fucktographer"] {
            assert!(is_nsfw_tag(t), "leaked-post tag must flag: {t}");
        }
        // DB-surveyed additions (findomme 230 rows, hotwifebrasil 165 rows).
        for t in ["#findomme", "#hotwifebrasil"] {
            assert!(is_nsfw_tag(t), "DB-surveyed tag must flag: {t}");
        }
        // Spot-checks from the reviewer verdict's residual set (379 tags).
        for t in [
            "#pornstars",
            "#dildocontrol",
            "#gayblowjob",
            "#vaginalsex",
            "#onlyfanscreator",
            "#titfuck",
            "#analmasturbation",
        ] {
            assert!(is_nsfw_tag(t), "reviewed genuine tag must flag: {t}");
        }
        // The same post's clean neighbour tags and bare prose stay clean.
        for t in ["#bigpoppamexmodels", "#hotel", "#hotelfun", "#savannah", "#tattoos"] {
            assert!(!is_nsfw_tag(t), "clean neighbour tag must stay clean: {t}");
        }
        assert!(
            !is_nsfw_content("That booty nice and round! 🖤 #art", &[]),
            "bare prose word is not a tag"
        );
    }

    /// 2026-12-14 lost-tag restoration: the unambiguous adult compounds the
    /// whole-name switch dropped are explicit entries again — 201 surveyed
    /// >=100-row tags plus 37 owner-requested plurals/variant spellings.
    /// Owner-call tags (ambiguous names, identity/lifestyle tags) stay out
    /// and must never flag.
    #[test]
    fn restored_lost_tags_2026_12_14() {
        for t in ["#gooner", "#milfs", "#porno", "#blowjobs", "#titjobs"] {
            assert!(is_nsfw_tag(t), "restored tag must flag: {t}");
            assert!(
                is_nsfw_content(&format!("tonight {t}"), &[]),
                "text gate must see the restored tag: {t}"
            );
        }
        for t in ["#cocktail", "#analytics", "#cumulusmx", "#nudeart", "#gaybear"] {
            assert!(!is_nsfw_tag(t), "owner-call tag must stay clean: {t}");
        }
    }

    /// Issue #101 round 3 (2026-12-14): the tags the owner still saw on
    /// hashtag feeds after the round-1/2 additions. Every positive entry
    /// was surveyed in the test DB first (48h counts + sampled texts,
    /// recorded in the `NSFW_TAGS` comment). The negative list pins the
    /// survey's exclusions — adding any of them later must be a
    /// deliberate evidence-backed change, not drift.
    #[test]
    fn nsfw_vocab_round3_surveyed_gap_tags() {
        for t in [
            "#creampie",
            "#femdom",
            "#findom",
            "#hotwife",
            "#breasts",
            "#femboy",
            "#sissy",
            "#incest",
            "#teen",
            "#shota",
        ] {
            assert!(is_nsfw_tag(t), "surveyed blatant tag must flag: {t}");
            assert!(
                is_nsfw_content(&format!("today's drop {t}"), &[]),
                "text gate must catch it: {t}"
            );
        }
        for t in ["#rape", "#loli", "#tranny", "#exposed"] {
            assert!(
                !is_nsfw_tag(t),
                "surveyed exclusion must stay clean: {t}"
            );
            assert!(
                !is_nsfw_content(&format!("discussion of {t} today"), &[]),
                "text gate must stay clean: {t}"
            );
        }
    }

    /// Owner report (2026-12-13): a naked-man body-paint video reached the
    /// feed through `#tattoo` under Exclude. Stored row (Bluesky post
    /// `3n4k4o4mmhk2m`, no labels): text carries `#bodypainting #bodyart
    /// #AdventCalendar #advent #tattoo #black #inked`. Owner rule: `#bodypaint`
    /// is itself NSFW evidence; `#bodyart`, `#advent`, `#tattoo`, `#black`,
    /// `#inked` are not.
    #[test]
    fn bodypaint_tag_is_nsfw_and_tattoo_neighbours_are_not() {
        let owner_text = "WELCOME TO DAY 13 of the new Neil Curtis #Advent #Calendar 2026! \
             If you want to see more bodypainting projects on a daily basis, please become a \
             member of my www.patreon.com/neilcurtis page! PLEASE REPOST! #bodypainting \
             #bodyart #AdventCalendar #advent #tattoo #black #inked";
        assert!(
            is_nsfw_tag("#bodypaint"),
            "#bodypaint must be in the vocabulary"
        );
        assert!(is_nsfw_tag("#BodyPainting"), "explicit entry, any case");
        assert!(
            is_nsfw_content(owner_text, &[]),
            "the owner's day-13 post must be caught without any label"
        );
        for pref in [NsfwPref::Exclude, NsfwPref::Blur, NsfwPref::Show] {
            let mut posts = vec![sample_post(owner_text)];
            apply_nsfw_policy(&mut posts, pref);
            match pref {
                NsfwPref::Exclude => assert!(posts.is_empty(), "exclude drops it"),
                NsfwPref::Blur => assert!(posts[0].nsfw, "blur keeps it marked"),
                NsfwPref::Show => assert!(!posts[0].nsfw, "show clears the mark"),
            }
        }

        // The weak/clean neighbours stay clean on their own.
        let clean = "#bodyart #AdventCalendar #advent #tattoo #black #inked";
        assert!(
            !is_nsfw_content(clean, &[]),
            "owner: #bodyart is a weak signal"
        );
        for t in [
            "#tattoo", "#tattoos", "#bodyart", "#advent", "#black", "#inked",
        ] {
            assert!(!is_nsfw_tag(t), "must not flag: {t}");
        }
    }

    /// Owner report (2026-12-13): `xcams` promo posts ("Dew Model Alert",
    /// name/age, `www.xcams.com/chat/...`) reached the feed under Exclude with
    /// an empty `labels` array. Owner rule: adult-site links and adult-site
    /// hashtags are NSFW evidence.
    #[test]
    fn adult_site_link_in_embed_is_nsfw() {
        let mut post = sample_post("");
        post.embeds = vec![EmbedInfo {
            kind: "link".to_string(),
            url: "https://www.xcams.com/chat/AllieTaylor".to_string(),
            title: None,
            description: None,
            thumbnail: None,
        }];
        assert!(
            !is_nsfw_content(&post.content, &post.labels),
            "text alone stays clean; only the embed carries the evidence"
        );
        assert!(post_has_adult_link(&post), "embed link must count");

        let mut posts = vec![post.clone()];
        apply_nsfw_policy(&mut posts, NsfwPref::Exclude);
        assert!(posts.is_empty(), "exclude drops an adult-link embed");
        let mut posts = vec![post.clone()];
        apply_nsfw_policy(&mut posts, NsfwPref::Blur);
        assert!(posts[0].nsfw, "blur marks the adult-link embed");
        let mut posts = vec![post];
        apply_nsfw_policy(&mut posts, NsfwPref::Show);
        assert_eq!(posts.len(), 1, "show returns it");
        assert!(!posts[0].nsfw, "show returns it unmarked");
    }

    /// Same adult domain as bare text — the exact stored shape of the owner's
    /// post: no `#xcams` needed for the link to count.
    #[test]
    fn adult_site_link_as_bare_text_is_nsfw() {
        let text = "🔥 Dew Model Alert! 🔥 Name: AllieTaylor Age: 21  👇 Don't miss her! \
             www.xcams.com/chat/AllieTa...  #new #livenow #redhead";
        assert!(
            is_nsfw_content(text, &[]),
            "bare adult URL in text must flag"
        );
        let mut posts = vec![sample_post(text)];
        apply_nsfw_policy(&mut posts, NsfwPref::Exclude);
        assert!(posts.is_empty(), "exclude drops the bare-URL post");
        let mut posts = vec![sample_post(text)];
        apply_nsfw_policy(&mut posts, NsfwPref::Blur);
        assert!(posts[0].nsfw, "blur marks it");
    }

    /// Adult-site hashtag, derived from the same domain list.
    #[test]
    fn adult_site_hashtag_is_nsfw() {
        let text = "🟢 IvyFraser's camera is on, the rest is up to you. #xcams #livenow #brunette #tattoos";
        assert!(adult_site_hashtag("xcams"), "bare index form");
        assert!(is_nsfw_tag("#xcams"), "tag path shares the predicate");
        assert!(is_nsfw_content(text, &[]), "hashtag alone must flag");
        let mut posts = vec![sample_post(text)];
        apply_nsfw_policy(&mut posts, NsfwPref::Exclude);
        assert!(posts.is_empty(), "exclude drops it");
    }

    /// Registered-domain matching: subdomains and any path match, lookalikes
    /// and other domains do not.
    #[test]
    fn adult_site_matching_is_domain_exact() {
        // Subdomains and any path of a listed site match.
        for host in ["xcams.com", "www.xcams.com", "eu.xcams.com"] {
            assert!(host_is_adult_site(host), "must match: {host}");
        }
        assert!(!host_is_adult_site("notxcams.com"), "lookalike prefix");
        assert!(!host_is_adult_site("xcams.example.com"), "lookalike suffix");
        assert!(!host_is_adult_site("xcams.com.evil.net"), "lookalike tail");
        assert!(!host_is_adult_site("patreon.com"));
        assert!(!host_is_adult_site("example.com"));

        let lookalike = "https://notxcams.com/x and https://xcams.example.com/y \
             and https://xcams.com.evil.net/z #tattoo #tattoos";
        assert!(!is_nsfw_content(lookalike, &[]), "lookalikes must not flag");
        let mut posts = vec![sample_post(lookalike)];
        apply_nsfw_policy(&mut posts, NsfwPref::Exclude);
        assert_eq!(posts.len(), 1, "clean lookalike post survives exclude");
    }

    /// The survey-seeded list stays well-formed: lowercase registered
    /// domains, no `www.`, and a first label shared by no other entry (the
    /// hashtag derivation depends on it).
    #[test]
    fn adult_site_list_is_well_formed() {
        let mut first_labels = Vec::new();
        for d in ADULT_SITE_DOMAINS {
            assert_eq!(*d, d.to_lowercase(), "lower-case: {d}");
            assert!(!d.starts_with("www."), "registered domain only: {d}");
            assert!(d.contains('.') && !d.contains('/'), "domain, not URL: {d}");
            first_labels.push(d.split('.').next().unwrap_or_default());
        }
        first_labels.sort_unstable();
        let before = first_labels.len();
        first_labels.dedup();
        assert_eq!(first_labels.len(), before, "first labels are unique");
    }

    /// Hashtags naming a surveyed adult site are NSFW evidence by
    /// themselves, and ordinary sites are not adult sites.
    #[test]
    fn surveyed_adult_site_link_and_hashtag_are_nsfw() {
        assert!(is_nsfw_tag("#onlyfans"));
        assert!(is_nsfw_tag("#chaturbate"));
        assert!(is_nsfw_tag("#ftmporn"));
        assert!(is_nsfw_content(
            "Behind the scenes: https://fansly.com/creator #tattoo",
            &[]
        ));
        assert!(is_nsfw_content(
            "new video https://www.adultvideo.info/x #livenow",
            &[]
        ));
        assert!(!is_nsfw_content(
            "Petition https://petitions.parliament.uk/x #democracy #cumulative",
            &[]
        ));
        assert!(!is_nsfw_tag("#cumulative"), "clean stem-prefix compound");
        assert!(!is_nsfw_tag("cumulative"), "index form");
        // The prefix rule itself stays: adult compounds starting with `cum`
        // still flag, so the exemption cannot open a leak.
        assert!(is_nsfw_tag("#cumshot"));
        assert!(is_nsfw_tag("#cumslut"), "suffix stem");
        assert!(is_nsfw_tag("#cum"));
        assert!(
            !is_nsfw_content("https://www.lasexta.com/noticias #news", &[]),
            "news site that only looks adult"
        );
        assert!(!host_is_adult_site("onlyfans.example.com"));
    }

    /// A fediverse instance from the adult-instance list is blocked by a bare
    /// link and by a hashtag naming it; an instance with a neutral name is
    /// not an adult site, and a generic software label is never the hashtag.
    #[test]
    fn adult_fediverse_instance_link_and_hashtag_are_nsfw() {
        assert!(host_is_adult_site("fedinsfw.app"));
        assert!(
            host_is_adult_site("media.fedinsfw.app"),
            "subdomain of a listed instance"
        );
        assert!(
            is_nsfw_content("see https://fedinsfw.app/post/1 #fedi", &[]),
            "bare link"
        );
        assert!(is_nsfw_content("moved to kinky.social/@artist #art", &[]));
        assert!(is_nsfw_tag("#fedinsfw"), "hashtag naming the instance");
        assert!(is_nsfw_tag("kinky"), "index form (no #)");
        assert!(
            is_nsfw_content("new account #kinky #art", &[]),
            "hashtag alone, no link"
        );

        // Neutral names: not adult sites, links to them are clean.
        assert!(!host_is_adult_site("mastodon.social"));
        assert!(!host_is_adult_site("fediverse.app"));
        assert!(!is_nsfw_content(
            "see https://mastodon.social/@artist #fedi #art",
            &[]
        ));
        assert!(
            !is_nsfw_content("see https://fedinsfw.example.com/x #art", &[]),
            "lookalike host"
        );
        // The software label of a listed instance is not its hashtag.
        assert!(!is_nsfw_tag("#mastodon"), "generic software label");
        assert!(!is_nsfw_tag("#social"), "generic subdomain label");
    }

    /// Every instance on the list stays blocked after whole-label matching,
    /// and a link or hashtag is caught for each one.
    #[test]
    fn every_adult_fediverse_instance_stays_blocked() {
        for d in ADULT_FEDIVERSE_INSTANCES {
            assert!(host_is_adult_site(d), "instance link blocked: {d}");
            assert!(
                is_nsfw_content(&format!("see https://{d}/@artist #art"), &[]),
                "stored-shape link blocked: {d}"
            );
        }
        // The label that names each instance in a hashtag stays NSFW.
        for tag in [
            "#fedinsfw",
            "#kinky",
            "#nsfw",
            "#porn",
            "#fetish",
            "#sex",
        ] {
            assert!(is_nsfw_tag(tag), "instance-naming hashtag: {tag}");
        }
        // `illegalpornography` is the fused label of
        // `social.illegalpornography.com`.
        assert!(is_nsfw_tag("#illegalpornography"));
    }

    /// Regression (2026-12-13): "sex" inside "bisexuals" made an LGBTQ+
    /// instance, and its hashtag, NSFW evidence. Whole-label matching fixes
    /// it: the substring never counts, so the instance and the hashtag are
    /// clean, while the adult words themselves still flag.
    #[test]
    fn bisexual_instance_and_hashtag_are_not_nsfw() {
        assert!(
            !host_is_adult_site("the.bisexuals.town"),
            "substring match must not make an LGBTQ+ instance adult"
        );
        assert!(!is_nsfw_content(
            "see https://the.bisexuals.town/@artist #bisexuals #art",
            &[]
        ));
        assert!(!is_nsfw_tag("#bisexuals"));
        assert!(!is_nsfw_tag("bisexuals"), "index form");
        // The adult word itself is untouched by the narrowing.
        assert!(is_nsfw_tag("#sex"));
        assert!(host_is_adult_site("social.teb.sex.pl"));
    }

    /// A post that only names an adult site in prose, with no link and no
    /// hashtag, keeps its existing classification: the rule is about links.
    #[test]
    fn adult_site_name_without_link_is_not_evidence() {
        assert!(!is_nsfw_content(
            "I closed my onlyfans account, moving on #tattoo",
            &[]
        ));
    }

    /// Raw-row surfaces (feedgen, XRPC, quoted-post passthrough) only hold
    /// the stored embed JSON, never a parsed [`FeedPost`]. A link card on
    /// an adult site must flag there too.
    #[test]
    fn adult_site_link_in_raw_embed_json_is_nsfw() {
        let link_card = serde_json::json!([{
            "type": "app.bsky.embed.external#view",
            "external": { "uri": "https://www.xcams.com/chat/x", "title": "t" },
        }]);
        assert!(
            embeds_json_have_adult_link(Some(&link_card)),
            "external uri"
        );

        let alt_only =
            serde_json::json!([{ "alt": "see xcams.com/x now", "images": [{ "alt": "plain" }] }]);
        assert!(
            embeds_json_have_adult_link(Some(&alt_only)),
            "bare domain in alt text"
        );

        let lookalike = serde_json::json!([{ "external": { "uri": "https://notxcams.com/a" }, "alt": "see xcams.example.com" }]);
        assert!(
            !embeds_json_have_adult_link(Some(&lookalike)),
            "lookalikes never match"
        );
        let plain = serde_json::json!([{ "type": "app.bsky.embed.images#view", "alt": "a cat" }]);
        assert!(!embeds_json_have_adult_link(Some(&plain)), "clean embed");
        assert!(!embeds_json_have_adult_link(None), "no embeds");
    }

    /// `#bodypainting` is the stored tag of the owner's body-paint video; the
    /// vocabulary prefix reaches it and the tag index shares the predicate.
    #[test]
    fn bodypainting_stored_tag_is_nsfw() {
        assert!(is_nsfw_tag("#bodypainting"));
        assert!(is_nsfw_content("#bodypainting #tattoo", &[]));
        assert!(!is_nsfw_tag("#tattoo"));
        let mut posts = vec![sample_post("#bodypainting #tattoo")];
        apply_nsfw_policy(&mut posts, NsfwPref::Exclude);
        assert!(posts.is_empty(), "exclude drops it");
    }
    /// Three-state SQL pre-filter: only `exclude` restricts the result set —
    /// `blur`/`show` must fetch labeled rows so the in-memory policy can mark
    /// or unmark them. The exclude predicate keeps NULL-label rows (unlabeled
    /// content stays visible) and drops rows carrying any NSFW label.
    #[test]
    fn sql_labels_filter_honors_three_state_pref() {
        assert_eq!(sql_labels_filter("labels", NsfwPref::Blur), "TRUE");
        assert_eq!(sql_labels_filter("labels", NsfwPref::Show), "TRUE");

        let exclude = sql_labels_filter("labels", NsfwPref::Exclude);
        assert!(
            exclude.starts_with("(labels IS NULL OR NOT ("),
            "exclude must keep unlabeled rows: {exclude}"
        );
        for label in NSFW_LABELS {
            assert!(
                exclude.contains(&format!("labels::text ILIKE '%{label}%'")),
                "exclude predicate missing {label}: {exclude}"
            );
        }
    }

    /// Repro guard for "NSFW shows in the hashtag feed with exclude on"
    /// (2026-11-20, post 3n2qkyeyroojl via #tattoo): the stored row carried
    /// no labels and its hashtags matched no NSFW_TAGS entry, so the policy
    /// passed it under every pref. Closed on 2026-12-12: `#lingerie` (in its
    /// text) joined the vocabulary, so the text path now catches the post
    /// without any label. A post whose hashtags match nothing is still
    /// served under every pref until a label arrives — that data gap is a
    /// documented trade-off (not hiding unknown-label rows), not a bypass.
    #[test]
    fn repro_post_is_caught_by_text_and_unlabeled_unknowns_still_pass() {
        let text = "Window light hitting my ink in all the right places. \
             #bigass #tattoo #stockings #lingerie #curvy #brunette #thick #pawg #solo #amateur";
        assert!(is_nsfw_content(text, &[]), "#lingerie is in the vocabulary");
        for (pref, kept) in [
            (NsfwPref::Exclude, 0),
            (NsfwPref::Blur, 1),
            (NsfwPref::Show, 1),
        ] {
            let mut posts = vec![sample_post(text)];
            apply_nsfw_policy(&mut posts, pref);
            assert_eq!(posts.len(), kept, "text match under {pref:?}");
        }

        let unknown = "Window light #tattoo #stockings #curvy #brunette #solo";
        assert!(
            !is_nsfw_content(unknown, &[]),
            "no label, no vocabulary match"
        );
        for pref in [NsfwPref::Exclude, NsfwPref::Blur, NsfwPref::Show] {
            let mut posts = vec![sample_post(unknown)];
            apply_nsfw_policy(&mut posts, pref);
            assert_eq!(posts.len(), 1, "unlabeled row passes {pref:?}");
        }

        let labeled = || {
            let mut p = sample_post(text);
            p.labels = vec!["porn".to_string()];
            p
        };

        let mut excluded = vec![labeled()];
        apply_nsfw_policy(&mut excluded, NsfwPref::Exclude);
        assert!(excluded.is_empty(), "exclude drops the labeled row");

        let mut blurred = vec![labeled()];
        apply_nsfw_policy(&mut blurred, NsfwPref::Blur);
        assert_eq!(blurred.len(), 1, "blur keeps the labeled row");
        assert!(blurred[0].nsfw, "blur keeps it marked");

        let mut shown = vec![labeled()];
        apply_nsfw_policy(&mut shown, NsfwPref::Show);
        assert_eq!(shown.len(), 1, "show keeps the labeled row");
        assert!(!shown[0].nsfw, "show unmarks it");
    }

    /// Source-mix network filter: "bluesky" keeps only AT-origin items,
    /// "mastodon" keeps only AP/fediverse-origin items, absent/"all" keeps all.
    #[test]
    fn source_mix_partitions_bluesky_vs_fediverse() {
        let mut mk = |source: &str| {
            let mut p = sample_post("hello");
            p.source = source.to_string();
            p
        };
        let mut posts = vec![
            mk("bluesky"),
            mk("mastodon"),
            mk("lemmy"),
            mk("pixelfed"),
            mk("bytescape"),
        ];

        // bluesky → only the AT-origin item.
        let mut bsky = posts.clone();
        apply_source_mix(&mut bsky, Some("bluesky"));
        assert_eq!(bsky.len(), 1);
        assert!(bsky.iter().all(|p| p.source == "bluesky"), "{:?}", bsky);

        // mastodon → only AP/fediverse-origin items (not Bluesky).
        let mut ap = posts.clone();
        apply_source_mix(&mut ap, Some("mastodon"));
        assert_eq!(ap.len(), 4);
        assert!(ap.iter().all(|p| p.source != "bluesky"), "{:?}", ap);

        // all / absent → unchanged.
        let mut all = posts.clone();
        apply_source_mix(&mut all, Some("all"));
        assert_eq!(all.len(), 5);
        apply_source_mix(&mut posts, None);
        assert_eq!(posts.len(), 5);
        let _ = &mut mk;
    }

    /// Every `source` value the pipeline can emit must land in a bucket —
    /// including the local/imported labels that have no network of their own.
    #[test]
    fn platform_bucket_maps_every_known_source() {
        let cases: &[(&str, &str)] = &[
            // AT Protocol.
            ("bluesky", "bluesky"),
            ("atproto", "bluesky"),
            ("bsky", "bluesky"),
            // ActivityPub microblogs.
            ("mastodon", "mastodon"),
            ("ap", "mastodon"),
            ("activitypub", "mastodon"),
            ("misskey", "mastodon"),
            ("fediverse", "mastodon"),
            // Threadiverse.
            ("lemmy", "lemmy"),
            ("piefed", "lemmy"),
            // Image network.
            ("pixelfed", "pixelfed"),
            // Local / native / imported / unknown — all fall back to local.
            ("bytescape", "bytescape"),
            ("rss", "bytescape"),
            ("import", "bytescape"),
            ("group", "bytescape"),
            ("instagram", "bytescape"),
            ("facebook", "bytescape"),
            ("threads", "bytescape"),
            ("google", "bytescape"),
            ("", "bytescape"),
            ("something-brand-new", "bytescape"),
        ];
        for (source, bucket) in cases {
            assert_eq!(platform_bucket(source), *bucket, "source {source:?}");
        }
    }

    #[test]
    fn platform_filter_keeps_only_the_selected_bucket() {
        let mk = |source: &str| {
            let mut p = sample_post("hello");
            p.source = source.to_string();
            p
        };
        let base = || {
            vec![
                mk("bluesky"),
                mk("mastodon"),
                mk("lemmy"),
                mk("pixelfed"),
                mk("bytescape"),
                mk("rss"),
            ]
        };

        let mut bluesky = base();
        apply_platform_filter(&mut bluesky, Some("bluesky"));
        assert_eq!(bluesky.len(), 1);
        assert!(bluesky.iter().all(|p| p.source == "bluesky"));

        let mut lemmy = base();
        apply_platform_filter(&mut lemmy, Some("lemmy"));
        assert_eq!(lemmy.len(), 1);
        assert_eq!(lemmy[0].source, "lemmy");

        // Local bucket folds native + imported/RSS labels.
        let mut local = base();
        apply_platform_filter(&mut local, Some("bytescape"));
        assert_eq!(
            local.len(),
            2,
            "{:?}",
            local.iter().map(|p| &p.source).collect::<Vec<_>>()
        );

        // Absent / all / unknown params leave the feed untouched.
        for param in [None, Some("all"), Some("ALL"), Some("nonsense")] {
            let mut posts = base();
            apply_platform_filter(&mut posts, param);
            assert_eq!(posts.len(), 6, "param {param:?} must not filter");
        }
    }

    #[test]
    fn parse_platform_accepts_only_known_buckets() {
        assert_eq!(parse_platform(Some("pixelfed")), Some("pixelfed"));
        assert_eq!(parse_platform(Some(" Pixelfed ")), Some("pixelfed"));
        assert_eq!(parse_platform(Some("all")), None);
        assert_eq!(parse_platform(Some("")), None);
        assert_eq!(parse_platform(Some("blueskyy")), None);
        assert_eq!(parse_platform(None), None);
    }

    #[test]
    fn bucket_counts_folds_sources_and_zeros_empty_buckets() {
        let rows = vec![
            ("bluesky".to_string(), 7),
            ("mastodon".to_string(), 3),
            ("piefed".to_string(), 2),
            ("pixelfed".to_string(), 1),
            ("bytescape".to_string(), 1),
            ("rss".to_string(), 2),
        ];
        let counts = bucket_counts(rows);
        assert_eq!(counts.len(), 5, "all buckets reported");
        assert_eq!(counts["bluesky"], 7);
        assert_eq!(counts["mastodon"], 3);
        assert_eq!(counts["lemmy"], 2);
        assert_eq!(counts["pixelfed"], 1);
        assert_eq!(counts["bytescape"], 3, "native + rss fold into local");

        // Absent buckets are reported as an honest zero.
        let empty = bucket_counts(Vec::<(String, i64)>::new());
        assert_eq!(empty.len(), 5);
        assert!(empty.values().all(|n| *n == 0));
    }

    #[test]
    fn platform_counts_sql_scopes_tags_and_author() {
        let labels = sql_labels_clean("labels");

        let global = platform_counts_sql(&labels, None, None);
        assert!(global.contains("GROUP BY 1"), "{global}");
        assert!(
            global.contains(&labels),
            "labels predicate missing: {global}"
        );
        assert!(
            !global.contains("appview_post_tags"),
            "no tag scope: {global}"
        );
        assert!(
            !global.contains("author_handle"),
            "no author scope: {global}"
        );

        let tagged = platform_counts_sql(&labels, Some(1), None);
        assert!(
            tagged.contains("uri IN (SELECT uri FROM appview_post_tags WHERE tag = ANY($1))"),
            "{tagged}"
        );

        let authored = platform_counts_sql(&labels, Some(1), Some(2));
        assert!(
            authored.contains("(lower(author_handle) = lower($2) OR author_did = $2)"),
            "{authored}"
        );
    }

    fn mk_at(created: chrono::DateTime<chrono::Utc>) -> FeedPost {
        let mut p = sample_post("hello");
        p.created_at = created.to_rfc3339();
        p
    }

    /// Regression (issue #103 follow-up): the fallback gate counts rows the
    /// window will keep. With a 24h window, stale locals must not count and
    /// `None` counts everything (no window to drop anyone).
    #[test]
    fn count_in_window_ignores_posts_the_window_drops() {
        let now = chrono::DateTime::parse_from_rfc3339("2026-11-17T00:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        let w = parse_window(Some("24h"), None, None, now).expect("24h window");
        let fresh = mk_at(now - chrono::Duration::minutes(5));
        let stale = mk_at(now - chrono::Duration::days(3));
        let mut bad = sample_post("no timestamp");
        bad.created_at = "not-a-timestamp".to_string();
        let posts = vec![fresh, stale, bad];
        assert_eq!(count_in_window(&posts, Some(&w)), 1);
        assert_eq!(count_in_window(&posts, None), 3);
    }

    #[test]
    fn parse_window_presets_and_neutral_values() {
        let now = chrono::DateTime::parse_from_rfc3339("2026-11-17T00:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        for (preset, hours) in WINDOW_PRESETS {
            let w = parse_window(Some(preset), None, None, now).expect(preset);
            assert_eq!(
                w.start,
                Some(now - chrono::Duration::hours(hours)),
                "{preset}"
            );
            assert_eq!(w.end, None, "{preset}");
        }
        for neutral in [None, Some(""), Some("all"), Some("ALL"), Some("nonsense")] {
            assert_eq!(parse_window(neutral, None, None, now), None, "{neutral:?}");
        }
    }

    #[test]
    fn parse_window_custom_is_inclusive_and_open_ended() {
        let now = chrono::Utc::now();
        let range = parse_window(Some("custom"), Some("2026-11-10"), Some("2026-11-12"), now)
            .expect("custom range");
        assert_eq!(
            range.start,
            Some(
                chrono::NaiveDate::from_ymd_opt(2026, 11, 10)
                    .unwrap()
                    .and_hms_opt(0, 0, 0)
                    .unwrap()
                    .and_utc()
            )
        );
        assert_eq!(
            range.end,
            Some(
                chrono::NaiveDate::from_ymd_opt(2026, 11, 12)
                    .unwrap()
                    .and_hms_opt(23, 59, 59)
                    .unwrap()
                    .and_utc()
            )
        );

        // Open-ended: from only / to only; empty sides ignored.
        let from_only = parse_window(Some("custom"), Some("2026-11-10"), Some(""), now).unwrap();
        assert!(from_only.start.is_some() && from_only.end.is_none());
        let to_only = parse_window(Some("custom"), None, Some("2026-11-12"), now).unwrap();
        assert!(to_only.start.is_none() && to_only.end.is_some());

        // No usable dates or malformed dates → no filter (never blank).
        assert_eq!(parse_window(Some("custom"), None, None, now), None);
        assert_eq!(parse_window(Some("custom"), Some("nope"), None, now), None);
    }

    #[test]
    fn time_window_filters_before_sort_at_preset_boundaries() {
        let now = chrono::Utc::now();
        let mut posts = vec![
            mk_at(now - chrono::Duration::hours(11)),  // inside 12h
            mk_at(now - chrono::Duration::hours(13)),  // outside 12h
            mk_at(now - chrono::Duration::hours(100)), // inside 1w, outside 48h
            mk_at(now - chrono::Duration::days(8)),    // outside 1w
        ];

        let mut twelve = posts.clone();
        apply_time_window(
            &mut twelve,
            parse_window(Some("12h"), None, None, now).as_ref(),
        );
        assert_eq!(twelve.len(), 1);

        let mut week = posts.clone();
        apply_time_window(
            &mut week,
            parse_window(Some("1w"), None, None, now).as_ref(),
        );
        assert_eq!(week.len(), 3, "1w keeps the 11h, 13h and 100h posts");

        let mut day = posts.clone();
        apply_time_window(
            &mut day,
            parse_window(Some("24h"), None, None, now).as_ref(),
        );
        assert_eq!(day.len(), 2, "24h keeps the 11h and 13h posts");

        // No window → untouched, including unparseable timestamps.
        let mut broken = vec![mk_at(now)];
        broken[0].created_at = "not-a-date".to_string();
        apply_time_window(&mut broken, None);
        assert_eq!(broken.len(), 1, "no window never drops anything");
        apply_time_window(
            &mut broken,
            parse_window(Some("24h"), None, None, now).as_ref(),
        );
        assert!(
            broken.is_empty(),
            "active window drops unverifiable timestamps"
        );

        let _ = &mut posts;
    }

    #[test]
    fn time_window_composes_with_platform_filter() {
        let now = chrono::Utc::now();
        let mut old_bsky = mk_at(now - chrono::Duration::days(40));
        old_bsky.source = "bluesky".to_string();
        let mut new_bsky = mk_at(now - chrono::Duration::hours(2));
        new_bsky.source = "bluesky".to_string();
        let mut new_masto = mk_at(now - chrono::Duration::hours(3));
        new_masto.source = "mastodon".to_string();
        let mut posts = vec![old_bsky, new_bsky, new_masto];

        apply_platform_filter(&mut posts, Some("bluesky"));
        apply_time_window(
            &mut posts,
            parse_window(Some("24h"), None, None, now).as_ref(),
        );
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].source, "bluesky");
        assert!(
            posts[0].created_at.as_str() > (now - chrono::Duration::days(1)).to_rfc3339().as_str()
        );
    }

    /// Chip truth on the main feed: a `#tag` chip only for the literal
    /// hashtag — a bare word match gets `interest` (no `#`), never `hashtag`.
    /// This is the phantom-`#climate` regression: a "CLIMATE report" post must
    /// never carry a `#climate` chip.
    #[test]
    fn tag_matches_chips_are_literal() {
        let mut posts = vec![
            sample_post("I love #climate talk"),
            sample_post("CLIMATE report for the region"),
            sample_post("a #climatechange march"),
        ];
        tag_matches(&mut posts, &["climate".to_string()]);

        let chip = |p: &FeedPost, kind: &str| {
            p.matched_sources
                .iter()
                .any(|m| m.kind == kind && m.label == "climate")
        };
        assert!(
            chip(&posts[0], "hashtag"),
            "literal #climate earns #chip: {:?}",
            posts[0].matched_sources
        );
        assert!(!chip(&posts[0], "interest"));
        assert!(
            chip(&posts[1], "interest"),
            "bare word earns plain interest chip: {:?}",
            posts[1].matched_sources
        );
        assert!(
            !chip(&posts[1], "hashtag"),
            "bare word must NOT earn a #chip: {:?}",
            posts[1].matched_sources
        );
        assert!(
            posts[2].matched_sources.is_empty(),
            "#climatechange earns no climate chip: {:?}",
            posts[2].matched_sources
        );
    }

    fn sample_post(content: &str) -> FeedPost {
        FeedPost {
            id: "at://did:plc:x/app.bsky.feed.post/1".to_string(),
            source: "bluesky".to_string(),
            author: AuthorInfo {
                handle: "@smoke.bsky.social".to_string(),
                display_name: None,
                avatar: None,
            },
            content: content.to_string(),
            content_type: "short".to_string(),
            media: vec![],
            embeds: vec![],
            likes_count: 0,
            shares_count: 0,
            replies_count: 0,
            created_at: String::new(),
            url: None,
            thread_id: None,
            start_time: None,
            end_time: None,
            location: None,
            display_name: None,
            action_text: None,
            group_name: None,
            group: None,
            upvotes: None,
            downvotes: None,
            my_vote: None,
            reaction_counts: None,
            user_reaction: None,
            cid: None,
            author_url: None,
            reposted_by: None,
            boosted_by: None,
            quoted_post_uri: None,
            is_reshare: None,
            original_post: None,
            is_own: None,
            is_following: None,
            follow_pending: None,
            cross_posts: vec![],
            matched_sources: vec![],
            labels: vec![],
            nsfw: false,
            author_external_id: None,
        }
    }

    // --- Amazon product-link spam -----------------------------------------

    fn link_embed(url: &str, title: Option<&str>, description: Option<&str>) -> EmbedInfo {
        EmbedInfo {
            kind: "link".to_string(),
            url: url.to_string(),
            title: title.map(str::to_string),
            description: description.map(str::to_string),
            thumbnail: None,
        }
    }

    #[test]
    fn amazon_link_only_post_blocked() {
        assert!(is_amazon_spam(&sample_post(
            "https://www.amazon.com/dp/B0TEST123"
        )));
    }

    #[test]
    fn text_without_preview_stays_visible_for_review() {
        // Non-empty stripped text + no preview metadata -> not blocked
        // (logged for review per spec).
        assert!(!is_amazon_spam(&sample_post(
            "Check this out: https://www.amazon.com/dp/B0TEST123"
        )));
    }

    #[test]
    fn amazon_listing_description_repost_blocked_with_preview() {
        let mut p = sample_post("Wireless Widget 3000 https://www.amazon.com/dp/B0X");
        p.embeds = vec![link_embed(
            "https://www.amazon.com/dp/B0X",
            Some("Wireless Widget 3000"),
            Some("A widget for wireless things"),
        )];
        assert!(is_amazon_spam(&p));
    }

    #[test]
    fn commentary_plus_amazon_link_stays_visible() {
        // Real commentary is not near-identical to the listing title, so the
        // post stays visible even with preview metadata present.
        let mut p =
            sample_post("This is a scam because the seller lied https://www.amazon.com/dp/B0X");
        p.embeds = vec![link_embed(
            "https://www.amazon.com/dp/B0X",
            Some("Wireless Widget 3000"),
            None,
        )];
        assert!(!is_amazon_spam(&p));
    }

    #[test]
    fn amzn_to_shortlink_only_post_blocked() {
        assert!(is_amazon_spam(&sample_post("https://amzn.to/3xYz")));
    }

    // --- Query evidence (issue #101 link-only leak) -------------------

    /// A link-only post carries nothing the text gate can match.
    fn link_only_post() -> FeedPost {
        let mut p = sample_post("");
        p.content_type = "link".to_string();
        p
    }

    #[test]
    fn query_evidence_recognises_nsfw_queries_only() {
        // Bare tag form (`/api/feed/hashtag?tag=X`).
        for q in ["milf", "MILF", "#nsfw", "realmilf", "bigcock"] {
            assert!(query_has_nsfw_evidence(q), "{q} should be evidence");
        }
        // `#`-prefixed tokens inside a free-text query.
        assert!(query_has_nsfw_evidence("cats #NSFW"));
        // Clean tags, bare words and hashtag-less phrases are not evidence.
        for q in [
            "",
            "  ",
            "tattoos",
            "cats",
            "seattle",
            "#tattoos",
            "my cat porn",
            "cats #dogs",
        ] {
            assert!(!query_has_nsfw_evidence(q), "{q} should not be evidence");
        }
    }

    #[test]
    fn query_evidence_marks_every_post_of_an_nsfw_query() {
        let mut posts = vec![sample_post("hello"), link_only_post()];
        assert!(mark_query_nsfw_evidence(&mut posts, "milf"));
        assert!(posts.iter().all(|p| p.nsfw));

        // A clean query must not touch anything, and an empty page reports
        // no marking.
        let mut posts = vec![link_only_post()];
        assert!(!mark_query_nsfw_evidence(&mut posts, "tattoos"));
        assert!(posts.iter().all(|p| !p.nsfw));
        assert!(!mark_query_nsfw_evidence(&mut Vec::new(), "milf"));
    }

    #[test]
    fn query_evidence_follows_the_three_state_policy() {
        // Exclude: the link-only post that leaked under `?tag=milf` is gone.
        let mut posts = vec![sample_post("hello"), link_only_post()];
        mark_query_nsfw_evidence(&mut posts, "milf");
        apply_nsfw_policy(&mut posts, NsfwPref::Exclude);
        assert!(posts.is_empty());

        // Blur: kept and marked for the blur + reveal layer.
        let mut posts = vec![link_only_post()];
        mark_query_nsfw_evidence(&mut posts, "milf");
        apply_nsfw_policy(&mut posts, NsfwPref::Blur);
        assert_eq!(posts.len(), 1);
        assert!(posts[0].nsfw);

        // Show: kept and unflagged, same as any other NSFW post.
        let mut posts = vec![link_only_post()];
        mark_query_nsfw_evidence(&mut posts, "milf");
        apply_nsfw_policy(&mut posts, NsfwPref::Show);
        assert_eq!(posts.len(), 1);
        assert!(!posts[0].nsfw);
    }

    #[test]
    fn non_amazon_link_keeps_post_visible() {
        assert!(!is_amazon_spam(&sample_post(
            "cool thing https://example.com/x"
        )));
        assert!(!is_amazon_spam(&sample_post(
            "amazon https://www.amazon.com/dp/B0X and https://youtube.com/watch?v=1"
        )));
    }

    #[test]
    fn hashtags_never_exempt_link_only_post() {
        assert!(is_amazon_spam(&sample_post(
            "#shopping https://www.amazon.com/dp/B0X"
        )));
    }

    #[test]
    fn exclusion_drops_interest_matching_spam_after_assembly() {
        let mut posts = vec![
            sample_post("https://www.amazon.com/dp/B0SPAM"),
            sample_post("my cat being cute today"),
        ];
        apply_amazon_spam_exclusion(&mut posts);
        assert_eq!(posts.len(), 1);
        assert!(posts[0].content.contains("cat"));
    }

    #[test]
    fn nsfw_policy_fold_drops_amazon_spam_in_all_prefs() {
        for pref in [NsfwPref::Exclude, NsfwPref::Blur, NsfwPref::Show] {
            let mut posts = vec![
                sample_post("https://amzn.to/3xYz"),
                sample_post("hello world"),
            ];
            apply_nsfw_policy(&mut posts, pref);
            assert_eq!(posts.len(), 1);
        }
    }

    /// Requirement (b): text-tagged NSFW (no self-label) is hidden under
    /// Exclude and returned unflagged under Show.
    #[test]
    fn nsfw_policy_exclude_drops_text_tagged_post_show_keeps_unflagged() {
        let mut posts = vec![
            sample_post("check this #NSFW drop"),
            sample_post("plain post"),
        ];
        apply_nsfw_policy(&mut posts, NsfwPref::Exclude);
        assert_eq!(posts.len(), 1, "Exclude hides text-tagged NSFW");
        assert!(posts[0].content.contains("plain"));

        let mut posts = vec![sample_post("check this #NSFW drop")];
        apply_nsfw_policy(&mut posts, NsfwPref::Show);
        assert_eq!(posts.len(), 1, "Show never blocks");
        assert!(!posts[0].nsfw, "Show clears the flag");
    }

    /// Requirement (c): Blur keeps the post but leaves it marked.
    #[test]
    fn nsfw_policy_blur_keeps_text_tagged_post_marked() {
        let mut posts = vec![sample_post("check this #NSFW drop")];
        apply_nsfw_policy(&mut posts, NsfwPref::Blur);
        assert_eq!(posts.len(), 1, "Blur keeps the post");
        assert!(posts[0].nsfw, "Blur leaves it marked");
    }

    #[test]
    fn raw_variant_blocks_with_preview_and_spares_unverified_text() {
        let embeds = serde_json::json!([
            {
                "type": "link",
                "url": "https://www.amazon.com/dp/B0X",
                "title": "Wireless Widget 3000",
                "description": "desc"
            }
        ]);
        // Preview metadata present + remaining text near-identical to the
        // listing title -> blocked.
        assert!(is_amazon_spam_raw(
            "Wireless Widget 3000 https://www.amazon.com/dp/B0X",
            Some(&embeds)
        ));
        // No preview metadata + non-empty remaining text -> not blocked
        // (logged for review).
        assert!(!is_amazon_spam_raw(
            "Great deal on this https://www.amazon.com/dp/B0X",
            None
        ));
        // Link-only with no preview -> blocked.
        assert!(is_amazon_spam_raw("https://www.amazon.com/dp/B0X", None));
    }
}
