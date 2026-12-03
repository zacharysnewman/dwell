//! A scene's springs and sinks turned up or down from the panel over them (owner, 2026-12-03:
//! "When within 10m of a water source block can you render an interactable overlay (up/down
//! arrows, with a number representing water output) that allows you to adjust water output";
//! creative only, springs and sinks, doubling and halving, for the session). The list goes to every
//! client with the `water.springs` capability (`Message::Springs`), again when one changes; a
//! `SpringAdjust` from a player within `FLOW.spring_reach_m` of the spring, where the world's mode
//! has the `springs` ability, doubles or halves its rate and gives the water the new list.

use dwell_protocol::capability_names::WATER_SPRINGS;
use dwell_protocol::modes::Ability;
use dwell_protocol::{Channel, Message, SpringEntry};
use dwell_world::flow::FLOW;

use super::{Server, SessionId, WaterIn};

/// A spring's rate (m³/s) one press up or down: off (0), then `min` up to `max`, doubling.
pub fn spring_step(rate: f64, up: bool) -> f64 {
    let (min, max) = (FLOW.spring_min_m3s, FLOW.spring_max_m3s);
    if up {
        if rate < min {
            min
        } else {
            (rate * 2.0).min(max)
        }
    } else if rate / 2.0 < min {
        0.0
    } else {
        rate / 2.0
    }
}

/// A sink's drain one press up or down (None: drains everything): up doubles, past `max` to
/// everything; down from everything to `max`, then halving to at least `min`.
pub fn sink_step(drain: Option<f64>, up: bool) -> Option<f64> {
    let (min, max) = (FLOW.spring_min_m3s, FLOW.spring_max_m3s);
    match (drain, up) {
        (None, true) => None,
        (None, false) => Some(max),
        (Some(d), true) if d * 2.0 > max => None,
        (Some(d), true) => Some(d * 2.0),
        (Some(d), false) => Some((d / 2.0).max(min)),
    }
}

impl Server {
    /// The world's scene springs and sinks in order (by scene name, then the scene's order).
    pub fn springs(&self) -> Vec<SpringEntry> {
        self.water_link
            .sources
            .values()
            .flatten()
            .map(|s| {
                let (sink, rate) = match s.rate {
                    Some(q) if q < 0.0 => (true, -q as f32),
                    Some(q) => (false, q as f32),
                    None => (true, f32::NAN),
                };
                SpringEntry {
                    sink,
                    at: s.f.point([s.at[0], s.top_m, s.at[1]]),
                    rate,
                }
            })
            .collect()
    }

    /// The list to every client with the capability (the join's, then each change's).
    pub(super) fn send_springs(&mut self, only: Option<SessionId>) {
        let list = Message::Springs(self.springs());
        let ids: Vec<SessionId> = self
            .sessions
            .iter()
            .filter(|(id, s)| only.is_none_or(|o| o == **id) && s.capabilities.has(WATER_SPRINGS))
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            self.send_reliable(id, &list, Channel::World);
        }
    }

    /// Spring or sink `index` turned `up` or down by session `id`'s player: within reach, where the
    /// mode allows it. True when it changed.
    pub(super) fn spring_adjust(&mut self, id: SessionId, index: u16, up: bool) -> bool {
        if !self.settings.allows(Ability::Springs) {
            return false;
        }
        let Some(feet) = self.player_of_session(id).and_then(|p| self.feet_of(p)) else {
            return false;
        };
        let Some(entry) = self.springs().get(usize::from(index)).copied() else {
            return false;
        };
        let d = (0..3)
            .map(|k| (entry.at[k] - feet[k]).powi(2))
            .sum::<f64>()
            .sqrt();
        // the panel stands over the spring; a body's height of slack
        if d > FLOW.spring_reach_m + 2.0 {
            return false;
        }
        let Some(source) = self
            .water_link
            .sources
            .values_mut()
            .flatten()
            .nth(usize::from(index))
        else {
            return false;
        };
        let before = source.rate;
        source.rate = match source.rate {
            Some(q) if q < 0.0 => sink_step(Some(-q), up).map(|d| -d),
            Some(q) => Some(spring_step(q, up)),
            None => sink_step(None, up).map(|d| -d),
        };
        if source.rate == before {
            return false;
        }
        let all = self
            .water_link
            .sources
            .values()
            .flatten()
            .copied()
            .collect();
        self.water_link.pending.push(WaterIn::Sources(all));
        self.send_springs(None);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // face-a-only: rates, no up or down.
    #[test]
    fn a_press_doubles_or_halves_between_off_and_the_cap() {
        let (min, max) = (FLOW.spring_min_m3s, FLOW.spring_max_m3s);
        assert_eq!(spring_step(0.0, true), min, "off, up: the least");
        assert_eq!(spring_step(min, false), 0.0, "the least, down: off");
        assert_eq!(spring_step(2.0, true), 4.0);
        assert_eq!(spring_step(2.0, false), 1.0);
        assert_eq!(spring_step(max, true), max, "capped");
        assert_eq!(
            sink_step(None, false),
            Some(max),
            "everything, down: the cap"
        );
        assert_eq!(sink_step(Some(max), true), None, "the cap, up: everything");
        assert_eq!(sink_step(Some(4.0), false), Some(2.0));
        assert_eq!(
            sink_step(Some(min), false),
            Some(min),
            "a sink stays at least the least"
        );
    }
}
