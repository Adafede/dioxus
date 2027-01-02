// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

//! Streaming reader for mzML 1.1 spectra.
//!
//! Each `<spectrum>` becomes one [`MgfBlock`]:
//!
//! - the title is the spectrum `id`;
//! - `ms level` (MS:1000511), polarity (MS:1000130 / MS:1000129), scan start
//!   time (MS:1000016, minutes or seconds) go to the header;
//! - the first selected ion's `m/z` (MS:1000744) and charge (MS:1000041) are
//!   the precursor;
//! - the `m/z` (MS:1000514) and intensity (MS:1000515) arrays are decoded
//!   from base64, 32- or 64-bit little-endian floats, uncompressed or zlib.
//!
//! A `<referenceableParamGroupRef>` stands for the parameters of the group it
//! names. Integer arrays, MS-Numpress and other compressions are reported as errors for that
//! spectrum, not silently skipped. Chromatograms are ignored.

use std::collections::HashMap;
use std::fmt;
use std::io::BufRead;

use base64::Engine as _;
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::types::{MgfBlock, MgfPeak};

/// An mzML input that could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MzmlError {
    /// The XML itself is malformed.
    Xml(String),
    /// A binary array is not valid base64 or zlib.
    Decode(String),
    /// A binary array uses an encoding this reader does not support.
    Unsupported(String),
}

impl fmt::Display for MzmlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Xml(m) => write!(f, "mzML XML error: {m}"),
            Self::Decode(m) => write!(f, "mzML binary array: {m}"),
            Self::Unsupported(m) => write!(f, "mzML encoding not supported: {m}"),
        }
    }
}

impl std::error::Error for MzmlError {}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ArrayKind {
    #[default]
    Other,
    Mz,
    Intensity,
}

#[derive(Debug, Default)]
struct ArrayState {
    kind: ArrayKind,
    double: bool,
    zlib: bool,
    unsupported: Option<String>,
    text: Vec<u8>,
}

const MAX_BINARY_BYTES: usize = 256 * 1024 * 1024;

#[derive(Debug, Default)]
struct SpectrumState {
    block: MgfBlock,
    in_selected_ion: bool,
    precursor_seen: bool,
    pending_charge: Option<String>,
    array: Option<ArrayState>,
    in_binary: bool,
    mz: Vec<f64>,
    intensity: Vec<f64>,
    error: Option<MzmlError>,
}

fn attribute(element: &BytesStart<'_>, name: &str) -> Option<String> {
    element
        .try_get_attribute(name)
        .ok()
        .flatten()
        .and_then(|a| {
            a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .ok()
                .map(std::borrow::Cow::into_owned)
        })
}

/// The attributes of one `<cvParam>` this reader looks at.
#[derive(Clone, Debug)]
struct CvParam {
    accession: String,
    value: String,
    name: Option<String>,
    unit: Option<String>,
}

impl CvParam {
    fn read(element: &BytesStart<'_>) -> Self {
        Self {
            accession: attribute(element, "accession").unwrap_or_default(),
            value: attribute(element, "value").unwrap_or_default(),
            name: attribute(element, "name"),
            unit: attribute(element, "unitAccession"),
        }
    }
}

fn decode_array(mut array: ArrayState) -> Result<Vec<f64>, MzmlError> {
    if let Some(name) = array.unsupported {
        return Err(MzmlError::Unsupported(name));
    }
    array.text.retain(|b| !b.is_ascii_whitespace());
    let raw = base64::engine::general_purpose::STANDARD
        .decode(&array.text)
        .map_err(|e| MzmlError::Decode(e.to_string()))?;
    let bytes = if array.zlib {
        miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&raw, MAX_BINARY_BYTES)
            .map_err(|e| MzmlError::Decode(format!("zlib: {e:?}")))?
    } else {
        raw
    };
    let width = if array.double { 8 } else { 4 };
    if bytes.len() % width != 0 {
        return Err(MzmlError::Decode(format!(
            "{} bytes is not a whole number of {width}-byte values",
            bytes.len()
        )));
    }
    Ok(if array.double {
        bytes
            .as_chunks::<8>()
            .0
            .iter()
            .map(|c| f64::from_le_bytes(*c))
            .collect()
    } else {
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| f64::from(f32::from_le_bytes(*c)))
            .collect()
    })
}

impl SpectrumState {
    fn cv_param(&mut self, param: &CvParam) {
        let value = &param.value;
        if let Some(array) = self.array.as_mut() {
            match param.accession.as_bytes() {
                b"MS:1000514" => array.kind = ArrayKind::Mz,
                b"MS:1000515" => array.kind = ArrayKind::Intensity,
                b"MS:1000523" => array.double = true,
                b"MS:1000521" => array.double = false,
                b"MS:1000574" => array.zlib = true,
                _ if is_integer(param.accession.as_str())
                    || is_compression(param.accession.as_str()) =>
                {
                    array.unsupported = Some(
                        param
                            .name
                            .clone()
                            .unwrap_or_else(|| param.accession.clone()),
                    );
                }
                _ => {}
            }
            return;
        }
        let header = &mut self.block.header;
        match param.accession.as_bytes() {
            b"MS:1000511" => header.ms_level = value.parse().ok(),
            b"MS:1000130" => header.ion_mode = Some("positive".to_string()),
            b"MS:1000129" => header.ion_mode = Some("negative".to_string()),
            b"MS:1000016" => {
                let minutes = param.unit.as_deref() == Some("UO:0000031");
                header.rt_seconds = value
                    .parse::<f64>()
                    .ok()
                    .map(|t| if minutes { t * 60.0 } else { t });
            }
            b"MS:1000744" if self.in_selected_ion && !self.precursor_seen => {
                header.latest_precursor_mz = value.parse().ok();
            }
            b"MS:1000041" if self.in_selected_ion && !self.precursor_seen => {
                self.pending_charge = Some(value.clone());
            }
            _ => {}
        }
    }

    fn finish_array(&mut self) {
        let Some(array) = self.array.take() else {
            return;
        };
        let kind = array.kind;
        match decode_array(array) {
            Ok(values) => match kind {
                ArrayKind::Mz => self.mz = values,
                ArrayKind::Intensity => self.intensity = values,
                ArrayKind::Other => {}
            },
            Err(err) => {
                if kind != ArrayKind::Other {
                    self.error.get_or_insert(err);
                }
            }
        }
    }

    fn into_block(mut self) -> Result<MgfBlock, MzmlError> {
        if let Some(err) = self.error {
            return Err(err);
        }
        if let Some(raw_charge) = self.pending_charge {
            let sign = match self.block.header.ion_mode.as_deref() {
                Some("negative") => "-",
                Some(_) => "+",
                None => "",
            };
            self.block.header.charge = Some(format!("{raw_charge}{sign}"));
        }
        if !self.intensity.is_empty() && self.intensity.len() != self.mz.len() {
            return Err(MzmlError::Decode(format!(
                "{} m/z values but {} intensities",
                self.mz.len(),
                self.intensity.len()
            )));
        }
        self.block.peaks = self
            .mz
            .iter()
            .enumerate()
            .filter(|(_, mz)| mz.is_finite() && **mz > 0.0)
            .map(|(i, &mz)| MgfPeak {
                mz,
                intensity: self.intensity.get(i).copied().filter(|v| v.is_finite()),
            })
            .collect();
        self.block.terminated = true;
        Ok(self.block)
    }
}

/// 32- and 64-bit integer array accessions; this reader decodes floats only.
fn is_integer(accession: &str) -> bool {
    matches!(accession, "MS:1000519" | "MS:1000522")
}

/// Compression and numeric-transform accessions of the PSI-MS vocabulary
/// other than "no compression" and zlib.
fn is_compression(accession: &str) -> bool {
    matches!(
        accession,
        "MS:1002312"
            | "MS:1002313"
            | "MS:1002314"
            | "MS:1002746"
            | "MS:1002747"
            | "MS:1002748"
            | "MS:1003088"
            | "MS:1003089"
            | "MS:1003090"
            | "MS:1003780"
            | "MS:1003781"
            | "MS:1003782"
            | "MS:1003783"
            | "MS:1003784"
            | "MS:1003785"
            | "MS:1003826"
    )
}

/// Iterator over the spectra of an mzML document.
pub struct MzmlReader<R: BufRead> {
    reader: Reader<R>,
    buf: Vec<u8>,
    index: usize,
    done: bool,
    /// Parameters of each `<referenceableParamGroup>`, by its `id`.
    groups: HashMap<String, Vec<CvParam>>,
    /// The group being read.
    open_group: Option<String>,
}

impl<R: BufRead> fmt::Debug for MzmlReader<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MzmlReader")
            .field("index", &self.index)
            .field("done", &self.done)
            .finish_non_exhaustive()
    }
}

/// Reads the spectra of the mzML document in `input`.
pub fn read_mzml<R: BufRead>(input: R) -> MzmlReader<R> {
    MzmlReader {
        reader: Reader::from_reader(input),
        buf: Vec::new(),
        index: 0,
        done: false,
        groups: HashMap::new(),
        open_group: None,
    }
}

fn apply_param_or_ref(
    groups: &HashMap<String, Vec<CvParam>>,
    state: &mut SpectrumState,
    tag: &str,
    e: &BytesStart<'_>,
) {
    match tag {
        "cvParam" => state.cv_param(&CvParam::read(e)),
        "referenceableParamGroupRef" => {
            let group = attribute(e, "ref").and_then(|id| groups.get(&id));
            for param in group.into_iter().flatten() {
                state.cv_param(param);
            }
        }
        _ => {}
    }
}

fn new_spectrum(index: &mut usize, e: &BytesStart<'_>) -> SpectrumState {
    *index += 1;
    let mut fresh = SpectrumState::default();
    fresh.block.index = *index;
    fresh.block.header.title = attribute(e, "id");
    fresh
}

impl<R: BufRead> MzmlReader<R> {
    fn next_spectrum(&mut self) -> Option<Result<MgfBlock, MzmlError>> {
        let mut state: Option<SpectrumState> = None;
        loop {
            self.buf.clear();
            let event = match self.reader.read_event_into(&mut self.buf) {
                Ok(event) => event,
                Err(err) => {
                    self.done = true;
                    return Some(Err(MzmlError::Xml(err.to_string())));
                }
            };
            match event {
                Event::Eof => {
                    self.done = true;
                    return None;
                }
                Event::Empty(e) => {
                    let name = e.local_name();
                    let tag = name.as_ref();
                    if tag == "spectrum" {
                        return Some(new_spectrum(&mut self.index, &e).into_block());
                    }
                    if let Some(s) = state.as_mut() {
                        apply_param_or_ref(&self.groups, s, tag, &e);
                    } else if tag == "cvParam"
                        && let Some(id) = &self.open_group
                    {
                        self.groups
                            .entry(id.clone())
                            .or_default()
                            .push(CvParam::read(&e));
                    }
                }
                Event::Start(e) => {
                    let name = e.local_name();
                    let tag = name.as_ref();
                    if tag == "spectrum" {
                        state = Some(new_spectrum(&mut self.index, &e));
                        continue;
                    }
                    if let Some(s) = state.as_mut() {
                        match tag {
                            "selectedIon" => s.in_selected_ion = true,
                            "binaryDataArray" => s.array = Some(ArrayState::default()),
                            "binary" => s.in_binary = true,
                            _ => apply_param_or_ref(&self.groups, s, tag, &e),
                        }
                    } else {
                        match tag {
                            "referenceableParamGroup" => {
                                self.open_group = attribute(&e, "id");
                            }
                            "cvParam" => {
                                if let Some(id) = &self.open_group {
                                    self.groups
                                        .entry(id.clone())
                                        .or_default()
                                        .push(CvParam::read(&e));
                                }
                            }
                            _ => {}
                        }
                    }
                }
                Event::Text(t) => {
                    if let Some(array) = state
                        .as_mut()
                        .filter(|s| s.in_binary)
                        .and_then(|s| s.array.as_mut())
                    {
                        array.text.extend_from_slice(t.as_bytes());
                    }
                }
                Event::End(e) => {
                    let name = e.local_name();
                    let Some(s) = state.as_mut() else {
                        if name.as_ref() == "referenceableParamGroup" {
                            self.open_group = None;
                        }
                        continue;
                    };
                    match name.as_ref() {
                        "selectedIon" => {
                            s.in_selected_ion = false;
                            s.precursor_seen = true;
                        }
                        "binary" => s.in_binary = false,
                        "binaryDataArray" => s.finish_array(),
                        "spectrum" => return state.take().map(SpectrumState::into_block),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }
}

impl<R: BufRead> Iterator for MzmlReader<R> {
    type Item = Result<MgfBlock, MzmlError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        self.next_spectrum()
    }
}
