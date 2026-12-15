//! Your look to the server (the Character painter, `players.looks`).

use dwell_models::paint::Paint;
use dwell_protocol::Message;

use super::*;

impl<S: Scene> Game<S> {
    /// Whether the server takes looks; yours goes as soon as it does.
    pub fn set_looks_synced(&mut self, on: bool) {
        self.looks.synced = on;
        self.flush_look();
    }

    /// Your paint (None: the model's own colours), drawn on your body and sent to the server.
    pub fn set_own_look(&mut self, paint: Option<Paint>) {
        self.looks.set_own(paint);
        self.flush_look();
    }

    fn flush_look(&mut self) {
        if !self.looks.synced || !self.looks.dirty {
            return;
        }
        self.looks.dirty = false;
        let look = self
            .looks
            .own()
            .map_or_else(dwell_protocol::looks::PlayerLook::default, |(_, p)| {
                crate::looks::look_of(p)
            });
        self.outbox
            .borrow_mut()
            .push(Send::Control(Message::Looks(vec![look])));
    }
}
