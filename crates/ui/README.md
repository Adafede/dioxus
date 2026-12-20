# ui

[![AGPL-3.0
license](https://img.shields.io/badge/License-AGPL%203.0-blue.svg)](https://www.gnu.org/licenses/agpl-3.0.html)
[![CI](https://github.com/Adafede/dioxus/actions/workflows/ci.yml/badge.svg)](https://github.com/Adafede/dioxus/actions/workflows/ci.yml)

Unified UI design system for Dioxus applications.

Defines reusable components, light/dark [`ColorScheme`] palettes (`bg`,
`surface`, `border`, text, and status tokens), spacing and typography tokens,
and [`StyleBuilder`] utilities in Rust.

## Features

- **Theme tokens**: Light/dark palettes via `ColorScheme` (`bg`/`surface`/
  status tokens), `Theme`, `StyleBuilder`, `Spacing`, and `Typography`
- **Document head helper**: [`DocumentHead`] manages page metadata, theme setup,
  and JSON-LD directly from Rust
- **Accessible components**: Semantic HTML landmarks, keyboard navigation, and
  high-contrast light/dark palettes

## Example

```rust
use dioxus::prelude::*;
use ui::{Card, Footer, Header, Spacing, StyleBuilder};

fn app() -> Element {
    rsx! {
        Header {
            title: "My App".to_string(),
        }
        div { style: StyleBuilder::with_capacity(64).padding(Spacing::LG).build(),
            Card {
                title: "Content".to_string(),
                "Body text here"
            }
        }
        Footer {}
    }
}

let mut dom = VirtualDom::new(app);
dom.rebuild_in_place();
```

## License

`AGPL-3.0-only` --- see
[`LICENSE`](https://github.com/Adafede/dioxus/blob/main/LICENSE) for details.
