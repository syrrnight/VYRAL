use std::time::Duration;

#[derive(Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub from_start_ms: u64,
    pub to_start_ms: u64,
    pub duration_ms: u64,
}

#[derive(Clone)]
pub struct Timeline(pub Vec<Segment>);

impl Timeline {
    pub fn map(&self, at: Duration) -> Duration {
        let ms = at.as_millis() as u64;
        for segment in &self.0 {
            if ms < segment.from_start_ms { return Duration::from_millis(segment.to_start_ms); }
            let into = ms - segment.from_start_ms;
            if into < segment.duration_ms { return Duration::from_millis(segment.to_start_ms.saturating_add(into)); }
        }
        self.0.last().map_or(at, |s| Duration::from_millis(s.to_start_ms.saturating_add(s.duration_ms)))
    }

    pub fn inverted(&self) -> Self {
        let mut segments: Vec<_> = self.0.iter().map(|s| Segment { from_start_ms: s.to_start_ms, to_start_ms: s.from_start_ms, duration_ms: s.duration_ms }).collect();
        segments.sort_by_key(|s| s.from_start_ms);
        Self(segments)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn android_and_desktop_use_the_same_version_timeline() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!("../../parity/version-timeline.json")).unwrap();
        let timeline = Timeline(serde_json::from_value(fixture["segments"].clone()).unwrap());
        for (key, map) in [("forward", timeline.clone()), ("reverse", timeline.inverted())] {
            for case in fixture[key].as_array().unwrap() {
                assert_eq!(map.map(Duration::from_millis(case[0].as_u64().unwrap())).as_millis() as u64, case[1].as_u64().unwrap(), "{key}: {case}");
            }
        }
    }

    #[test]
    fn switching_back_uses_the_inverse_map_and_unpaired_tracks_keep_their_position() {
        let api = crate::ytmapi::Api::new(&std::env::temp_dir().join("aveu-version-map-test"));
        api.remember_version_map("video", "audio", Timeline(vec![Segment { from_start_ms: 10_000, to_start_ms: 0, duration_ms: 180_000 }]));
        assert_eq!(api.version_position("video", "audio", Duration::from_secs(42)), Duration::from_secs(32));
        assert_eq!(api.version_position("audio", "video", Duration::from_secs(32)), Duration::from_secs(42));
        assert_eq!(api.version_position("audio", "other", Duration::from_secs(32)), Duration::from_secs(32));
    }
}
