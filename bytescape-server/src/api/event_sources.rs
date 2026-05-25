pub struct EventSource {
    pub platform: String,
    pub instance: String,
}

pub fn get_event_sources() -> Vec<EventSource> {
    vec![
        EventSource { platform: "mobilizon".into(), instance: "mobilizon.fr".into() },
        EventSource { platform: "mobilizon".into(), instance: "mobilizon.pics".into() },
    ]
}
