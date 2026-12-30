// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! Optional streaming decoder for a single, unstyled worksheet.
//! Any unsupported token, late error or ambiguous part discards the entire
//! attempt. Calamine then reads the same immutable snapshot, including errors.
use std::io::{BufRead, BufReader, Cursor, Read};

use calamine::{Data, Reader, SheetType, Xlsx};
use quick_xml::{Reader as Xml, events::Event};
use zip::ZipArchive;

use super::{DataSourcePlan, DataTable, LocatedCell, Path, SheetCell, read_table};

type Archive<'a> = ZipArchive<Cursor<&'a [u8]>>;

pub(super) fn try_read(
    book: &mut Xlsx<Cursor<&[u8]>>,
    source: &DataSourcePlan,
    path: &Path,
    bytes: &[u8],
) -> Option<DataTable> {
    let [sheet] = book.sheets_metadata() else {
        return None;
    };
    if sheet.typ != SheetType::WorkSheet || source.sheet.as_ref().is_some_and(|s| *s != sheet.name)
    {
        return None;
    }
    let name = sheet.name.clone();
    let mut archive = ZipArchive::new(Cursor::new(bytes)).ok()?;
    // Match Calamine's case/slash normalization only on unambiguous packages.
    let mut names = std::collections::BTreeSet::new();
    for part in archive.file_names_raw() {
        if part.contains(&b'\\') || !names.insert(part.to_ascii_lowercase()) {
            return None;
        }
    }
    let main = relationship(&mut archive, "_rels/.rels", "/officeDocument")?;
    if main != "xl/workbook.xml" && main != "/xl/workbook.xml" {
        return None;
    }
    let target = relationship(&mut archive, "xl/_rels/workbook.xml.rels", "/worksheet")?;
    let part = target.strip_prefix("/xl/").unwrap_or(&target);
    if !part.starts_with("worksheets/") || !part.ends_with(".xml") {
        return None;
    }
    let strings = shared_strings(&mut archive)?;
    let file = archive.by_name(&format!("xl/{part}")).ok()?;
    // Let the normal reader check the dimension and the worksheet preamble.
    book.worksheet_cells_reader(&name).ok()?;
    let mut xml = Xml::from_reader(BufReader::with_capacity(65536, file));
    let mut buffer = Vec::new();
    loop {
        buffer.clear();
        match xml.read_event_into(&mut buffer).ok()? {
            Event::Start(e) if e.name().as_ref() == "sheetData" => break,
            Event::Start(e) | Event::Empty(e) if e.local_name().as_ref() == "sheetData" => {
                return None;
            }
            Event::Eof => return None,
            _ => {}
        }
    }
    decode(xml.into_inner(), source, path, &name, &strings)
}

// Require exactly one relationship of this type. Calamine has already
// resolved the workbook and checked the sheet type and relationship id.
fn relationship(archive: &mut Archive<'_>, path: &str, suffix: &str) -> Option<String> {
    let file = archive.by_name(path).ok()?;
    let mut xml = Xml::from_reader(BufReader::new(file.take(65536)));
    xml.config_mut().expand_empty_elements = true;
    let mut buffer = Vec::new();
    let mut result = None;
    let mut ids = std::collections::BTreeSet::new();
    let mut started = false;
    loop {
        buffer.clear();
        match xml.read_event_into(&mut buffer).ok()? {
            Event::Start(e) if e.local_name().as_ref() == "Relationships" && !started => {
                started = true
            }
            Event::Start(e) if e.local_name().as_ref() == "Relationship" && started => {
                let mut id = None;
                let mut kind = None;
                let mut target = None;
                for a in e.attributes() {
                    let a = a.ok()?;
                    match a.key.as_ref() {
                        "Id" => id = Some(a.value.into_owned()),
                        "Type" => kind = Some(a.value.ends_with(suffix)),
                        "Target" => target = Some(a.value.into_owned()),
                        _ => {}
                    }
                }
                if !ids.insert(id?) {
                    return None;
                }
                if kind? {
                    let value = target?;
                    if value.contains('&') || result.replace(value).is_some() {
                        return None;
                    }
                }
            }
            Event::End(e) if e.local_name().as_ref() == "Relationships" => return result,
            Event::Start(_) | Event::Eof => return None,
            _ => {}
        }
    }
}

// Calamine owns the full workbook. Keep this optional second dictionary
// strictly bounded and only accept simple, unescaped string items.
fn shared_strings(archive: &mut Archive<'_>) -> Option<Vec<String>> {
    const LIMIT: u64 = 4 * 1024 * 1024;
    let path = "xl/sharedStrings.xml";
    if archive.index_for_name(path).is_none() {
        return Some(Vec::new());
    }
    let file = archive.by_name(path).ok()?;
    if file.size() > LIMIT {
        return None;
    }
    let mut xml = Xml::from_reader(BufReader::new(file.take(LIMIT + 1)));
    let mut buffer = Vec::new();
    let mut strings = Vec::new();
    let mut started = false;
    loop {
        buffer.clear();
        match xml.read_event_into(&mut buffer).ok()? {
            Event::Decl(_) if !started => {}
            Event::Start(e) if !started && e.name().as_ref() == "sst" => started = true,
            Event::Text(t) if t.as_ref().trim_ascii().is_empty() => {}
            Event::Start(e) if started && e.name().as_ref() == "si" && strings.len() < 65536 => {
                buffer.clear();
                let Event::Start(tag) = xml.read_event_into(&mut buffer).ok()? else {
                    return None;
                };
                if tag.name().as_ref() != "t" {
                    return None;
                }
                let preserve = tag
                    .try_get_attribute("xml:space")
                    .ok()?
                    .is_some_and(|a| a.value.as_ref() == "preserve");
                buffer.clear();
                let Event::Text(t) = xml.read_event_into(&mut buffer).ok()? else {
                    return None;
                };
                strings.push(plain_text(t.as_ref().as_bytes(), preserve)?);
                for tag in ["t", "si"] {
                    buffer.clear();
                    if !matches!(xml.read_event_into(&mut buffer).ok()?, Event::End(e) if e.name().as_ref()==tag)
                    {
                        return None;
                    }
                }
            }
            Event::End(e) if started && e.name().as_ref() == "sst" => return Some(strings),
            _ => return None,
        }
    }
}

fn plain_text(bytes: &[u8], preserve: bool) -> Option<String> {
    let value = std::str::from_utf8(bytes).ok()?;
    // Calamine trims only these four characters for <t> without
    // xml:space="preserve". A cached string in <v> keeps its spelling.
    let value = if preserve {
        value
    } else {
        value.trim_matches([' ', '\t', '\r', '\n'])
    };
    (!value.contains("_x") && !value.contains(['&', '<', '\r'])).then(|| value.to_owned())
}

fn decode(
    input: impl BufRead,
    source: &DataSourcePlan,
    path: &Path,
    sheet: &str,
    strings: &[String],
) -> Option<DataTable> {
    let mut reader = Tokens {
        input,
        buffer: Vec::with_capacity(128),
        row: 0,
        column: 0,
        done: false,
    };
    let cells = std::iter::from_fn(|| reader.cell(strings))
        .fuse()
        .filter(|((r, _), _)| *r == source.header_row || *r >= source.data_start_row);
    let table = read_table(source, path, sheet, cells).ok()?;
    reader.done.then_some(table)
}

struct Tokens<R> {
    input: R,
    buffer: Vec<u8>,
    row: usize,
    column: usize,
    done: bool,
}

impl<R: BufRead> Tokens<R> {
    fn token(&mut self) -> Option<&[u8]> {
        self.buffer.clear();
        (&mut self.input)
            .take(256)
            .read_until(b'>', &mut self.buffer)
            .ok()?;
        Some(&self.buffer)
    }

    fn cell(&mut self, strings: &[String]) -> Option<LocatedCell> {
        let mut row = self.row;
        let mut col = self.column;
        let mut tag = self.token()?;
        if tag == b"</row>" && col != 0 {
            tag = self.token()?;
            col = 0;
        }
        if col == 0 {
            if tag == b"</sheetData>" {
                self.done = true;
                return None;
            }
            let n = tag.strip_prefix(b"<row r=\"")?.strip_suffix(b"\">")?;
            let next = decimal(n)?;
            if next <= row || next > 1_048_576 {
                return None;
            }
            row = next;
            tag = self.token()?;
        }
        let attr = tag.strip_prefix(b"<c r=\"")?;
        let end = attr.iter().position(|b| !b.is_ascii_uppercase())?;
        if !(1..=3).contains(&end) {
            return None;
        }
        let index = attr[..end]
            .iter()
            .fold(0usize, |i, b| i * 26 + usize::from(b - b'A' + 1));
        if index <= col || index > 16384 {
            return None;
        }
        let attr = &attr[end..];
        let quote = attr.iter().position(|b| *b == b'"')?;
        if decimal(&attr[..quote])? != row {
            return None;
        }
        let mut formula = false;
        let value = match &attr[quote..] {
            b"\" t=\"inlineStr\">" => {
                if self.token()? != b"<is>" || self.token()? != b"<t>" {
                    return None;
                }
                let value = plain_text(self.token()?.strip_suffix(b"</t>")?, false)?;
                if self.token()? != b"</is>" {
                    return None;
                }
                Data::String(value)
            }
            kind => {
                let ty = match kind {
                    b"\">" | b"\" t=\"n\">" => b'n',
                    b"\" t=\"s\">" => b's',
                    b"\" t=\"b\">" => b'b',
                    b"\" t=\"str\">" => b't',
                    _ => return None,
                };
                let mut tag = self.token()?;
                if tag == b"<f>" {
                    // Only ordinary formulas with a nonempty saved result.
                    // Shared formulas, arrays and missing caches must restart.
                    let expression = self.token()?.strip_suffix(b"</f>")?;
                    if expression.is_empty()
                        || !expression
                            .iter()
                            .all(|b| b.is_ascii_alphanumeric() || b"+-*/():. ,$".contains(b))
                    {
                        return None;
                    }
                    formula = true;
                    tag = self.token()?;
                }
                if tag != b"<v>" {
                    return None;
                }
                let text = self.token()?.strip_suffix(b"</v>")?;
                if text.is_empty() {
                    return None;
                }
                match ty {
                    b's' => {
                        let index = if text == b"0" { 0 } else { decimal(text)? };
                        Data::String(strings.get(index)?.clone())
                    }
                    b'b' => Data::Bool(match text {
                        b"0" => false,
                        b"1" => true,
                        _ => return None,
                    }),
                    b't' => Data::String(plain_text(text, true)?),
                    _ => number(text)?,
                }
            }
        };
        if self.token()? != b"</c>" {
            return None;
        }
        self.row = row;
        self.column = index;
        Some(((row, index - 1), SheetCell { value, formula }))
    }
}

fn number(text: &[u8]) -> Option<Data> {
    // Canonical integers of at most 15 digits are exact in f64.
    let digits = text.strip_prefix(b"-").unwrap_or(text);
    if (1..=15).contains(&digits.len())
        && (digits[0] != b'0' || text == b"0")
        && digits.iter().all(u8::is_ascii_digit)
    {
        return Some(Data::String(std::str::from_utf8(text).ok()?.to_owned()));
    }
    // Same decimal parser as Calamine. Route formatting through cell_text.
    if !text.contains(&b'.') {
        return None;
    }
    let value = fast_float2::parse::<f64, _>(text).ok()?;
    value.is_finite().then_some(Data::Float(value))
}

fn decimal(text: &[u8]) -> Option<usize> {
    if !(1..=7).contains(&text.len()) || text[0] == b'0' || !text.iter().all(u8::is_ascii_digit) {
        return None;
    }
    Some(text.iter().fold(0, |n, b| n * 10 + usize::from(b - b'0')))
}
