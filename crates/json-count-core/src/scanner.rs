// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the json-count-rs project

//! Streaming top-level JSON object/array column scanner.

use rustc_hash::FxHashMap;
use stream_io::{BlobCursor, ChunkSource};

use crate::container::{
    ScanBuffers, is_json_ws, is_scalar_delimiter, scan_bare_scalar, scan_container,
    scan_container_slice,
};
use crate::error::JsonCountError;
use crate::model::ColumnResult;
use crate::number::ScalarDfa;
use crate::strings::{read_json_key_into, skip_string_nonempty};
use crate::unescape::StringValidator;

const MAX_KEY_BYTES: usize = 1_048_576;

/// Counts non-empty leaf values inside any JSON value starting at `cursor`.
///
/// # Errors
///
/// Returns [`JsonCountError`] on malformed RFC 8259 JSON, invalid escapes/UTF-8, or stream failures.
pub(crate) async fn count_value_with_bufs<F: FnMut(u64, u64), S: ChunkSource>(
    cursor: &mut BlobCursor<F, S>,
    bufs: &mut ScanBuffers,
) -> Result<u64, JsonCountError> {
    if !cursor.ensure_any().await? {
        return Err(JsonCountError::UnexpectedEof("expected JSON value"));
    }
    let first = cursor
        .current_byte()
        .ok_or(JsonCountError::UnexpectedEof("end of buffer"))?;
    if first == b'"' {
        return Ok(u64::from(skip_string_nonempty(cursor).await?));
    }
    if first == b'{' || first == b'[' {
        return scan_container(cursor, bufs).await;
    }
    scan_bare_scalar(cursor, bufs, first).await
}

fn record_column_hit_str(
    fields: &mut Vec<ColumnResult>,
    index_by_key: &mut FxHashMap<String, usize>,
    bufs: &mut ScanBuffers,
    key: &str,
    per_row: bool,
    raw_count: u64,
    expected_col: &mut usize,
) {
    let count = if per_row {
        u64::from(raw_count > 0)
    } else {
        raw_count
    };
    let idx = if let Some(col) = fields.get(*expected_col)
        && col.key == key
    {
        *expected_col
    } else if let Some(&idx) = index_by_key.get(key) {
        idx
    } else {
        let idx = fields.len();
        let owned_key = key.to_owned();
        index_by_key.insert(owned_key.clone(), idx);
        fields.push(ColumnResult {
            key: owned_key,
            count: 0,
        });
        idx
    };
    *expected_col = idx.saturating_add(1);
    let add = if per_row {
        u64::from(count > 0 && bufs.mark_counted_in_row(idx))
    } else {
        count
    };
    if let Some(col) = fields.get_mut(idx) {
        col.count += add;
    }
}

fn record_column_hit_buf_key(
    fields: &mut Vec<ColumnResult>,
    index_by_key: &mut FxHashMap<String, usize>,
    bufs: &mut ScanBuffers,
    per_row: bool,
    raw_count: u64,
    expected_col: &mut usize,
) {
    let count = if per_row {
        u64::from(raw_count > 0)
    } else {
        raw_count
    };
    let idx = if let Some(col) = fields.get(*expected_col)
        && col.key == bufs.key
    {
        *expected_col
    } else if let Some(&idx) = index_by_key.get(&bufs.key) {
        idx
    } else {
        let idx = fields.len();
        let owned_key = bufs.key.clone();
        index_by_key.insert(owned_key.clone(), idx);
        fields.push(ColumnResult {
            key: owned_key,
            count: 0,
        });
        idx
    };
    *expected_col = idx.saturating_add(1);
    let add = if per_row {
        u64::from(count > 0 && bufs.mark_counted_in_row(idx))
    } else {
        count
    };
    if let Some(col) = fields.get_mut(idx) {
        col.count += add;
    }
}

#[inline]
fn skip_ws_slice(slice: &[u8]) -> &[u8] {
    let n = slice
        .iter()
        .position(|&b| !is_json_ws(b))
        .unwrap_or(slice.len());
    slice.get(n..).unwrap_or_default()
}

/// Attempts to parse a plain (no-backslash) JSON key completely inside `slice`.
/// Returns `Ok(Some((key_str, after_quote)))`, or `Ok(None)` if escaped or truncated.
#[inline]
fn try_read_plain_key(slice: &[u8]) -> Result<Option<(&str, &[u8])>, JsonCountError> {
    let Some((&b'"', after_open)) = slice.split_first() else {
        return Ok(None);
    };
    let validator = StringValidator::default();
    let run = validator.plain_ascii_run(after_open);
    if run > MAX_KEY_BYTES {
        return Err(JsonCountError::KeyTooLong);
    }
    let Some((key_bytes, after_run)) = after_open.split_at_checked(run) else {
        return Ok(None);
    };
    let Some((&b'"', after_close)) = after_run.split_first() else {
        return Ok(None);
    };
    let Ok(key_str) = std::str::from_utf8(key_bytes) else {
        return Ok(None);
    };
    Ok(Some((key_str, after_close)))
}

/// Attempts to count one JSON value completely inside `slice`.
/// Returns `Ok(Some((raw_count, rest)))`, or `Ok(None)` if it hits a chunk boundary.
fn try_count_value_slice<'a>(
    slice: &'a [u8],
    bufs: &mut ScanBuffers,
) -> Result<Option<(u64, &'a [u8])>, JsonCountError> {
    let Some((&first, after_first)) = slice.split_first() else {
        return Ok(None);
    };
    match first {
        b'"' => {
            let mut validator = StringValidator::default();
            let mut rest = after_first;
            let mut has_body = false;
            loop {
                let run = validator.plain_ascii_run(rest);
                if let Some((prefix, after)) = rest.split_at_checked(run) {
                    has_body |= !prefix.is_empty();
                    rest = after;
                }
                let Some((&byte, after)) = rest.split_first() else {
                    return Ok(None);
                };
                rest = after;
                if validator.step(byte)? {
                    return Ok(Some((u64::from(has_body), rest)));
                }
                has_body = true;
            }
        }
        b'{' | b'[' => Ok(scan_container_slice(slice, bufs)?
            .map(|(consumed, count)| (count, slice.get(consumed..).unwrap_or_default()))),
        _ => {
            let mut dfa = ScalarDfa::default();
            dfa.step(first)?;
            for (i, &byte) in after_first.iter().enumerate() {
                if is_scalar_delimiter(byte) {
                    let count = dfa.finish()?;
                    return Ok(Some((count, after_first.get(i..).unwrap_or_default())));
                }
                dfa.step(byte)?;
            }
            Ok(None)
        }
    }
}

/// Fast synchronous scan of an object body when pairs remain inside the current chunk.
/// Returns `Ok(Some(consumed))` when the closing `}` is found, or `Ok(None)` after
/// advancing `cur` through all complete pairs so the async loop finishes the remainder.
fn scan_object_fast_prefix(
    base: &[u8],
    fields: &mut Vec<ColumnResult>,
    index_by_key: &mut FxHashMap<String, usize>,
    bufs: &mut ScanBuffers,
    per_row: bool,
    expected_col: &mut usize,
) -> Result<(usize, bool, bool), JsonCountError> {
    let mut rest = skip_ws_slice(base);
    if let Some((&b'}', after)) = rest.split_first() {
        return Ok((base.len() - after.len(), true, false));
    }
    let mut saw_pair = false;
    loop {
        let pair_start = base.len() - rest.len();
        let Some((key, after_key)) = try_read_plain_key(rest)? else {
            return Ok((pair_start, false, saw_pair));
        };
        let after_key_ws = skip_ws_slice(after_key);
        let Some((&b':', after_colon)) = after_key_ws.split_first() else {
            return Ok((pair_start, false, saw_pair));
        };
        let after_colon_ws = skip_ws_slice(after_colon);
        let Some((raw_count, after_val)) = try_count_value_slice(after_colon_ws, bufs)? else {
            return Ok((pair_start, false, saw_pair));
        };
        let after_val_ws = skip_ws_slice(after_val);
        let Some((&delim, after_delim)) = after_val_ws.split_first() else {
            return Ok((pair_start, false, saw_pair));
        };
        match delim {
            b',' => {
                let after_comma_ws = skip_ws_slice(after_delim);
                match after_comma_ws.first() {
                    Some(&b'}') => return Err(JsonCountError::TrailingCommaInObject),
                    Some(_) => {
                        record_column_hit_str(
                            fields,
                            index_by_key,
                            bufs,
                            key,
                            per_row,
                            raw_count,
                            expected_col,
                        );
                        saw_pair = true;
                        rest = after_comma_ws;
                    }
                    None => return Ok((pair_start, false, saw_pair)),
                }
            }
            b'}' => {
                record_column_hit_str(
                    fields,
                    index_by_key,
                    bufs,
                    key,
                    per_row,
                    raw_count,
                    expected_col,
                );
                return Ok((base.len() - after_delim.len(), true, true));
            }
            _ => return Err(JsonCountError::ExpectedCommaOrBrace),
        }
    }
}

struct DelimSpec {
    close: u8,
    trailing: JsonCountError,
    expected: JsonCountError,
    eof: &'static str,
}

async fn expect_comma_or_close<F: FnMut(u64, u64), S: ChunkSource>(
    cur: &mut BlobCursor<F, S>,
    spec: DelimSpec,
) -> Result<bool, JsonCountError> {
    cur.skip_ws().await?;
    match cur.next_byte().await? {
        Some(b',') => {
            cur.skip_ws().await?;
            match cur.peek().await? {
                None => Err(JsonCountError::UnexpectedEof(spec.eof)),
                Some(b) if b == spec.close => Err(spec.trailing),
                Some(_) => Ok(true),
            }
        }
        Some(b) if b == spec.close => Ok(false),
        Some(_) => Err(spec.expected),
        None => Err(JsonCountError::UnexpectedEof(spec.eof)),
    }
}

async fn scan_object<F: FnMut(u64, u64), S: ChunkSource>(
    cur: &mut BlobCursor<F, S>,
    fields: &mut Vec<ColumnResult>,
    index_by_key: &mut FxHashMap<String, usize>,
    bufs: &mut ScanBuffers,
    per_row: bool,
) -> Result<(), JsonCountError> {
    if per_row {
        bufs.begin_row();
    }
    let mut expected_col = 0usize;
    let (consumed, closed, saw_pair) = scan_object_fast_prefix(
        cur.remaining(),
        fields,
        index_by_key,
        bufs,
        per_row,
        &mut expected_col,
    )?;
    cur.advance(consumed);
    if closed {
        return Ok(());
    }

    if !saw_pair {
        cur.skip_ws().await?;
        if cur.peek().await? == Some(b'}') {
            cur.next_byte().await?;
            return Ok(());
        }
    }

    loop {
        cur.skip_ws().await?;
        read_json_key_into(cur, &mut bufs.raw_key, &mut bufs.key).await?;
        cur.skip_ws().await?;
        match cur.next_byte().await? {
            Some(b':') => {}
            Some(_) => return Err(JsonCountError::ExpectedColon),
            None => {
                return Err(JsonCountError::UnexpectedEof(
                    "expected ':' after object key",
                ));
            }
        }
        cur.skip_ws().await?;
        let raw_count = count_value_with_bufs(cur, bufs).await?;
        record_column_hit_buf_key(
            fields,
            index_by_key,
            bufs,
            per_row,
            raw_count,
            &mut expected_col,
        );

        if !expect_comma_or_close(
            cur,
            DelimSpec {
                close: b'}',
                trailing: JsonCountError::TrailingCommaInObject,
                expected: JsonCountError::ExpectedCommaOrBrace,
                eof: "missing closing '}'",
            },
        )
        .await?
        {
            return Ok(());
        }
    }
}

async fn scan_row_array<F: FnMut(u64, u64), S: ChunkSource>(
    cur: &mut BlobCursor<F, S>,
    fields: &mut Vec<ColumnResult>,
    index_by_key: &mut FxHashMap<String, usize>,
    bufs: &mut ScanBuffers,
) -> Result<(), JsonCountError> {
    cur.skip_ws().await?;
    if cur.peek().await? == Some(b']') {
        cur.next_byte().await?;
        return Ok(());
    }
    loop {
        cur.skip_ws().await?;
        match cur.next_byte().await? {
            Some(b'{') => {}
            Some(_) => return Err(JsonCountError::ExpectedTopLevelObject),
            None => return Err(JsonCountError::UnexpectedEof("expected '{' in row array")),
        }
        scan_object(cur, fields, index_by_key, bufs, true).await?;
        if !expect_comma_or_close(
            cur,
            DelimSpec {
                close: b']',
                trailing: JsonCountError::TrailingCommaInArray,
                expected: JsonCountError::ExpectedCommaOrBracket,
                eof: "missing closing ']'",
            },
        )
        .await?
        {
            return Ok(());
        }
    }
}

/// Scans a top-level JSON column object (`{...}`) or row array (`[{...}, ...]`).
///
/// # Errors
///
/// Returns [`JsonCountError`] on malformed RFC 8259 JSON, invalid string escapes/UTF-8, or I/O errors.
pub(crate) async fn scan_columns<F: FnMut(u64, u64), S: ChunkSource>(
    cur: &mut BlobCursor<F, S>,
) -> Result<Vec<ColumnResult>, JsonCountError> {
    cur.skip_ws().await?;
    let Some(open) = cur.next_byte().await? else {
        return Ok(Vec::new());
    };

    let mut fields = Vec::new();
    let mut index_by_key = FxHashMap::default();
    let mut bufs = ScanBuffers::default();

    match open {
        b'{' => scan_object(cur, &mut fields, &mut index_by_key, &mut bufs, false).await?,
        b'[' => scan_row_array(cur, &mut fields, &mut index_by_key, &mut bufs).await?,
        _ => return Err(JsonCountError::ExpectedTopLevelObject),
    }

    cur.skip_ws().await?;
    if cur.peek().await?.is_some() {
        return Err(JsonCountError::TrailingContent);
    }
    Ok(fields)
}

/// Runs `scan_columns` over any [`ChunkSource`] while reporting byte progress.
///
/// # Errors
///
/// Returns [`JsonCountError`] on malformed RFC 8259 JSON, invalid string escapes/UTF-8, or read errors.
pub async fn scan_source_with_progress<F: FnMut(u64, u64), S: ChunkSource>(
    source: S,
    on_progress: F,
) -> Result<Vec<ColumnResult>, JsonCountError> {
    let mut cur = BlobCursor::new(source, on_progress);
    scan_columns(&mut cur).await
}
