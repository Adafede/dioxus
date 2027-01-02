# mgf

[![AGPL-3.0
license](https://img.shields.io/badge/License-AGPL%203.0-blue.svg)](https://www.gnu.org/licenses/agpl-3.0.html)
[![CI](https://github.com/Adafede/dioxus/actions/workflows/ci.yml/badge.svg)](https://github.com/Adafede/dioxus/actions/workflows/ci.yml)

Streaming MGF (`Mascot Generic Format`), NIST MSP ([`MspLineParser`]), and mzML
1.1 ([`read_mzml`]) spectrum readers producing uniform [`MgfBlock`] records.

## Parsing Invariants & Safety Bounds

- **MGF (`MgfLineParser`)**: line-by-line `BEGIN IONS ... END IONS` state
  machine with first-line UTF-8 BOM stripping, case-insensitive header keys, and
  finite positive-`m/z` peak validation.
- **MSP (`MspLineParser`)**: zero-allocation `[u8; 32]` stack key normalisation
  and retention-time parsing with attached units (for example `"12.5s"` and
  `"1.5min"`).
- **mzML (`MzmlReader`)**: separates `Event::Start` from `Event::Empty` so
  self-closing tags cannot corrupt the XML stack, defers `MS:1000041` charge
  sign application until `<scanList>` polarity is finalized in `into_block()`,
  compacts base64 in place, and caps zlib inflation at 256 MiB via
  `decompress_to_vec_zlib_with_limit`.

## Complexity & Memory Layout

Line-oriented parsers run in `O(bytes)` time and hold only the current spectrum
block in memory; mzML processes one `<spectrum>` element at a time.

## Example

```rust
use mgf::MgfLineParser;

let mut parser = MgfLineParser::new();
let mut blocks = Vec::new();
for line in ["BEGIN IONS", "PEPMASS=400.25 1000.0", "150.1 50.0", "END IONS"] {
    if let Some(block) = parser.push_line(line) {
        blocks.push(block);
    }
}
assert_eq!(blocks.len(), 1);
assert_eq!(blocks[0].header.effective_precursor_mz(), Some(400.25));
assert_eq!(blocks[0].peaks.len(), 1);
```

## License

`AGPL-3.0-only` --- see
[`LICENSE`](https://github.com/Adafede/dioxus/blob/main/LICENSE) for details.
