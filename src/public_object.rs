//! Offline, bounded standard AMD64 COFF diagnostics. This reader does not
//! authorize a link or replace the independent disassembly/linked-image gates.
//! Stack totals are object unwind declarations, not instruction/epilog proofs.
use crate::{public::MAX_STACK_BYTES, Result};
use std::fmt::Write;

fn bytes(data: &[u8], at: usize, size: usize) -> Result<&[u8]> {
    data.get(at..at.checked_add(size).ok_or("COFF offset overflow")?).ok_or_else(|| "truncated COFF data".into())
}
fn u16_at(data: &[u8], at: usize) -> Result<u16> { Ok(u16::from_le_bytes(bytes(data, at, 2)?.try_into().unwrap())) }
fn u32_at(data: &[u8], at: usize) -> Result<u32> { Ok(u32::from_le_bytes(bytes(data, at, 4)?.try_into().unwrap())) }
fn string(data: &[u8], at: usize) -> Result<String> {
    let tail = data.get(at..).ok_or("COFF string offset out of range")?;
    let end = tail.iter().position(|b| *b == 0).ok_or("unterminated COFF string")?;
    String::from_utf8(tail[..end].to_vec()).map_err(|_| "non-UTF8 COFF name".into())
}
fn quote(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"),
            c if c <= '\u{1f}' => { write!(out, "\\u{:04x}", c as u32).unwrap(); },
            c => out.push(c),
        }
    }
    out.push('"'); out
}

pub(crate) struct Relocation { pub(crate) offset: usize, pub(crate) symbol: usize, pub(crate) kind: u16 }
pub(crate) struct Section { pub(crate) name: String, pub(crate) size: usize, pub(crate) raw: usize, pub(crate) flags: u32, pub(crate) relocations: Vec<Relocation> }
pub(crate) struct Symbol { pub(crate) name: String, pub(crate) value: usize, pub(crate) section: i16, pub(crate) storage: u8 }
/// Parsed raw facts, not link or address authorization. Constructed only from bytes.
pub(crate) struct Object<'a> { data: &'a [u8], sections: Vec<Section>, symbols: Vec<Option<Symbol>> }

impl<'a> Object<'a> {
    pub(crate) fn read(data: &'a [u8]) -> Result<Self> {
        if u16_at(data, 0)? != 0x8664 || u16_at(data, 16)? != 0 { return Err("only standard AMD64 COFF objects supported".into()); }
        let count = u16_at(data, 2)? as usize;
        if !(1..=96).contains(&count) { return Err("COFF section count outside diagnostic scope".into()); }
        let headers_end = 20 + count * 40;
        bytes(data, 0, headers_end)?;
        let symbol_at = u32_at(data, 8)? as usize;
        let symbol_count = u32_at(data, 12)? as usize;
        if symbol_at < headers_end || symbol_count == 0 { return Err("COFF symbol table missing or overlaps headers".into()); }
        let symbol_bytes = symbol_count.checked_mul(18).ok_or("COFF symbol extent overflow")?;
        bytes(data, symbol_at, symbol_bytes)?;
        let strings_at = symbol_at.checked_add(symbol_bytes).ok_or("COFF string extent overflow")?;
        let strings_size = u32_at(data, strings_at)? as usize;
        if strings_size < 4 { return Err("invalid COFF string table size".into()); }
        let strings = bytes(data, strings_at, strings_size)?;
        let name = |value: &[u8], section: bool| -> Result<String> {
            if section && value[0] == b'/' {
                let end = value.iter().position(|b| *b == 0).unwrap_or(8);
                let index = std::str::from_utf8(&value[1..end]).map_err(|_| "invalid COFF long section name")?
                    .parse::<usize>().map_err(|_| "invalid COFF long section name")?;
                if index < 4 { return Err("COFF string offset before names".into()); }
                string(strings, index)
            } else if !section && value[..4] == [0; 4] {
                let index = u32_at(value, 4)? as usize;
                if index < 4 { return Err("COFF string offset before names".into()); }
                string(strings, index)
            } else {
                let end = value.iter().position(|b| *b == 0).unwrap_or(8);
                String::from_utf8(value[..end].to_vec()).map_err(|_| "non-UTF8 COFF name".into())
            }
        };
        let mut sections = Vec::new();
        for index in 0..count {
            let at = 20 + index * 40;
            let size = u32_at(data, at + 16)? as usize;
            let raw = u32_at(data, at + 20)? as usize;
            let relocation_at = u32_at(data, at + 24)? as usize;
            let relocation_count = u16_at(data, at + 32)? as usize;
            let flags = u32_at(data, at + 36)?;
            if flags & 0x0100_0000 != 0 { return Err("extended COFF relocation counts unsupported".into()); }
            if size != 0 {
                if raw == 0 {
                    if flags & 0x80 == 0 { return Err("COFF initialized section has no raw data".into()); }
                } else {
                    if raw < headers_end { return Err("COFF section overlaps headers".into()); }
                    bytes(data, raw, size)?;
                }
            }
            let mut relocations = Vec::new();
            if relocation_count != 0 {
                if relocation_at < headers_end { return Err("COFF relocation table overlaps headers".into()); }
                bytes(data, relocation_at, relocation_count * 10)?;
                for row in 0..relocation_count {
                    let at = relocation_at + row * 10;
                    let offset = u32_at(data, at)? as usize;
                    let symbol = u32_at(data, at + 4)? as usize;
                    if offset >= size || symbol >= symbol_count || relocations.iter().any(|r: &Relocation| r.offset == offset) {
                        return Err("invalid/duplicate COFF relocation target".into());
                    }
                    relocations.push(Relocation { offset, symbol, kind: u16_at(data, at + 8)? });
                }
            }
            let section_name = name(bytes(data, at, 8)?, true)?;
            sections.push(Section { name: section_name, size, raw, flags, relocations });
        }
        let mut symbols: Vec<Option<Symbol>> = (0..symbol_count).map(|_| None).collect();
        let mut index = 0;
        while index < symbol_count {
            let at = symbol_at + index * 18;
            let aux = data[at + 17] as usize;
            if aux >= symbol_count - index { return Err("COFF auxiliary symbols exceed table".into()); }
            let section = u16_at(data, at + 12)? as i16;
            let value = u32_at(data, at + 8)? as usize;
            if section < -2 || section as i32 > count as i32 || (section > 0 && value > sections[section as usize - 1].size) {
                return Err("COFF symbol section/value out of range".into());
            }
            symbols[index] = Some(Symbol { name: name(bytes(data, at, 8)?, false)?, value, section, storage: data[at + 16] });
            index += 1 + aux;
        }
        for section in &sections {
            for relocation in &section.relocations {
                if symbols[relocation.symbol].is_none() { return Err("COFF relocation names auxiliary symbol".into()); }
            }
        }
        Ok(Self { data, sections, symbols })
    }
    pub(crate) fn data(&self) -> &'a [u8] { self.data }
    pub(crate) fn sections(&self) -> &[Section] { &self.sections }
    pub(crate) fn symbols(&self) -> &[Option<Symbol>] { &self.symbols }
    pub(crate) fn raw_section(&self, section: usize) -> Result<&'a [u8]> {
        if section >= self.sections.len() { return Err("COFF section index out of range".into()); }
        self.section_bytes(section)
    }
    fn section_bytes(&self, section: usize) -> Result<&'a [u8]> {
        let section = &self.sections[section];
        if section.raw == 0 { return Err("COFF target is not backed by raw bytes".into()); }
        bytes(self.data, section.raw, section.size)
    }
    fn address(&self, section: usize, offset: usize) -> Result<(usize, usize)> {
        let s = &self.sections[section];
        let relocation = s.relocations.iter().find(|r| r.offset == offset).ok_or("missing COFF unwind address relocation")?;
        if relocation.kind != 3 { return Err("COFF unwind address requires AMD64 ADDR32NB".into()); }
        let symbol = self.symbols[relocation.symbol].as_ref().unwrap();
        if symbol.section <= 0 { return Err("COFF unwind address requires defined symbol".into()); }
        let target = symbol.section as usize - 1;
        let value = symbol.value.checked_add(u32_at(self.section_bytes(section)?, offset)? as usize).ok_or("COFF address overflow")?;
        if value > self.sections[target].size { return Err("COFF unwind target out of range".into()); }
        Ok((target, value))
    }
    fn frames(&self) -> Result<Vec<Frame>> {
        let mut result: Vec<Frame> = Vec::new();
        for (index, section) in self.sections.iter().enumerate().filter(|(_, s)| s.name == ".pdata" || s.name.starts_with(".pdata$")) {
            let data = self.section_bytes(index)?;
            if data.len() % 12 != 0 || section.relocations.len() != data.len() / 4 { return Err("invalid COFF runtime function table".into()); }
            for at in (0..data.len()).step_by(12) {
                let (code, begin) = self.address(index, at)?;
                let (end_section, end) = self.address(index, at + 4)?;
                let (unwind_section, unwind) = self.address(index, at + 8)?;
                if code != end_section || begin >= end || self.sections[code].flags & 0x2000_0000 == 0
                    || self.sections[unwind_section].flags & 0x2000_0000 != 0 || unwind % 4 != 0
                    || result.iter().any(|f| f.code_section == code && begin < f.end && end > f.begin) {
                    return Err("invalid/overlapping COFF runtime function range".into());
                }
                self.section_bytes(code)?;
                let (allocation, pushes) = unwind_totals(self.section_bytes(unwind_section)?, unwind, end - begin)?;
                let function = self.symbols.iter().flatten().find(|s| s.section == code as i16 + 1 && s.value == begin && s.storage == 2)
                    .map_or_else(|| format!("{}+0x{begin:x}", self.sections[code].name), |s| s.name.clone());
                result.push(Frame { function, section: self.sections[code].name.clone(), code_section: code, begin, end, allocation, pushes });
            }
        }
        Ok(result)
    }
}

struct Frame { function: String, section: String, code_section: usize, begin: usize, end: usize, allocation: usize, pushes: usize }
fn unwind_totals(data: &[u8], at: usize, length: usize) -> Result<(usize, usize)> {
    let header = bytes(data, at, 4)?;
    if header[0] != 1 || header[3] != 0 { return Err("only unchained version-1 fixed-frame unwind supported".into()); }
    let prolog = header[1] as usize;
    let count = header[2] as usize;
    if prolog > length { return Err("COFF unwind prolog exceeds function".into()); }
    // Include the padding slot in the checked extent; it is not an operation.
    let codes = bytes(data, at + 4, ((count + 1) & !1) * 2)?;
    let mut index = 0;
    let mut previous = prolog;
    let mut allocation = 0usize;
    let mut pushes = 0usize;
    let mut saves = Vec::new();
    while index < count {
        let offset = codes[index * 2] as usize;
        let op = codes[index * 2 + 1] & 15;
        let info = codes[index * 2 + 1] >> 4;
        if offset == 0 || offset > previous { return Err("invalid COFF unwind code order".into()); }
        previous = offset;
        index += 1;
        let extra = match op {
            0 => { if !matches!(info, 3|5|6|7|12..=15) { return Err("invalid COFF unwind push register".into()); } pushes += 8; 0 },
            1 => match info { 0 => 1, 1 => 2, _ => return Err("invalid COFF large allocation form".into()) },
            2 => { allocation = allocation.checked_add(info as usize * 8 + 8).ok_or("COFF stack overflow")?; 0 },
            4|5 => { if !matches!(info, 3|5|6|7|12..=15) { return Err("invalid COFF saved GP register".into()); } if op == 4 { 1 } else { 2 } },
            8|9 => { if !(6..=15).contains(&info) { return Err("invalid COFF saved XMM register".into()); } if op == 8 { 1 } else { 2 } },
            _ => return Err("unsupported COFF unwind operation".into()),
        };
        if extra > count - index { return Err("truncated COFF unwind operand slots".into()); }
        if extra != 0 {
            let word = if extra == 1 { u16_at(codes, index * 2)? as usize } else { u32_at(codes, index * 2)? as usize };
            if op == 1 {
                let amount = if info == 0 { word * 8 } else { word };
                if amount == 0 || amount % 8 != 0 { return Err("invalid COFF unwind allocation".into()); }
                allocation = allocation.checked_add(amount).ok_or("COFF stack overflow")?;
            } else {
                let width = if op == 8 || op == 9 { 16 } else { 8 };
                let offset = if extra == 1 { word * width } else { word };
                saves.push((offset, width));
            }
        }
        index += extra;
    }
    let total = allocation.checked_add(pushes).ok_or("COFF stack overflow")?;
    if saves.iter().any(|(offset, width)| offset.checked_add(*width).is_none_or(|end| end > total)) {
        return Err("COFF unwind save outside declared frame".into());
    }
    Ok((allocation, pushes))
}

struct Call { section: String, offset: Option<usize>, classification: &'static str, symbol: Option<String>, relocation: Option<u16> }
fn call_lines(disassembly: &str) -> Vec<Call> {
    let mut section = String::new();
    let mut calls = Vec::new();
    for line in disassembly.lines() {
        if let Some(name) = line.strip_prefix("Disassembly of section ").and_then(|s| s.strip_suffix(':')) { section = name.into(); }
        if !line.split_whitespace().any(|w| matches!(w, "call"|"callq")) { continue; }
        let offset = line.trim().split_once(':').and_then(|(s, _)| usize::from_str_radix(s, 16).ok());
        calls.push(Call { section: section.clone(), offset, classification: "unresolved_call", symbol: None, relocation: None });
    }
    calls
}

pub(crate) struct Report { frames: Vec<Frame>, calls: Vec<Call>, error: Option<String>, context: usize }
pub(crate) fn inspect(data: &[u8], disassembly: &str, context: usize) -> Report {
    let mut calls = call_lines(disassembly);
    let result = (|| -> Result<Vec<Frame>> {
        let object = Object::read(data)?;
        let frames = object.frames()?;
        // Classification joins the original call-gate rows to raw instructions
        // and relocations. A printed annotation alone never establishes a target.
        let mut call_index = 0;
        for line in disassembly.lines().filter(|line| line.split_whitespace().any(|w| matches!(w, "call"|"callq"))) {
            let call = &mut calls[call_index]; call_index += 1;
            let Some(offset) = call.offset else { continue; };
            let mut matches = object.sections.iter().enumerate().filter(|(_, s)| s.name == call.section && s.flags & 0x2000_0000 != 0);
            let Some((section_index, _)) = matches.next() else { continue; };
            if matches.next().is_some() { continue; }
            let section = &object.sections[section_index];
            let raw = object.section_bytes(section_index)?;
            let Some((_, row)) = line.split_once(':') else { continue; };
            let instruction: Vec<u8> = row.split_whitespace().take_while(|s| s.len() == 2 && s.bytes().all(|c| c.is_ascii_hexdigit()))
                .filter_map(|s| u8::from_str_radix(s, 16).ok()).collect();
            if instruction.is_empty() || raw.get(offset..offset.saturating_add(instruction.len())) != Some(instruction.as_slice()) { continue; }
            let opcode = instruction.iter().position(|byte| !matches!(*byte, 0x26|0x2e|0x36|0x3e|0x64|0x65|0x66|0x67|0xf2|0xf3|0x40..=0x4f));
            if opcode.is_some_and(|at| instruction[at] == 0xff && instruction.get(at + 1).is_some_and(|modrm| matches!((modrm >> 3) & 7, 2|3))) {
                call.classification = "indirect_call";
            }
            if instruction.len() != 5 || instruction[0] != 0xe8 { continue; }
            let Some(relocation) = section.relocations.iter().find(|r| r.offset == offset + 1) else { continue; };
            let symbol = object.symbols[relocation.symbol].as_ref().unwrap();
            call.symbol = Some(symbol.name.clone()); call.relocation = Some(relocation.kind);
            if relocation.kind == 4 && instruction[1..] == [0; 4] && symbol.section == 0 && symbol.value == 0 && symbol.storage == 2 {
                call.classification = if symbol.name == "__chkstk" { "stack_probe" } else { "helper_call" };
            }
        }
        Ok(frames)
    })();
    match result { Ok(frames) => Report { frames, calls, error: None, context },
        Err(error) => Report { frames: Vec::new(), calls: call_lines(disassembly), error: Some(error), context } }
}

impl Report {
    pub(crate) fn json(&self) -> String {
        let status = if self.error.is_some() { "unavailable" } else { "complete" };
        let gate = if self.calls.is_empty() { "passed" } else { "rejected" };
        let error = self.error.as_ref().map_or_else(|| "null".into(), |e| quote(e));
        let mut out = format!("{{\n  \"schema\":1,\n  \"status\":\"{status}\",\n  \"diagnostic_error\":{error},\n  \"stack_source\":\"coff-unwind\",\n  \"machine_instructions_verified\":false,\n  \"linked_image_admission\":\"not-checked\",\n  \"stack_bound_exclusive\":{MAX_STACK_BYTES},\n  \"context_bookkeeping_bytes\":{},\n  \"prelink_call_gate\":\"{gate}\",\n  \"disassembly_call_count\":{},\n  \"object_unwind_frames\":[", self.context, self.calls.len());
        for (index, f) in self.frames.iter().enumerate() {
            if index != 0 { out.push(','); }
            write!(out, "\n    {{\"function\":{},\"section\":{},\"begin\":{},\"end\":{},\"allocation_bytes\":{},\"push_bytes\":{},\"total_bytes\":{}}}", quote(&f.function), quote(&f.section), f.begin, f.end, f.allocation, f.pushes, f.allocation + f.pushes).unwrap();
        }
        out.push_str("\n  ],\n  \"calls\":[");
        for (index, c) in self.calls.iter().enumerate() {
            if index != 0 { out.push(','); }
            let evidence = if matches!(c.classification, "stack_probe"|"helper_call") { "coff-e8-rel32-undefined-external" } else { "disassembly-only" };
            write!(out, "\n    {{\"section\":{},\"offset\":{},\"classification\":{},\"symbol\":{},\"relocation_type\":{},\"evidence\":{}}}", quote(&c.section), c.offset.map_or_else(|| "null".into(), |n| n.to_string()), quote(c.classification), c.symbol.as_ref().map_or_else(|| "null".into(), |s| quote(s)), c.relocation.map_or_else(|| "null".into(), |n| n.to_string()), quote(evidence)).unwrap();
        }
        out.push_str("\n  ]\n}\n"); out
    }
    pub(crate) fn rejection_detail(&self) -> String {
        let mut out = String::new();
        for call in self.calls.iter().take(4) {
            write!(out, "; {} {} at {}+{}", call.classification, call.symbol.as_deref().unwrap_or("unknown target"), call.section,
                call.offset.map_or_else(|| "unknown offset".into(), |offset| format!("0x{offset:x}"))).unwrap();
        }
        if let Some(frame) = self.frames.iter().max_by_key(|f| f.allocation + f.pushes) {
            write!(out, "; object unwind {}: {} allocation + {} pushes = {} bytes (must be below {MAX_STACK_BYTES})", frame.function, frame.allocation, frame.pushes, frame.allocation + frame.pushes).unwrap();
        }
        if let Some(error) = &self.error { write!(out, "; object diagnostics unavailable: {error}").unwrap(); }
        write!(out, "; context bookkeeping {} bytes; no fallback attempted", self.context).unwrap(); out
    }
}
