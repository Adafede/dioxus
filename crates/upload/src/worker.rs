// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Page side of a module Web Worker that answers byte requests.
//!
//! The worker script, served next to `index.html`, imports the page's own
//! module (passed as `?module=`), whose `main` returns at once without a
//! `window`, and calls that module's `#[wasm_bindgen]` exports. Its first
//! message is `{fatal}` when it cannot start, or a ready message whose other
//! fields the page can read with [`ByteWorker::ready_text`]. It then answers
//! each `{id, request}` with `{id, response}` or `{id, error}`.
//!
//! Each request carries an id and one `onmessage` handler resolves the
//! request with that id, so a request that replaced a running one cannot
//! receive the older one's reply.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use js_sys::{Function, Object, Promise, Reflect, Uint8Array};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{MessageEvent, Url, Worker, WorkerOptions, WorkerType};

type Pending = Rc<RefCell<HashMap<u32, (Function, Function)>>>;
type Started = Result<Rc<ByteWorker>, String>;

thread_local! {
    /// Outcome of the first start of each script on this page.
    static SHARED: RefCell<HashMap<String, Started>> = RefCell::new(HashMap::new());
}
type OnMessage = Closure<dyn FnMut(MessageEvent)>;
type OnError = Closure<dyn FnMut(JsValue)>;

/// A started worker.
pub struct ByteWorker {
    worker: Worker,
    next_id: Cell<u32>,
    pending: Pending,
    ready: JsValue,
    _on_message: OnMessage,
    _on_error: OnError,
}

fn js_err(err: &JsValue) -> String {
    err.as_string().unwrap_or_else(|| format!("{err:?}"))
}

fn get(obj: &JsValue, key: &str) -> JsValue {
    Reflect::get(obj, &JsValue::from_str(key)).unwrap_or(JsValue::UNDEFINED)
}

fn document() -> Result<web_sys::Document, String> {
    web_sys::window()
        .and_then(|w| w.document())
        .ok_or_else(|| "no document".to_owned())
}

/// URL of the module the page was started from.
fn module_url(document: &web_sys::Document, base: &str) -> Result<String, String> {
    let script = document
        .query_selector("script[type=module][src]")
        .map_err(|err| js_err(&err))?
        .ok_or_else(|| "no module script".to_owned())?;
    let src = script
        .get_attribute("src")
        .ok_or_else(|| "module script has no src".to_owned())?;
    Ok(Url::new_with_base(&src, base)
        .map_err(|err| js_err(&err))?
        .href())
}

/// Resolves with the worker's first message, or with `undefined` after
/// `timeout_ms`.
fn first_message(worker: &Worker, timeout_ms: i32) -> Promise {
    Promise::new(&mut |resolve, reject| {
        worker.set_onmessage(Some(&resolve));
        worker.set_onerror(Some(&reject));
        if let Some(window) = web_sys::window() {
            drop(
                window.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, timeout_ms),
            );
        }
    })
}

/// Handlers that settle the pending request named by each reply's `id`.
fn dispatchers(pending: &Pending) -> (OnMessage, OnError) {
    let on_reply = Rc::clone(pending);
    let on_message = Closure::new(move |event: MessageEvent| {
        let data = event.data();
        let Some(id) = get(&data, "id").as_f64() else {
            return;
        };
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "ids are u32 values the page assigned"
        )]
        let id = id as u32;
        if let Some((resolve, _)) = on_reply.borrow_mut().remove(&id) {
            drop(resolve.call1(&JsValue::NULL, &data));
        }
    });
    let on_failure = Rc::clone(pending);
    let on_error = Closure::new(move |err: JsValue| {
        for (_, (_, reject)) in on_failure.borrow_mut().drain() {
            drop(reject.call1(&JsValue::NULL, &err));
        }
    });
    (on_message, on_error)
}

impl std::fmt::Debug for ByteWorker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ByteWorker")
            .field("next_id", &self.next_id.get())
            .field("pending", &self.pending.borrow().len())
            .finish_non_exhaustive()
    }
}

impl ByteWorker {
    /// Starts `script`, a path relative to the page, as a module worker and
    /// waits up to `timeout_ms` for its first message.
    ///
    /// # Errors
    ///
    /// Returns why the worker did not start: no module script on the page,
    /// a load error, a `{fatal}` message or no message in time.
    pub async fn start(script: &str, timeout_ms: i32) -> Result<Self, String> {
        let document = document()?;
        let base = document
            .base_uri()
            .map_err(|err| js_err(&err))?
            .ok_or_else(|| "no base URI".to_owned())?;
        let module = module_url(&document, &base)?;
        let url = Url::new_with_base(script, &base).map_err(|err| js_err(&err))?;
        url.search_params().set("module", &module);
        let options = WorkerOptions::new();
        options.set_type(WorkerType::Module);
        let worker = Worker::new_with_options(&url.href(), &options).map_err(|err| js_err(&err))?;
        let first = JsFuture::from(first_message(&worker, timeout_ms))
            .await
            .map_err(|err| format!("worker failed to start: {}", js_err(&err)))?;
        let Some(event) = first.dyn_ref::<MessageEvent>() else {
            worker.terminate();
            return Err("worker did not start in time".to_owned());
        };
        let ready = event.data();
        let fatal = get(&ready, "fatal");
        if !fatal.is_undefined() {
            worker.terminate();
            return Err(js_err(&fatal));
        }
        let pending = Pending::default();
        let (on_message, on_error) = dispatchers(&pending);
        worker.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
        worker.set_onerror(Some(on_error.as_ref().unchecked_ref()));
        Ok(Self {
            worker,
            next_id: Cell::new(0),
            pending,
            ready,
            _on_message: on_message,
            _on_error: on_error,
        })
    }

    /// The page's worker for `script`, started on first use; later calls get
    /// the same worker, or the same reason there is none.
    ///
    /// # Errors
    ///
    /// Returns why the worker did not start, as [`ByteWorker::start`].
    pub async fn shared(script: &str, timeout_ms: i32) -> Started {
        if let Some(cached) = SHARED.with(|slot| slot.borrow().get(script).cloned()) {
            return cached;
        }
        let started = Self::start(script, timeout_ms).await.map(Rc::new);
        SHARED.with(|slot| slot.borrow_mut().insert(script.to_owned(), started.clone()));
        started
    }

    /// A string field of the worker's ready message, such as why an optional
    /// asset did not load.
    #[must_use]
    pub fn ready_text(&self, key: &str) -> Option<String> {
        get(&self.ready, key).as_string()
    }

    /// Sends `request` and returns the worker's response bytes.
    ///
    /// # Errors
    ///
    /// Returns the worker's error message, or why the message could not be
    /// sent or answered.
    pub async fn request(&self, request: &[u8]) -> Result<Vec<u8>, String> {
        let id = self.next_id.get().wrapping_add(1);
        self.next_id.set(id);
        let bytes = Uint8Array::from(request);
        let message = Object::new();
        Reflect::set(&message, &"id".into(), &id.into()).map_err(|err| js_err(&err))?;
        Reflect::set(&message, &"request".into(), &bytes).map_err(|err| js_err(&err))?;
        let reply = Promise::new(&mut |resolve, reject| {
            self.pending.borrow_mut().insert(id, (resolve, reject));
        });
        let transfer = js_sys::Array::of1(&bytes.buffer());
        self.worker
            .post_message_with_transfer(&message, &transfer)
            .inspect_err(|_| {
                self.pending.borrow_mut().remove(&id);
            })
            .map_err(|err| js_err(&err))?;
        let data = JsFuture::from(reply)
            .await
            .map_err(|err| format!("worker error: {}", js_err(&err)))?;
        let error = get(&data, "error");
        if !error.is_undefined() {
            return Err(js_err(&error));
        }
        get(&data, "response")
            .dyn_into::<Uint8Array>()
            .map(|response| response.to_vec())
            .map_err(|_| "worker sent no response bytes".to_owned())
    }
}
