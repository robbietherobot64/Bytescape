# Sprint 09 — Interest→Source Mapping Proposal

Each interest maps to up to 4 source types:
- **Bluesky Search** — keyword queries via `app.bsky.feed.searchPosts` (public API, no auth)
- **Mastodon Hashtags** — hashtag timelines via `/api/v1/timelines/tag/{tag}` (mastodon.social, no auth)
- **Bluesky Feed** — curated feed generator URIs (public API)
- **Communities** — Lemmy/PieFed community URLs

---

## Animals & Pets

| Interest | Bluesky Search | Mastodon Hashtags | Bluesky Feed | Community |
|----------|---------------|-------------------|--------------|-----------|
| Cats | "cats" | #cats, #catsofmastodon, #caturday | — | lemmy.world/c/cats |
| Dogs | "dogs" | #dogs, #dogsofmastodon | — | lemmy.world/c/dogs |
| Wildlife | "wildlife nature" | #wildlife, #naturephotography, #wildlifephotography | — | lemmy.world/c/nature |
| Birds | "birds" | #birds, #birding, #birdphotography | — | lemmy.world/c/birds |

## Arts & Culture

| Interest | Bluesky Search | Mastodon Hashtags | Bluesky Feed | Community |
|----------|---------------|-------------------|--------------|-----------|
| Photography | "photography" | #photography, #believeinfilm, #landscapephotography | at://did:plc:b3g7k4j2j6q5z5/feed/photography | lemmy.world/c/photography |
| Art & Illustration | "art illustration" | #art, #illustration, #mastoart, #digitalart | — | lemmy.world/c/art |
| Writing & Poetry | "writing poetry" | #writing, #poetry, #writingcommunity, #amwriting | — | lemmy.world/c/writing |
| History | "history" | #history, #todayinhistory, #histodons | — | lemmy.world/c/history |
| Movies & Film | "movies film" | #movies, #film, #cinema, #letterboxd | — | lemmy.world/c/movies |
| Books & Literature | "books literature reading" | #books, #bookstodon, #reading | — | lemmy.world/c/books |

## Gaming

| Interest | Bluesky Search | Mastodon Hashtags | Bluesky Feed | Community |
|----------|---------------|-------------------|--------------|-----------|
| Gaming | "gaming" | #gaming, #videogames, #gamedev | — | lemmy.world/c/gaming |
| Retro Gaming | "retro gaming" | #retrogaming, #retro, #emulation | — | lemmy.world/c/retrogaming |
| Tabletop Games | "tabletop board games" | #boardgames, #tabletop, #ttrpg | — | lemmy.world/c/boardgames |
| RPGs & D&D | "dnd rpg dungeons dragons" | #dnd, #ttrpg, #dungeonsanddragons | — | lemmy.world/c/rpg |

## Music

| Interest | Bluesky Search | Mastodon Hashtags | Bluesky Feed | Community |
|----------|---------------|-------------------|--------------|-----------|
| General Music | "music" | #music, #nowplaying, #musicians | — | lemmy.world/c/music |
| Indie & Alternative | "indie alternative music" | #indiemusic, #alternativemusic, #indierock | — | lemmy.world/c/indie |
| Electronic | "electronic music" | #electronicmusic, #synth, #ambient | — | lemmy.world/c/electronicmusic |
| Jazz & Blues | "jazz blues" | #jazz, #blues, #jazzmusic | — | lemmy.world/c/jazz |
| Classical | "classical music" | #classicalmusic, #orchestra, #chambermusic | — | lemmy.world/c/classicalmusic |
| Hip-Hop & R&B | "hip hop rap rnb" | #hiphop, #rap, #rnb | — | — |
| Metal & Punk | "metal punk hardcore" | #metal, #punk, #metalcore, #heavymetal | — | lemmy.world/c/metal |

## News & Politics

| Interest | Bluesky Search | Mastodon Hashtags | Bluesky Feed | Community |
|----------|---------------|-------------------|--------------|-----------|
| General News | "news" | #news, #headlines, #currentevents | — | lemmy.world/c/news |
| Tech News | "tech news technology" | #technews, #technology | — | lemmy.world/c/technology |
| World News | "world news international" | #worldnews, #international, #geopolitics | — | lemmy.world/c/worldnews |
| Climate & Environment | "climate environment" | #climate, #climatechange, #environment, #sustainability | — | lemmy.world/c/climate |
| Science | "science research" | #science, #research, #scicomm | — | lemmy.world/c/science |

## Technology

| Interest | Bluesky Search | Mastodon Hashtags | Bluesky Feed | Community |
|----------|---------------|-------------------|--------------|-----------|
| Open Source | "open source foss" | #opensource, #foss, #github | — | lemmy.world/c/opensource |
| Programming | "programming coding" | #programming, #coding, #dev | — | lemmy.world/c/programming |
| Web Development | "web dev frontend" | #webdev, #webdevelopment, #javascript | — | lemmy.world/c/webdev |
| DevOps & Linux | "devops linux" | #devops, #linux, #sysadmin | — | lemmy.world/c/linux |
| AI & Machine Learning | "ai ml machinelearning" | #ai, #machinelearning, #llm, #genai | — | lemmy.world/c/artificialintel |
| Cybersecurity | "cybersecurity security" | #cybersecurity, #infosec, #hacking | — | lemmy.world/c/cybersecurity |
| Fediverse & AP | "fediverse activitypub" | #fediverse, #activitypub, #mastodon | at://did:plc:z72i7hdynmb6y22adngq24og/app.bsky.feed.generator/whale | lemmy.world/c/fediverse |

## Sports & Fitness

| Interest | Bluesky Search | Mastodon Hashtags | Bluesky Feed | Community |
|----------|---------------|-------------------|--------------|-----------|
| General Sports | "sports" | #sports, #athletics | — | lemmy.world/c/sports |
| Basketball | "basketball nba" | #basketball, #nba | — | lemmy.world/c/nba |
| Football (Soccer) | "football soccer" | #football, #soccer, #premierleague | — | lemmy.world/c/soccer |
| Running | "running" | #running, #runners, #marathon, #strava | — | lemmy.world/c/running |
| Cycling | "cycling biking" | #cycling, #bike, #biketooter | — | lemmy.world/c/cycling |
| Climbing | "climbing bouldering" | #climbing, #bouldering, #rockclimbing | — | lemmy.world/c/climbing |

## Lifestyle

| Interest | Bluesky Search | Mastodon Hashtags | Bluesky Feed | Community |
|----------|---------------|-------------------|--------------|-----------|
| Food & Cooking | "food cooking recipe" | #food, #cooking, #recipes, #foodie | — | lemmy.world/c/food |
| Travel | "travel" | #travel, #wanderlust, #travelphotography | — | lemmy.world/c/travel |
| Fashion | "fashion style" | #fashion, #style, #ootd | — | — |
| Gardening | "gardening plants" | #gardening, #plants, #bloomscrolling, #garden | — | lemmy.world/c/gardening |
| DIY & Crafts | "diy crafts woodworking" | #diy, #crafts, #maker, #woodworking | — | lemmy.world/c/diy |
| Parenting | "parenting kids" | #parenting, #momlife, #dadlife | — | lemmy.world/c/parenting |
| Mental Health | "mental health wellness" | #mentalhealth, #selfcare, #mindfulness, #therapy | — | lemmy.world/c/mentalhealth |

## Communities & Identity

| Interest | Bluesky Search | Mastodon Hashtags | Bluesky Feed | Community |
|----------|---------------|-------------------|--------------|-----------|
| LGBTQ+ | "lgbtq queer" | #lgbtq, #lgbt, #queer, #trans | — | lemmy.world/c/lgbtq_plus |
| Disability & Access | "accessibility disability" | #accessibility, #disability, #a11y | — | — |
| Neurodiversity | "neurodiversity adhd autism" | #neurodiversity, #adhd, #actuallyautistic | — | lemmy.world/c/neurodiversity |

## Humor & Fun

| Interest | Bluesky Search | Mastodon Hashtags | Bluesky Feed | Community |
|----------|---------------|-------------------|--------------|-----------|
| Memes | "memes" | #memes, #humor, #funny | — | lemmy.world/c/memes |
| Comics | "comics webcomics" | #comics, #webcomics, #comicstrips | — | lemmy.world/c/comics |
| Funny Animals | "funny animals" | #funnyanimals, #animalmemes, #dogsoftwitter | — | — |

---

## Summary

| Category | Interests |
|----------|-----------|
| Animals & Pets | 4 |
| Arts & Culture | 6 |
| Gaming | 4 |
| Music | 7 |
| News & Politics | 5 |
| Technology | 7 |
| Sports & Fitness | 6 |
| Lifestyle | 7 |
| Communities & Identity | 3 |
| Humor & Fun | 3 |
| **Total** | **55** |

### Source Strategy Notes

1. **Bluesky Search** — Primary source. Uses `public.api.bsky.app` with keyword search. Works with no auth. Returns real posts matching the interest.
2. **Mastodon Hashtags** — Secondary source. Hits `mastodon.social` public hashtag timelines (no auth needed). The hashtags selected are the most popular/active ones for each interest on the fediverse.
3. **Bluesky Feeds** — Only used for a few interests where well-known curated feed generators exist (photography, fediverse). Feed URIs change; these are placeholders that may need updating.
4. **Communities** — Tertiary source for future implementation. Mostly pointing to `lemmy.world` communities. These aren't fetched yet (PieFed/Lemmy API work is a future sprint). Included now so the data model supports them.

### Implementation Plan (pending review)

1. **Server** — New `interest_sources` static mapping in Rust. New endpoint `GET /api/feed/interests?ids=cats,dogs,music` that queries Bluesky search + Mastodon hashtags + Bluesky feeds for each interest, deduplicates, and returns a `FeedResponse`.
2. **Server** — New endpoint `POST /api/subscriptions/bootstrap` that accepts a list of interest IDs and creates the corresponding subscription rows (hashtag subscriptions for Mastodon, feed subscriptions for Bluesky, search subscriptions). This is what fires when a user selects interests in onboarding.
3. **Frontend** — Wire the interest picker "FOLLOW N INTERESTS" button to call the bootstrap endpoint, then the feed loads with real content. Remove the current `window.location.reload()` hack.
4. **Frontend** — Update FeedLayout to call `feedApi.interests(selectedIds)` instead of falling through to discover when no linked accounts exist.
