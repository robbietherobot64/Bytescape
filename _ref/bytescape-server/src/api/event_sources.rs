pub struct EventSource {
    pub platform: String,
    pub instance: String,
    /// AP actor URL to follow for inbox delivery. Events published by this actor
    /// will flow into our inbox automatically once followed.
    pub actor_url: Option<String>,
}

pub fn get_event_sources() -> Vec<EventSource> {
    vec![
        // Mobilizon — GraphQL polling + AP follow
        EventSource {
            platform: "mobilizon".into(),
            instance: "mobilizon.fr".into(),
            actor_url: Some("https://mobilizon.fr/@events".into()),
        },
        EventSource {
            platform: "mobilizon".into(),
            instance: "mobilizon.pics".into(),
            actor_url: Some("https://mobilizon.pics/@events".into()),
        },
        // Gancio — public event platform, AP native
        EventSource {
            platform: "gancio".into(),
            instance: "gancio.cisti.org".into(),
            actor_url: Some("https://gancio.cisti.org/federation/u/gancio".into()),
        },
        EventSource {
            platform: "gancio".into(),
            instance: "demo.gancio.org".into(),
            actor_url: Some("https://demo.gancio.org/federation/u/gancio".into()),
        },
        // Mastodon — events posted as toots with Event metadata
        EventSource {
            platform: "mastodon".into(),
            instance: "mastodon.social".into(),
            actor_url: None, // Mastodon accounts post events individually — no global actor
        },
        // Additional Gancio instances
        EventSource {
            platform: "gancio".into(),
            instance: "gancio.radar.squat.net".into(),
            actor_url: Some("https://gancio.radar.squat.net/federation/u/gancio".into()),
        },
        // Additional Mastodon instances focused on events
        EventSource {
            platform: "mastodon".into(),
            instance: "fosstodon.org".into(),
            actor_url: None,
        },
    ]
}
