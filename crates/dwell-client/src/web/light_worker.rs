//! The page's light worker (owner, 2026-12-01: "Light worker"; `dwell_world::light_remote`): a job
//! worker the page starts with `{ t: 'light', maps }` (client/src/engine/jobWorker.ts) runs the
//! flood light ([`LightWorker`]) on the batches the page's light sends (`Game::take_light_in`) and
//! answers with the chunks' new light (`Game::light_in`), transferred buffers each way.
//! [`LightLink`] is the page's end.

use std::cell::RefCell;
use std::rc::Rc;

use dwell_world::light_remote::{LightCore, decode_in, encode_out};
use js_sys::{Array, Object, Reflect, Uint8Array};
use wasm_bindgen::prelude::*;
use web_sys::{MessageEvent, Worker};

/// The flood light in its worker.
#[wasm_bindgen]
pub struct LightWorker {
    core: LightCore,
}

#[wasm_bindgen]
impl LightWorker {
    #[wasm_bindgen(constructor)]
    #[allow(clippy::new_without_default)]
    pub fn new() -> LightWorker {
        LightWorker {
            core: LightCore::new(Box::new(crate::game::sky_test_of_key)),
        }
    }

    /// A batch from the page; false if it can't be read.
    pub fn receive(&mut self, bytes: &[u8]) -> bool {
        match decode_in(bytes) {
            Some(batch) => {
                self.core.apply(batch);
                true
            }
            None => false,
        }
    }

    /// The answer to what was received since the last (empty: nothing changed).
    pub fn work(&mut self) -> Vec<u8> {
        let out = self.core.take_out();
        if out.is_empty() {
            Vec::new()
        } else {
            encode_out(&out)
        }
    }
}

/// The page's end of its light worker.
pub struct LightLink {
    worker: Worker,
    inbox: Rc<RefCell<Vec<Vec<u8>>>>,
    _onmessage: Closure<dyn FnMut(MessageEvent)>,
}

impl LightLink {
    /// Starts a light worker with `make_worker` (the job worker script), its world maps first.
    pub fn new(make_worker: &js_sys::Function, maps: &[Uint8Array]) -> Result<Self, JsValue> {
        let worker: Worker = make_worker.call0(&JsValue::NULL)?.dyn_into()?;
        let inbox: Rc<RefCell<Vec<Vec<u8>>>> = Rc::default();
        let sink = inbox.clone();
        let onmessage = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
            let data = e.data();
            if data.is_instance_of::<js_sys::ArrayBuffer>() {
                sink.borrow_mut().push(Uint8Array::new(&data).to_vec());
            }
        });
        worker.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));
        let init = Object::new();
        Reflect::set(&init, &"t".into(), &"light".into())?;
        let list = Array::new();
        for m in maps {
            list.push(&m.slice(0, m.length()));
        }
        Reflect::set(&init, &"maps".into(), &list)?;
        worker.post_message(&init)?;
        Ok(Self {
            worker,
            inbox,
            _onmessage: onmessage,
        })
    }

    /// Sends a batch (transferred).
    pub fn send(&self, bytes: &[u8]) {
        let buffer = Uint8Array::from(bytes).buffer();
        let _ = self
            .worker
            .post_message_with_transfer(&buffer, &Array::of1(&buffer));
    }

    /// The answers come since the last call.
    pub fn take(&self) -> Vec<Vec<u8>> {
        std::mem::take(&mut *self.inbox.borrow_mut())
    }
}

impl Drop for LightLink {
    fn drop(&mut self) {
        self.worker.terminate();
    }
}
