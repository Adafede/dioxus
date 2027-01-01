// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the cxsmiles-yoga project

//! Clipboard button component and wasm32 async copy helpers.

use std::sync::Arc;

use dioxus::prelude::*;
use ui::{ColorScheme, Radius, StyleBuilder, Typography};

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    all(not(target_arch = "wasm32"), not(test)),
    expect(
        dead_code,
        reason = "Copied and Failed states are only constructed on wasm32"
    )
)]
enum CopyState {
    Idle,
    Copied,
    Failed,
}

const fn copy_label(state: CopyState) -> &'static str {
    match state {
        CopyState::Idle => "Copy",
        CopyState::Copied => "Copied!",
        CopyState::Failed => "Unavailable",
    }
}

#[cfg(target_arch = "wasm32")]
fn trigger_copy(text: &str, mut copy_seq: Signal<u64>, mut copy_state: Signal<CopyState>) {
    let owned = text.to_string();
    let seq = copy_seq.with_mut(|n| {
        *n = n.wrapping_add(1);
        *n
    });
    spawn(async move {
        let mut eval = dioxus::document::eval(
            "const text = await dioxus.recv(); \
             if (!navigator.clipboard || typeof navigator.clipboard.writeText !== 'function') { \
                 dioxus.send(false); return; \
             } \
             try { \
                 await navigator.clipboard.writeText(text); \
                 dioxus.send(true); \
             } catch { \
                 dioxus.send(false); \
             }",
        );
        let ok = eval.send(owned).is_ok() && matches!(eval.recv::<bool>().await, Ok(true));
        if *copy_seq.read() != seq {
            return;
        }
        copy_state.set(if ok {
            CopyState::Copied
        } else {
            CopyState::Failed
        });
        gloo_timers::future::TimeoutFuture::new(1200).await;
        if *copy_seq.read() == seq {
            copy_state.set(CopyState::Idle);
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn trigger_copy(_text: &str, _copy_seq: Signal<u64>, mut copy_state: Signal<CopyState>) {
    copy_state.set(CopyState::Idle);
}

#[derive(Props, Clone, PartialEq, Debug)]
pub(super) struct CopyCellProps {
    pub(super) text: Arc<str>,
    pub(super) aria_label: &'static str,
}

/// Small "Copy" button that feature-detects `navigator.clipboard` and flashes feedback on wasm32.
#[component]
pub(super) fn CopyCell(props: CopyCellProps) -> Element {
    let copy_state = use_signal(|| CopyState::Idle);
    let copy_seq = use_signal(|| 0u64);
    let text = props.text;
    let light = ColorScheme::LIGHT;
    let btn_style = StyleBuilder::new()
        .background_color(light.surface)
        .color(light.text)
        .property_fmt("border", format_args!("1px solid {}", light.border))
        .border_radius(Radius::SM)
        .padding("4px 12px")
        .font_size(Typography::UI)
        .font_weight("500")
        .cursor("pointer")
        .build();
    let label = copy_label(*copy_state.read());
    rsx! {
        button {
            r#type: "button",
            aria_label: props.aria_label,
            onclick: move |_| trigger_copy(&text, copy_seq, copy_state),
            style: btn_style,
            "{label}"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CopyState, copy_label};

    #[test]
    fn copy_labels_cover_idle_copied_and_failed_states() {
        assert_eq!(copy_label(CopyState::Idle), "Copy");
        assert_eq!(copy_label(CopyState::Copied), "Copied!");
        assert_eq!(copy_label(CopyState::Failed), "Unavailable");
    }
}
