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
        let mut iter = self.keys.iter();
        let mut first = iter.next()?;
        let mut last = first;
        for key in iter {
            if key.t < first.t {
                first = key;
            }
            if key.t >= last.t {
                last = key;
            }
        }
        if t <= first.t {
            return Some(first.value);
        }
        if t >= last.t {
            return Some(last.value);
        }
        // Nearest keys on each side of `t`, matching a stable sort followed by
        // an adjacent-pair scan: after a duplicate group its last key is the
        // left anchor; at or before the group its first key is the anchor.
        let mut before: Option<&Keyframe> = None;
        let mut after: Option<&Keyframe> = None;
        for key in &self.keys {
            if key.t <= t {
                if before
                    .map(|b| key.t > b.t || (key.t == b.t && b.t < t))
                    .unwrap_or(true)
                {
                    before = Some(key);
                }
            } else if after.map(|a| key.t < a.t).unwrap_or(true) {
                after = Some(key);
            }
        }
        let (Some(a), Some(b)) = (before, after) else {
            return Some(last.value);
        };
        let span = (b.t - a.t).max(1e-6);
        let k = ((t - a.t) / span).clamp(0.0, 1.0);
        let w = k * k * (3.0 - 2.0 * k);
        Some(a.value + (b.value - a.value) * w)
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
    fn duplicate_and_unsorted_keys_keep_sorted_window_semantics() {
        let track = TimelineTrack {
            id: "dup".into(),
            target: "layer:bg:opacity".into(),
            label: String::new(),
            keys: vec![
                Keyframe { t: 10.0, value: 5.0 },
                Keyframe { t: 5.0, value: 1.0 },
                Keyframe { t: 0.0, value: 0.0 },
                Keyframe { t: 5.0, value: 3.0 },
            ],
        };
        // At the duplicate time the first key of the group is the anchor.
        let at5 = track.sample(5.0).unwrap();
        assert!((at5 - 1.0).abs() < 1e-6, "at 5: {at5}");
        // Past the duplicate time the last key of the group is the left anchor.
        let at7 = track.sample(7.0).unwrap();
        let w = 0.4_f32 * 0.4 * (3.0 - 2.0 * 0.4);
        let expect = 3.0 + (5.0 - 3.0) * w;
        assert!((at7 - expect).abs() < 1e-5, "at 7: {at7} vs {expect}");
        // Before the duplicate group the first key of the group is the right anchor.
        let at3 = track.sample(3.0).unwrap();
        let w3 = 0.6_f32 * 0.6 * (3.0 - 2.0 * 0.6);
        let expect3 = 0.0 + (1.0 - 0.0) * w3;
        assert!((at3 - expect3).abs() < 1e-5, "at 3: {at3} vs {expect3}");
        assert_eq!(track.sample(-1.0), Some(0.0));
        assert_eq!(track.sample(11.0), Some(5.0));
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
