// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use serde_json::ser::Formatter;
use std::io::{self, Write};

/// Keep serde_json's escaping and scalar handling. Emit each separator
/// and its two-space indentation in one write for common nesting depths.
#[derive(Clone, Copy, Default)]
pub(super) struct Indented {
    spaces: usize,
    populated: bool,
}

impl Indented {
    pub(super) fn in_rows() -> Self {
        Self {
            spaces: 4,
            populated: false,
        }
    }

    #[inline]
    fn line(&self, out: &mut (impl Write + ?Sized), first: bool) -> io::Result<()> {
        const LINE: &[u8] = b",\n                                                                ";
        let first_chunk = self.spaces.min(LINE.len() - 2);
        out.write_all(&LINE[usize::from(first)..2 + first_chunk])?;
        let mut rest = self.spaces - first_chunk;
        while rest > 0 {
            let n = rest.min(LINE.len() - 2);
            out.write_all(&LINE[2..2 + n])?;
            rest -= n;
        }
        Ok(())
    }

    #[inline]
    fn start(&mut self, out: &mut (impl Write + ?Sized), token: &[u8]) -> io::Result<()> {
        self.spaces += 2;
        self.populated = false;
        out.write_all(token)
    }
    #[inline]
    fn close(&mut self, out: &mut (impl Write + ?Sized), token: &[u8]) -> io::Result<()> {
        self.spaces -= 2;
        if self.populated {
            self.line(out, true)?;
        }
        // Even an empty container is one value in its parent.
        self.populated = true;
        out.write_all(token)
    }
}

impl Formatter for Indented {
    #[inline]
    fn begin_array<W: Write + ?Sized>(&mut self, w: &mut W) -> io::Result<()> {
        self.start(w, b"[")
    }
    #[inline]
    fn end_array<W: Write + ?Sized>(&mut self, w: &mut W) -> io::Result<()> {
        self.close(w, b"]")
    }
    #[inline]
    fn begin_object<W: Write + ?Sized>(&mut self, w: &mut W) -> io::Result<()> {
        self.start(w, b"{")
    }
    #[inline]
    fn end_object<W: Write + ?Sized>(&mut self, w: &mut W) -> io::Result<()> {
        self.close(w, b"}")
    }
    #[inline]
    fn begin_array_value<W: Write + ?Sized>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        self.populated = true;
        self.line(w, first)
    }
    #[inline]
    fn begin_object_key<W: Write + ?Sized>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        self.begin_array_value(w, first)
    }
    #[inline]
    fn begin_object_value<W: Write + ?Sized>(&mut self, w: &mut W) -> io::Result<()> {
        w.write_all(b": ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Serialize;
    use serde_json::json;

    #[test]
    fn indentation_matches_pretty_even_after_empty_and_deep_containers() {
        let mut value = json!([{},[],{"x":[], "z":{}},null,true,0,1.25,"a\n\t\"\\\u{0000}"]);
        for _ in 0..40 {
            value = json!({"nested":[value,{}],"last":[]});
        }
        let mut bytes = Vec::new();
        value
            .serialize(&mut serde_json::Serializer::with_formatter(
                &mut bytes,
                Indented::default(),
            ))
            .unwrap();
        assert_eq!(bytes, serde_json::to_vec_pretty(&value).unwrap());
    }
}
