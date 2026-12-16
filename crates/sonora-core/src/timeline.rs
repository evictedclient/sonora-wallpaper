use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

fn default_duration() -> f32 {
    12.0
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Keyframe {
    pub t: f32,
    pub value: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TimelineTrack {
    pub id: String,
    /// `layer:<layer_id>:<x|y|scale|rotation|opacity>` or `post:<exposure|bloom|vignette|grain|chromatic|saturation>`.
    pub target: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub keys: Vec<Keyframe>,
}

impl TimelineTrack {
    /// Interpolated value at `t` (clamped to this track's keys). Uses
    /// smoothstep easing so motion eases in and out of each key.
    pub fn sample(&self, t: f32) -> Option<f32> {
        if self.keys.is_empty() {
            return None;
        }
        let mut keys = self.keys.clone();
        keys.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
        if t <= keys[0].t {
            return Some(keys[0].value);
        }
        let last = &keys[keys.len() - 1];
        if t >= last.t {
            return Some(last.value);
        }
        for pair in keys.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            if t >= a.t && t <= b.t {
                let span = (b.t - a.t).max(1e-6);
                let k = ((t - a.t) / span).clamp(0.0, 1.0);
                let w = k * k * (3.0 - 2.0 * k);
                return Some(a.value + (b.value - a.value) * w);
            }
        }
        Some(last.value)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Timeline {
    #[serde(default = "default_duration")]
    pub duration: f32,
    #[serde(default)]
    pub tracks: Vec<TimelineTrack>,
}

impl Default for Timeline {
    fn default() -> Self {
        Self {
            duration: default_duration(),
            tracks: Vec::new(),
        }
    }
}

impl Timeline {
    /// Sample every track at `time` (wrapped into 0..duration when looping).
    pub fn sample(&self, time: f32, looping: bool) -> BTreeMap<String, f32> {
        let d = self.duration.max(0.001);
        let t = if looping { time.rem_euclid(d) } else { time.clamp(0.0, d) };
        let mut out = BTreeMap::new();
        for track in &self.tracks {
            if let Some(v) = track.sample(t) {
                out.insert(track.target.clone(), v);
            }
        }
        out
    }
}

/// Split a timeline target into its parts.
pub fn parse_timeline_target(target: &str) -> Option<(&str, &str, &str)> {
    let parts: Vec<&str> = target.split(':').collect();
    match parts.as_slice() {
        ["layer", layer, prop] => Some(("layer", layer, prop)),
        ["post", prop] => Some(("post", "", prop)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_and_eases() {
        let track = TimelineTrack {
            id: "t1".into(),
            target: "layer:bg:opacity".into(),
            label: String::new(),
            keys: vec![Keyframe { t: 0.0, value: 0.0 }, Keyframe { t: 2.0, value: 1.0 }],
        };
        assert_eq!(track.sample(-1.0), Some(0.0));
        assert_eq!(track.sample(3.0), Some(1.0));
        let mid = track.sample(1.0).unwrap();
        assert!((mid - 0.5).abs() < 1e-6);
        let quarter = track.sample(0.5).unwrap();
        assert!(quarter > 0.05 && quarter < 0.2, "smoothstep eases into the key");
    }

    #[test]
    fn timeline_loops() {
        let tl = Timeline {
            duration: 4.0,
            tracks: vec![TimelineTrack {
                id: "t".into(),
                target: "post:exposure".into(),
                label: String::new(),
                keys: vec![Keyframe { t: 0.0, value: 0.5 }, Keyframe { t: 4.0, value: 1.5 }],
            }],
        };
        assert_eq!(tl.sample(0.0, true).get("post:exposure"), Some(&0.5));
        assert_eq!(tl.sample(4.0, true).get("post:exposure"), Some(&0.5));
        assert_eq!(tl.sample(2.0, true).get("post:exposure"), Some(&1.0));
    }
}
