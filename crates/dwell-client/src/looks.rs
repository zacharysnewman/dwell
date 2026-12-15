//! Players' looks on the client (the Character painter, docs/CHARACTERS.md §9.4): the paint of each
//! other player (from the server's `Looks`) and your own, as the renderer draws them.

use dwell_models::paint::{PAINT_SLOTS, Paint};
use dwell_protocol::looks::PlayerLook;
use dwell_world::hash::HashMap;

/// A look as paint, if it fits the player model (its face count and ramps).
pub fn paint_of(look: &PlayerLook) -> Option<Paint> {
    let (_, model) = dwell_models::model(dwell_models::PLAYER)?;
    if look.slots.len() != PAINT_SLOTS {
        return None;
    }
    let p = Paint {
        slots: std::array::from_fn(|k| look.slots[k].clone()),
        faces: look.faces.clone(),
    };
    p.fits(model).then_some(p)
}

/// A paint as a look to send.
pub fn look_of(paint: &Paint) -> PlayerLook {
    PlayerLook {
        player_id: 0,
        slots: paint.slots.to_vec(),
        faces: paint.faces.clone(),
    }
}

/// A paint for the device's store: `{"slots": [...], "faces": "<slot digits>"}`.
pub fn to_json(paint: &Paint) -> serde_json::Value {
    let faces: String = paint.faces.iter().map(|&f| char::from(b'0' + f)).collect();
    serde_json::json!({ "slots": paint.slots, "faces": faces })
}

/// A stored paint back, if it fits the player model.
pub fn from_json(v: &serde_json::Value) -> Option<Paint> {
    let slots: Vec<String> = v["slots"]
        .as_array()?
        .iter()
        .map(|s| s.as_str().map(str::to_string))
        .collect::<Option<_>>()?;
    let faces = v["faces"]
        .as_str()?
        .bytes()
        .map(|b| b.checked_sub(b'0'))
        .collect::<Option<Vec<u8>>>()?;
    paint_of(&PlayerLook {
        player_id: 0,
        slots,
        faces,
    })
}

/// A paint's key: the renderer keeps one mesh a distinct paint.
pub fn key_of(paint: &Paint) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    paint.slots.hash(&mut h);
    paint.faces.hash(&mut h);
    h.finish() | 1
}

#[derive(Default)]
pub struct Looks {
    /// Others' paint by player id, with its key.
    others: HashMap<u16, (u64, std::sync::Arc<Paint>)>,
    /// Your own paint (None: the model's own colours).
    own: Option<(u64, std::sync::Arc<Paint>)>,
    /// The server takes looks (`players.looks`).
    pub synced: bool,
    /// Yours changed since it last went.
    pub dirty: bool,
    /// Changed since the renderer last had them.
    pub drawn_dirty: bool,
}

impl Looks {
    /// The server's looks: each replaces that player's (an empty or unfitting one clears it).
    pub fn apply(&mut self, list: Vec<PlayerLook>) {
        self.drawn_dirty = true;
        for l in list {
            match paint_of(&l) {
                Some(p) => {
                    self.others
                        .insert(l.player_id, (key_of(&p), std::sync::Arc::new(p)));
                }
                None => {
                    self.others.remove(&l.player_id);
                }
            }
        }
    }

    /// Your own paint (None: the model's colours); sent once the server takes looks.
    pub fn set_own(&mut self, paint: Option<Paint>) {
        self.own = paint.map(|p| (key_of(&p), std::sync::Arc::new(p)));
        self.dirty = true;
        self.drawn_dirty = true;
    }

    pub fn own(&self) -> Option<&(u64, std::sync::Arc<Paint>)> {
        self.own.as_ref()
    }

    pub fn of(&self, player_id: u16) -> Option<&(u64, std::sync::Arc<Paint>)> {
        self.others.get(&player_id)
    }

    /// Each other player's paint key.
    pub fn by_player(&self) -> impl Iterator<Item = (u16, u64)> + '_ {
        self.others.iter().map(|(&id, (k, _))| (id, *k))
    }

    /// The paint key each drawn player's body takes, by player id: every other player's, and
    /// yours under `own_id` (your whole body at the helm or defeated is drawn as a player; the
    /// server never sends your own look back).
    pub fn player_keys(&self, own_id: u16) -> impl Iterator<Item = (u16, u64)> + '_ {
        self.by_player()
            .filter(move |&(id, _)| id != own_id)
            .chain(self.own.as_ref().map(|(k, _)| (own_id, *k)))
    }

    /// Every paint drawn now (others' and yours), by key.
    pub fn paints(&self) -> impl Iterator<Item = &(u64, std::sync::Arc<Paint>)> {
        self.others.values().chain(self.own.iter())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_that_fits_is_paint_and_one_that_doesnt_clears() {
        // face-a-only: model space, no face frame.
        let (data, model) = dwell_models::model(dwell_models::PLAYER).unwrap();
        let paint = dwell_models::paint::default_paint(data, model);
        let mut look = look_of(&paint);
        look.player_id = 4;
        let mut looks = Looks::default();
        looks.apply(vec![look.clone()]);
        assert_eq!(looks.of(4).map(|(_, p)| &**p), Some(&paint));
        // Another build's model (a different face count) or an unknown ramp: drawn as the model.
        let mut short = look.clone();
        short.faces.pop();
        looks.apply(vec![short]);
        assert!(looks.of(4).is_none());
        looks.apply(vec![look.clone()]);
        look.slots[2] = "no_such".into();
        looks.apply(vec![look]);
        assert!(looks.of(4).is_none());
        // BUGS.md #260: your own whole body (the helm's third person, defeated) takes your paint,
        // as your first-person arms and body do.
        let mut mine = paint.clone();
        mine.faces[0] = (mine.faces[0] + 1) % PAINT_SLOTS as u8;
        looks.set_own(Some(mine.clone()));
        let keys: HashMap<u16, u64> = looks.player_keys(9).collect();
        assert_eq!(keys.get(&9), Some(&key_of(&mine)));
        assert!(!keys.contains_key(&4), "4's look was cleared above");
        // The device's store keeps it as JSON and reads it back.
        assert_eq!(from_json(&to_json(&paint)), Some(paint));
        assert_eq!(
            from_json(&serde_json::json!({"slots": [], "faces": "0"})),
            None
        );
    }
}
