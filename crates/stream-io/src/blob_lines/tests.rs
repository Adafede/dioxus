// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the dioxus-apps project

// Tests for `BlobLines`, over a `SliceSource` so they run on the host.

use super::BlobLines;
use crate::StreamError;
use crate::bytes::SliceSource;
use futures_executor::block_on;

fn drain(text: &str, chunk: usize) -> Vec<String> {
    block_on(async {
        let mut reader =
            BlobLines::new(SliceSource::new(text.as_bytes()), |_, _| {}).with_chunk_size(chunk);
        let mut lines = Vec::new();
        loop {
            match reader.next_line().await {
                Ok(Some(line)) => {
                    lines.push(line);
                    assert!(
                        lines.len() <= text.len() + 1,
                        "line loop exceeded input length"
                    );
                }
                Ok(None) => break,
                Err(err) => {
                    lines.push(format!("<StreamError: {err}>"));
                    break;
                }
            }
        }
        lines
    })
}

#[test]
fn reads_every_line_of_a_file_that_ends_in_a_newline() {
    assert_eq!(drain("a\nb\nc\n", 64), ["a", "b", "c"]);
}

#[test]
fn stops_at_end_of_file_instead_of_returning_empty_lines() {
    assert_eq!(
        drain("a\nb\n", 64),
        ["a", "b"],
        "must not yield an empty tail"
    );
}

#[test]
fn stays_terminated_once_it_has_ended() -> Result<(), StreamError> {
    block_on(async {
        let mut reader = BlobLines::new(SliceSource::new(b"only\n"), |_, _| {}).with_chunk_size(64);
        assert_eq!(reader.next_line().await?.as_deref(), Some("only"));
        for _ in 0..8 {
            assert!(
                reader.next_line().await?.is_none(),
                "a terminated reader must stay terminated"
            );
        }
        Ok(())
    })
}

#[test]
fn returns_the_unterminated_final_line_once() {
    assert_eq!(drain("a\nb", 64), ["a", "b"]);
    assert_eq!(drain("a\nb\ntrailing", 64), ["a", "b", "trailing"]);
}

#[test]
fn keeps_blank_lines_that_are_actually_in_the_file() {
    assert_eq!(drain("a\n\nb\n", 64), ["a", "", "b"]);
    assert_eq!(drain("\n\n", 64), ["", ""]);
    assert!(
        drain("", 64).is_empty(),
        "an empty file has no lines at all"
    );
}

#[test]
fn a_line_straddling_a_chunk_boundary_comes_back_whole() {
    assert_eq!(drain("alpha\nbeta\ngamma\n", 4), ["alpha", "beta", "gamma"]);
    assert_eq!(drain("alpha\nbeta\ngamma\n", 1), ["alpha", "beta", "gamma"]);
}

#[test]
fn strips_carriage_returns() {
    assert_eq!(drain("a\r\nb\r\n", 64), ["a", "b"]);
    assert_eq!(drain("a\r\nb\r\n", 3), ["a", "b"]);
}

#[test]
fn keeps_multibyte_characters_intact_across_a_boundary() {
    assert_eq!(drain("résumé\nαβγ\n", 2), ["résumé", "αβγ"]);
}

#[test]
fn chunk_size_invariance_holds_for_long_crlf_and_multibyte_lines() {
    let long_a = "A".repeat(150);
    let long_b = "β".repeat(90);
    let doc = format!("{long_a}\r\n{long_b}\n\ntail");
    let baseline = drain(&doc, 4096);
    assert_eq!(
        baseline,
        [long_a, long_b, String::new(), "tail".to_string()]
    );
    for chunk in [1, 2, 3, 7, 16, 64] {
        assert_eq!(
            drain(&doc, chunk),
            baseline,
            "chunk size {chunk} changed parsed lines"
        );
    }
}

#[test]
fn accepts_line_up_to_max_line_bytes_and_rejects_oversized_lines() -> Result<(), StreamError> {
    block_on(async {
        let mut ok_reader = BlobLines::new(SliceSource::new(b"12345\n12345\r\n"), |_, _| {})
            .with_chunk_size(2)
            .with_max_line_bytes(5);
        assert_eq!(ok_reader.next_line().await?.as_deref(), Some("12345"));
        assert_eq!(ok_reader.next_line().await?.as_deref(), Some("12345"));
        assert!(ok_reader.next_line().await?.is_none());

        for (input, chunk) in [("123456\n", 2), ("123456\n", 64), ("123456", 2)] {
            let mut reader = BlobLines::new(SliceSource::new(input.as_bytes()), |_, _| {})
                .with_chunk_size(chunk)
                .with_max_line_bytes(5);
            let outcome = reader.next_line().await;
            assert!(
                matches!(outcome, Err(StreamError::LineTooLong { max_bytes: 5 })),
                "expected LineTooLong for ({input:?}, chunk={chunk}), got {outcome:?}",
            );
        }

        let r5 = BlobLines::new(SliceSource::new(b"12345"), |_, _| {});
        assert_eq!(r5.total_bytes(), 5, "total_bytes must expose exact length");

        for (input, desc) in [
            (b"12345\n".as_slice(), "mid-stream line without trailing CR"),
            (b"1234\r".as_slice(), "EOF trailing CR counts toward line"),
        ] {
            let mut reader = BlobLines::new(SliceSource::new(input), |_, _| {})
                .with_chunk_size(5)
                .with_max_line_bytes(4);
            let outcome = reader.next_line().await;
            assert!(
                matches!(outcome, Err(StreamError::LineTooLong { max_bytes: 4 })),
                "expected LineTooLong for {desc}, got {outcome:?}",
            );
        }
        Ok(())
    })
}

#[derive(Debug)]
struct CappedRecordingSource<'a> {
    bytes: &'a [u8],
    max_requested_end: std::cell::Cell<u64>,
}

impl crate::ChunkSource for CappedRecordingSource<'_> {
    fn total_bytes(&self) -> u64 {
        self.bytes.len() as u64
    }

    fn read_chunk(
        &self,
        start: u64,
        end: u64,
    ) -> impl std::future::Future<Output = Result<Vec<u8>, StreamError>> {
        self.max_requested_end
            .set(self.max_requested_end.get().max(end));
        let s = usize::try_from(start).unwrap_or(usize::MAX);
        let e = usize::try_from(end)
            .unwrap_or(usize::MAX)
            .min(self.bytes.len());
        std::future::ready(Ok(self.bytes.get(s..e).unwrap_or_default().to_vec()))
    }

    async fn yield_now(&self) {}

    fn clock() -> fn() -> f64 {
        SliceSource::clock()
    }
}

#[test]
fn load_next_chunk_never_over_reads_past_max_line_bytes() -> Result<(), StreamError> {
    block_on(async {
        let src = CappedRecordingSource {
            bytes: b"12345678901234567890\n",
            max_requested_end: std::cell::Cell::new(0),
        };
        let mut reader = BlobLines::new(src, |_, _| {})
            .with_chunk_size(1024)
            .with_max_line_bytes(4);
        let err = reader.next_line().await;
        assert!(
            matches!(err, Err(StreamError::LineTooLong { max_bytes: 4 })),
            "expected LineTooLong, got {err:?}"
        );
        assert!(
            reader.inner.source.max_requested_end.get() <= 6,
            "load_next_chunk must not read past max_line_bytes + 2 (got {})",
            reader.inner.source.max_requested_end.get()
        );
        Ok(())
    })
}

#[test]
fn eof_flushes_final_progress_once_for_empty_and_small_streams() -> Result<(), StreamError> {
    use std::cell::RefCell;
    use std::rc::Rc;

    block_on(async {
        for (input, chunk_size, expected) in [
            (b"".as_slice(), 64, vec![(0u64, 0u64)]),
            (b"hello\n".as_slice(), 64, vec![(6u64, 6u64)]),
        ] {
            let events = Rc::new(RefCell::new(Vec::new()));
            let sink = Rc::clone(&events);
            let mut reader = BlobLines::new(SliceSource::new(input), move |p, t| {
                sink.borrow_mut().push((p, t));
            })
            .with_chunk_size(chunk_size);
            while reader.next_line().await?.is_some() {}
            assert!(
                reader.next_line().await?.is_none(),
                "repeat EOF call stays None"
            );
            assert_eq!(
                *events.borrow(),
                expected,
                "EOF must flush (total, total) exactly once for {}-byte stream",
                input.len()
            );
        }
        Ok(())
    })
}

// Scanning 4 MiB line by line takes hours under Miri; the byte threshold is a
// fixed constant, so the input cannot shrink. The host suite still runs it.
#[test]
#[cfg_attr(miri, ignore = "4 MiB line scan is too slow under Miri")]
fn eof_flushes_final_progress_after_an_intermediate_chunk_report() -> Result<(), StreamError> {
    use std::cell::RefCell;
    use std::rc::Rc;

    block_on(async {
        let chunk = 4 * 1024 * 1024;
        let total = chunk + 512;
        let mut data = vec![b'a'; total];
        if let Some(slot) = data.get_mut(chunk - 1) {
            *slot = b'\n';
        }
        let events = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&events);
        let mut reader = BlobLines::new(SliceSource::new(&data), move |p, t| {
            sink.borrow_mut().push((p, t));
        })
        .with_chunk_size(chunk);
        while reader.next_line().await?.is_some() {}
        assert_eq!(
            *events.borrow(),
            vec![(chunk as u64, total as u64), (total as u64, total as u64)],
            "chunked stream must report intermediate chunk and final (total, total) at EOF"
        );
        Ok(())
    })
}
