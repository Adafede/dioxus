// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project

//! Page side of the classification worker (`public/lipid_worker.js`).
//!
//! The worker is started once per page. Each request carries an id, and one
//! `onmessage` handler resolves the request with that id, so an upload that
//! replaces a running one cannot receive its replies. When the worker cannot
//! start, callers classify on the page instead.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use js_sys::{Function, Object, Promise, Reflect, Uint8Array};
use lipid_core::{SpectrumBlock, apply_response, encode_request};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{MessageEvent, Url, Worker, WorkerOptions, WorkerType};

/// Script served next to `index.html`.
const WORKER_SCRIPT: &str = "lipid_worker.js";
/// How long the worker may take to load the module and the index.
const START_TIMEOUT_MS: i32 = 30_000;

type Pending = Rc<RefCell<HashMap<u32, (Function, Function)>>>;
type OnMessage = Closure<dyn FnMut(MessageEvent)>;
type OnError = Closure<dyn FnMut(JsValue)>;

/// A started worker and how its index load went.
pub(super) struct ClassifyWorker {
    worker: Worker,
    next_id: RefCell<u32>,
    pending: Pending,
    _on_message: OnMessage,
    _on_error: OnError,
    /// Why the worker has no LMSD index; `None` when it loaded.
    pub(super) index_error: Option<String>,
}

thread_local! {
    /// `None` until the first start attempt.
    static WORKER: RefCell<Option<Result<Rc<ClassifyWorker>, String>>> = const { RefCell::new(None) };
}

fn js_err(err: &JsValue) -> String {
    err.as_string().unwrap_or_else(|| format!("{err:?}"))
}

fn get(obj: &JsValue, key: &str) -> JsValue {
    Reflect::get(obj, &JsValue::from_str(key)).unwrap_or(JsValue::UNDEFINED)
}

/// URL of the module the page was started from.
fn module_url() -> Result<String, String> {
    let document = web_sys::window()
        .and_then(|w| w.document())
        .ok_or_else(|| "no document".to_owned())?;
    let script = document
        .query_selector("script[type=module][src]")
        .map_err(|err| js_err(&err))?
        .ok_or_else(|| "no module script".to_owned())?;
    let src = script
        .get_attribute("src")
        .ok_or_else(|| "module script has no src".to_owned())?;
    let base = document.base_uri().map_err(|err| js_err(&err))?;
    let base = base.ok_or_else(|| "no base URI".to_owned())?;
    Ok(Url::new_with_base(&src, &base)
        .map_err(|err| js_err(&err))?
        .href())
}

/// Resolves with the worker's first message, or with `undefined` after
/// [`START_TIMEOUT_MS`].
fn first_message(worker: &Worker) -> Promise {
    Promise::new(&mut |resolve, reject| {
        worker.set_onmessage(Some(&resolve));
        worker.set_onerror(Some(&reject));
        if let Some(window) = web_sys::window() {
            drop(
                window.set_timeout_with_callback_and_timeout_and_arguments_0(
                    &resolve,
                    START_TIMEOUT_MS,
                ),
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

#[expect(
    clippy::future_not_send,
    reason = "wasm32 single-threaded runtime captures JsFuture"
)]
async fn start() -> Result<ClassifyWorker, String> {
    let module = module_url()?;
    let base = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.base_uri().ok().flatten())
        .ok_or_else(|| "no base URI".to_owned())?;
    let url = Url::new_with_base(WORKER_SCRIPT, &base).map_err(|err| js_err(&err))?;
    url.search_params().set("module", &module);
    let options = WorkerOptions::new();
    options.set_type(WorkerType::Module);
    let worker = Worker::new_with_options(&url.href(), &options).map_err(|err| js_err(&err))?;
    let first = JsFuture::from(first_message(&worker))
        .await
        .map_err(|err| format!("worker failed to start: {}", js_err(&err)))?;
    let Some(event) = first.dyn_ref::<MessageEvent>() else {
        worker.terminate();
        return Err("worker did not start in time".to_owned());
    };
    let data = event.data();
    let fatal = get(&data, "fatal");
    if !fatal.is_undefined() {
        worker.terminate();
        return Err(js_err(&fatal));
    }
    let pending = Pending::default();
    let (on_message, on_error) = dispatchers(&pending);
    worker.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
    worker.set_onerror(Some(on_error.as_ref().unchecked_ref()));
    Ok(ClassifyWorker {
        worker,
        next_id: RefCell::new(0),
        pending,
        _on_message: on_message,
        _on_error: on_error,
        index_error: get(&data, "indexError").as_string(),
    })
}

/// The page's worker, started on first use; the error says why there is none.
#[expect(
    clippy::future_not_send,
    reason = "wasm32 single-threaded runtime captures JsFuture"
)]
pub(super) async fn classify_worker() -> Result<Rc<ClassifyWorker>, String> {
    if let Some(cached) = WORKER.with(|slot| slot.borrow().clone()) {
        return cached;
    }
    let started = start().await.map(Rc::new);
    WORKER.with(|slot| *slot.borrow_mut() = Some(started.clone()));
    started
}

impl ClassifyWorker {
    /// Classifies `blocks` in the worker and writes the results into them.
    #[expect(
        clippy::future_not_send,
        reason = "wasm32 single-threaded runtime captures JsFuture"
    )]
    pub(super) async fn classify(&self, blocks: &mut [SpectrumBlock]) -> Result<(), String> {
        let id = {
            let mut next = self.next_id.borrow_mut();
            *next = next.wrapping_add(1);
            *next
        };
        let request = Uint8Array::from(encode_request(blocks).as_slice());
        let message = Object::new();
        Reflect::set(&message, &"id".into(), &id.into()).map_err(|err| js_err(&err))?;
        Reflect::set(&message, &"request".into(), &request).map_err(|err| js_err(&err))?;
        let reply = Promise::new(&mut |resolve, reject| {
            self.pending.borrow_mut().insert(id, (resolve, reject));
        });
        let transfer = js_sys::Array::of1(&request.buffer());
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
        let response = get(&data, "response")
            .dyn_into::<Uint8Array>()
            .map_err(|_| "worker sent no response bytes".to_owned())?;
        apply_response(blocks, &response.to_vec()).map_err(|err| err.to_string())
    }
}
