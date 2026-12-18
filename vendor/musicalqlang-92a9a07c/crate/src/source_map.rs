use crate::Span;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceLocation {
    pub module_id: String,
    pub normalized_span: Option<Span>,
    pub raw_span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportLocation {
    pub module_id: String,
    pub normalized_span: Span,
    pub raw_span: Span,
    pub alias: String,
    pub target_id: Option<String>,
}

#[derive(Clone, Debug)]
struct SourceUnit {
    display_path: String,
    raw: Vec<u8>,
    normalized: Option<String>,
    raw_offsets: Vec<usize>,
    base: Option<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct SourceMap {
    units: BTreeMap<String, SourceUnit>,
}

impl SourceMap {
    pub(crate) fn raw_source(&self, id: &str) -> Option<&[u8]> {
        self.units.get(id).map(|unit| unit.raw.as_slice())
    }

    pub(crate) fn raw_at(&self, location: &SourceLocation) -> Option<&[u8]> {
        let unit = self.units.get(&location.module_id)?;
        let span = location.raw_span;
        if span.start > span.end || span.end > unit.raw.len() {
            return None;
        }
        if let Some(span) = location.normalized_span {
            if self.local(&location.module_id, span).as_ref() != Some(location) {
                return None;
            }
        }
        Some(&unit.raw)
    }

    pub(crate) fn insert_raw(&mut self, id: &str, display: &str, raw: &[u8]) {
        self.units.insert(
            id.into(),
            SourceUnit {
                display_path: display.chars().take(512).collect(),
                raw: raw.to_vec(),
                normalized: None,
                raw_offsets: Vec::new(),
                base: None,
            },
        );
    }

    pub(crate) fn normalize(&mut self, id: &str) -> Result<String, (Span, String)> {
        let unit = self.units.get_mut(id).unwrap();
        let raw = &unit.raw;
        let fail = |start: usize, end: usize, message: &str| (Span { start, end }, message.into());
        if let Err(error) = std::str::from_utf8(raw) {
            let start = error.valid_up_to();
            return Err(fail(
                start,
                (start + error.error_len().unwrap_or(1)).min(raw.len()),
                "invalid UTF-8 source",
            ));
        }
        let mut i = if raw.starts_with(&[0xef, 0xbb, 0xbf]) {
            3
        } else {
            0
        };
        let mut bytes = Vec::with_capacity(raw.len());
        let mut offsets = vec![i];
        while i < raw.len() {
            if raw[i] == 0 {
                return Err(fail(i, i + 1, "NUL is forbidden in source"));
            }
            if raw[i..].starts_with(&[0xef, 0xbb, 0xbf]) {
                return Err(fail(i, i + 3, "embedded UTF-8 BOM is forbidden"));
            }
            if raw[i] == b'\r' {
                if raw.get(i + 1) != Some(&b'\n') {
                    return Err(fail(
                        i,
                        i + 1,
                        "lone carriage return; use LF or CRLF line endings",
                    ));
                }
                bytes.push(b'\n');
                i += 2;
            } else {
                bytes.push(raw[i]);
                i += 1;
            }
            offsets.push(i);
        }
        let normalized = String::from_utf8(bytes).unwrap();
        unit.normalized = Some(normalized.clone());
        unit.raw_offsets = offsets;
        Ok(normalized)
    }

    pub(crate) fn assign_ranges(&mut self, order: &[String]) -> Result<(), String> {
        let mut base = usize::MAX / 2;
        for id in order {
            let unit = self.units.get_mut(id).ok_or("source-map unit is absent")?;
            let length = unit
                .normalized
                .as_ref()
                .ok_or("source-map unit is not normalized")?
                .len();
            unit.base = Some(base);
            base = base
                .checked_add(length)
                .and_then(|n| n.checked_add(1))
                .ok_or("source-map range overflow")?;
        }
        Ok(())
    }

    pub(crate) fn base(&self, id: &str) -> usize {
        self.units[id].base.unwrap()
    }

    pub(crate) fn local(&self, id: &str, span: Span) -> Option<SourceLocation> {
        let unit = self.units.get(id)?;
        let text = unit.normalized.as_ref()?;
        if span.start > span.end
            || span.end > text.len()
            || !text.is_char_boundary(span.start)
            || !text.is_char_boundary(span.end)
        {
            return None;
        }
        Some(SourceLocation {
            module_id: id.into(),
            normalized_span: Some(span),
            raw_span: Span {
                start: unit.raw_offsets[span.start],
                end: unit.raw_offsets[span.end],
            },
        })
    }

    pub(crate) fn normalized_offset(&self, id: &str, raw: usize) -> Option<usize> {
        self.units.get(id)?.raw_offsets.binary_search(&raw).ok()
    }

    pub fn locate(&self, span: Span) -> Option<SourceLocation> {
        if span.start > span.end {
            return None;
        }
        for (id, unit) in &self.units {
            let Some(base) = unit.base else { continue };
            let Some(text) = &unit.normalized else {
                continue;
            };
            let end = base.checked_add(text.len())?;
            if span.start >= base && span.end <= end {
                return self.local(
                    id,
                    Span {
                        start: span.start - base,
                        end: span.end - base,
                    },
                );
            }
        }
        None
    }

    pub fn render(&self, location: &SourceLocation, message: &str) -> String {
        let unknown = || format!("error: {message}");
        let Some(unit) = self.units.get(&location.module_id) else {
            return unknown();
        };
        let (text, pos) = if let Some(span) = location.normalized_span {
            if self.local(&location.module_id, span).as_ref() != Some(location) {
                return unknown();
            }
            (unit.normalized.as_ref().unwrap().clone(), span.start)
        } else {
            let span = location.raw_span;
            if span.start > span.end || span.end > unit.raw.len() {
                return unknown();
            }
            let prefix = String::from_utf8_lossy(&unit.raw[..span.start]);
            (
                String::from_utf8_lossy(&unit.raw).into_owned(),
                prefix.len(),
            )
        };
        if pos > text.len() || !text.is_char_boundary(pos) {
            return unknown();
        }
        let prefix = &text[..pos];
        let line = prefix.bytes().filter(|b| *b == b'\n').count() + 1;
        let before = prefix.rsplit('\n').next().unwrap_or("");
        let column = before.chars().count() + 1;
        let line_text = text
            .split('\n')
            .nth(line - 1)
            .unwrap_or("")
            .trim_end_matches('\r');
        let skip = (column - 1).saturating_sub(100);
        let shown: String = line_text.chars().skip(skip).take(200).collect();
        let caret: String = before
            .chars()
            .skip(skip)
            .map(|c| if c == '\t' { '\t' } else { ' ' })
            .collect();
        format!(
            "{}:{line}:{column}: error: {message}\n{shown}\n{caret}^",
            unit.display_path
        )
    }
}
