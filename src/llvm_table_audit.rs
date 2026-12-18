//! Offline admission of exact public mono SSA LLVM 22.1.8 table profiles.
//! The seven retained tuples are qualified at frontend revisions a3fe and 92a9a07c.
//! This closed profile requires retained map input; unsupported source, operation,
//! backend, lane and tool forms refuse. It is not generic LLVM certification.
//! Builders, default output and the existing storage audit remain unchanged.
use crate::{public_image::Image, public_object::Object, Result};
use musicalqlang::ir::Program;

pub use crate::llvm_table_object::ObjectFacts;

#[path = "llvm_table_o3.rs"]
mod o3;
pub use o3::{audit_linked_o3, audit_object_o3, audit_wrapped_linked_o3, audit_wrapped_object_o3,
    audit_lerp_linked_o3, audit_lerp_object_o3, LerpO3LinkedFacts, LerpO3ObjectFacts,
    audit_cycle_linked_o3, audit_cycle_object_o3, CycleO3LinkedFacts, CycleO3ObjectFacts,
    audit_lanes_linked_o3, audit_lanes_object_o3, LanesO3LinkedFacts, LanesO3ObjectFacts,
    audit_event_cycle_linked_o3, audit_event_cycle_object_o3, EventCycleO3LinkedFacts, EventCycleO3ObjectFacts,
    O3LinkedFacts, O3ObjectFacts, WrappedO3LinkedFacts, WrappedO3ObjectFacts};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkedFacts {
    image_base: u64,
    text_rva: usize,
    text_bytes: usize,
    table_rva: usize,
    table_bytes: usize,
    displacement_rva: usize,
    rip_end_rva: usize,
    target_rva: usize,
    upper_bound: u32,
    load_width: usize,
    element_scale: usize,
    function_count: usize,
    runtime_function_count: usize,
    maximum_stack_bytes: usize,
}

impl LinkedFacts {
    pub fn image_base(&self) -> u64 { self.image_base }
    pub fn text_rva(&self) -> usize { self.text_rva }
    pub fn text_bytes(&self) -> usize { self.text_bytes }
    pub fn table_rva(&self) -> usize { self.table_rva }
    pub fn table_bytes(&self) -> usize { self.table_bytes }
    pub fn displacement_rva(&self) -> usize { self.displacement_rva }
    pub fn rip_end_rva(&self) -> usize { self.rip_end_rva }
    pub fn target_rva(&self) -> usize { self.target_rva }
    pub fn upper_bound(&self) -> u32 { self.upper_bound }
    pub fn load_width(&self) -> usize { self.load_width }
    pub fn element_scale(&self) -> usize { self.element_scale }
    pub fn function_count(&self) -> usize { self.function_count }
    pub fn runtime_function_count(&self) -> usize { self.runtime_function_count }
    pub fn maximum_stack_bytes(&self) -> usize { self.maximum_stack_bytes }
}

fn fail(message: &str) -> String { format!("LLVM table linked rejected: {message}") }
fn map_fail(message: &str) -> String { format!("LLVM table map rejected: {message}") }
fn end(at: usize, size: usize) -> Result<usize> { at.checked_add(size).ok_or_else(|| fail("extent overflow")) }
fn word(data: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(data.get(at..end(at, 4)?).ok_or_else(|| fail("truncated word extent"))?.try_into().unwrap()))
}

struct Contribution<'a> { section: usize, offset: usize, size: usize, name: &'a str, class: &'a str }
struct Anchor<'a> { section: usize, offset: usize, name: &'a str, absolute: u64 }
struct Map<'a> { image_base: u64, contributions: Vec<Contribution<'a>>, publics: Vec<Anchor<'a>>, table: Anchor<'a> }

fn hex(text: &str, width: usize) -> Result<u64> {
    if text.len() != width || !text.bytes().all(|b| b.is_ascii_hexdigit()) { return Err(map_fail("hexadecimal field width or spelling")); }
    u64::from_str_radix(text, 16).map_err(|_| map_fail("hexadecimal field overflow"))
}

fn address(text: &str) -> Result<(usize, usize)> {
    let (section, offset) = text.split_once(':').ok_or_else(|| map_fail("section:offset field"))?;
    Ok((hex(section, 4)? as usize, hex(offset, 8)? as usize))
}

fn fields(text: &str, count: usize) -> Result<Vec<&str>> {
    let fields: Vec<_> = text.split_whitespace().collect();
    if fields.len() != count { return Err(map_fail("record field count")); }
    Ok(fields)
}

fn contribution(line: &str) -> Result<Contribution<'_>> {
    let f = fields(line, 4)?;
    let (section, offset) = address(f[0])?;
    let size = hex(f[1].strip_suffix('H').ok_or_else(|| map_fail("contribution length suffix"))?, 8)? as usize;
    Ok(Contribution { section, offset, size, name: f[2], class: f[3] })
}

fn anchor<'a>(line: &'a str, object_name: &str) -> Result<Anchor<'a>> {
    let f = fields(line, 4)?;
    if f[3] != object_name { return Err(map_fail("anchor input object identity")); }
    let (section, offset) = address(f[0])?;
    Ok(Anchor { section, offset, name: f[1], absolute: hex(f[2], 16)? })
}

fn read_map(text: &str, public_count: usize) -> Result<Map<'_>> {
    read_map_for(text, public_count, "public-llvm", "public-llvm.obj")
}

fn read_map_for<'a>(text: &'a str, public_count: usize, image_name: &str, object_name: &str) -> Result<Map<'a>> {
    if text.len() > 16_384 { return Err(map_fail("input exceeds narrow map bound")); }
    let mut lines = Vec::new();
    let mut count = 0;
    for line in text.lines() {
        count += 1;
        if count > 64 || line.len() > 256 || !line.bytes().all(|b| b == b'\t' || (0x20..=0x7e).contains(&b)) {
            return Err(map_fail("line bound or unsupported characters"));
        }
        let line = line.trim();
        if !line.is_empty() { lines.push(line); }
    }
    let public_end = 10 + public_count;
    if lines.len() != public_end + 3 || lines[0] != image_name { return Err(map_fail("profile record inventory")); }
    let timestamp = lines[1].strip_prefix("Timestamp is 00000000 (").and_then(|s| s.strip_suffix(')'))
        .ok_or_else(|| map_fail("deterministic timestamp record"))?;
    if timestamp.is_empty() || timestamp.contains(['(', ')']) { return Err(map_fail("timestamp annotation")); }
    let base = fields(lines[2], 5)?;
    if base[..4] != ["Preferred", "load", "address", "is"] { return Err(map_fail("preferred image base record")); }
    if fields(lines[3], 4)? != ["Start", "Length", "Name", "Class"]
        || fields(lines[9], 6)? != ["Address", "Publics", "by", "Value", "Rva+Base", "Lib:Object"]
        || fields(lines[public_end], 4)? != ["entry", "point", "at", "0000:00000000"]
        || fields(lines[public_end + 1], 2)? != ["Static", "symbols"] {
        return Err(map_fail("map header or entry-point profile"));
    }
    let contributions = lines[4..9].iter().map(|line| contribution(line)).collect::<Result<Vec<_>>>()?;
    let publics = lines[10..public_end].iter().map(|line| anchor(line, object_name)).collect::<Result<Vec<_>>>()?;
    Ok(Map { image_base: hex(base[4], 16)?, contributions, publics, table: anchor(lines[public_end + 2], object_name)? })
}

fn geometry(image: &Image<'_>) -> Result<()> {
    let h = image.header();
    let sections = image.sections();
    if sections.len() != 3 { return Err(fail("unsupported image section inventory")); }
    let table = &sections[1];
    if table.flags & 0x8000_0000 != 0 { return Err(fail("writable table resource placement")); }
    if table.flags & 0x2000_0000 != 0 { return Err(fail("executable table resource placement")); }
    if end(4, 12)? > table.virtual_size || end(4, 12)? > table.size { return Err(fail("table resource extent exceeds virtual or backed section")); }
    for (i, s) in sections.iter().enumerate() {
        if s.flags & 0x8000_0000 != 0 { return Err(fail("writable image section")); }
        if s.raw < h.headers_size as usize || end(s.raw, s.size)? > image.data().len()
            || s.rva < h.headers_size as usize || end(s.rva, s.virtual_size.max(s.size))? > h.image_size as usize {
            return Err(fail("image section extent or header overlap"));
        }
        for other in &sections[..i] {
            let raw_overlap = s.raw < end(other.raw, other.size)? && other.raw < end(s.raw, s.size)?;
            let virtual_overlap = s.rva < end(other.rva, other.virtual_size)? && other.rva < end(s.rva, s.virtual_size)?;
            let backed_overlap = s.rva < end(other.rva, other.size.max(other.virtual_size))?
                && other.rva < end(s.rva, s.size.max(s.virtual_size))?;
            if raw_overlap || virtual_overlap || backed_overlap { return Err(fail("overlapping raw or virtual image ownership")); }
        }
    }
    if h.machine != 0x8664 || h.timestamp != 0 || h.characteristics != 0x2022 || h.entry_rva != 0
        || h.image_base != 0x180000000 || h.image_size != 0x4000 || h.headers_size != 0x400
        || h.section_alignment != 0x1000 || h.file_alignment != 0x200 || h.dll_characteristics != 0x160 {
        return Err(fail("image header profile"));
    }
    let expected = [(b".text\0\0\0", 0x1000, 0x6df, 0x400, 0x800, 0x60000020),
        (b".rdata\0\0", 0x2000, 0xfc, 0xc00, 0x200, 0x40000040),
        (b".pdata\0\0", 0x3000, 0x48, 0xe00, 0x200, 0x40000040)];
    for (s, (name, rva, virtual_size, raw, size, flags)) in sections.iter().zip(expected) {
        if &s.name != name || s.rva != rva || s.virtual_size != virtual_size || s.raw != raw || s.size != size || s.flags != flags {
            return Err(fail("section geometry or executable-placement profile"));
        }
    }
    if image.data().len() != 0x1000 { return Err(fail("unaccounted image file extent")); }
    for (index, directory) in h.directories.iter().enumerate() {
        let expected = match index { 0 => (0x2010, 0xba), 3 => (0x3000, 0x48), _ => (0, 0) };
        if *directory != expected { return Err(fail("image directory profile")); }
    }
    Ok(())
}

fn contribution_rva(image: &Image<'_>, row: &Contribution<'_>, section: usize, offset: usize, size: usize, name: &str, class: &str) -> Result<usize> {
    if row.section != section + 1 || row.offset != offset || row.size != size || row.name != name || row.class != class {
        return Err(map_fail(&format!("contribution identity or extent: {name}")));
    }
    let s = image.sections().get(section).ok_or_else(|| map_fail("output section index"))?;
    if end(offset, size)? > s.virtual_size || end(offset, size)? > s.size { return Err(map_fail("contribution exceeds output virtual extent")); }
    end(s.rva, offset)
}

fn anchor_rva(image: &Image<'_>, row: &Anchor<'_>, section: usize, offset: usize, name: &str) -> Result<usize> {
    let s = image.sections().get(section).ok_or_else(|| map_fail("anchor section index"))?;
    let rva = end(s.rva, offset)?;
    let absolute = image.header().image_base.checked_add(rva as u64).ok_or_else(|| map_fail("anchor absolute-address overflow"))?;
    if row.section != section + 1 || row.offset != offset || row.name != name || row.absolute != absolute || offset >= s.virtual_size {
        return Err(map_fail(&format!("anchor identity or address: {name}")));
    }
    Ok(rva)
}

fn join_pdata(object: &Object<'_>, facts: &ObjectFacts, image: &Image<'_>, text_rva: usize, xdata_rva: usize, pdata_rva: usize) -> Result<usize> {
    let section = &object.sections()[facts.pdata_section];
    let original = object.raw_section(facts.pdata_section)?;
    let linked = image.bytes_at(pdata_rva, original.len(), false)?;
    if original.len() != 72 || section.relocations.len() != 18 { return Err(fail("runtime-function object inventory")); }
    for at in (0..original.len()).step_by(4) {
        let relocation = section.relocations.iter().find(|r| r.offset == at).ok_or_else(|| fail("runtime-function relocation coverage"))?;
        let symbol = object.symbols().get(relocation.symbol).and_then(Option::as_ref).ok_or_else(|| fail("runtime-function relocation symbol"))?;
        let base = if symbol.section == facts.text_section as i16 + 1 { text_rva }
            else if symbol.section == facts.xdata_section as i16 + 1 { xdata_rva }
            else { return Err(fail("runtime-function relocation section")); };
        let expected = end(end(base, symbol.value)?, word(original, at)? as usize)?;
        if relocation.kind != 3 || word(linked, at)? as usize != expected { return Err(fail("linked runtime-function relocation join")); }
    }
    for at in (0..original.len()).step_by(12) {
        let begin = word(original, at)? as usize;
        let function = facts.functions.iter().find(|f| f.offset == begin).ok_or_else(|| fail("runtime-function begin anchor"))?;
        let export = image.exports().iter().find(|e| e.name == function.name).ok_or_else(|| fail("runtime-function export anchor"))?;
        if function.section != facts.text_section || export.rva != end(text_rva, begin)? || word(linked, at)? as usize != export.rva
            || word(linked, at + 4)? as usize != end(text_rva, function.end)?
            || word(linked, at + 8)? as usize != end(xdata_rva, function.unwind_offset)?
            || function.stack_bytes >= crate::public::MAX_STACK_BYTES {
            return Err(fail("runtime-function/export begin/end/unwind join"));
        }
    }
    Ok(original.len() / 12)
}

/// Audits only the fixed a3fe D6Clamp public SSA/LLVM 22.1.8 O0 object profile offline.
/// Unsupported forms refuse; returned observations never authorize another input.
pub fn audit_object(program: &Program, object: &[u8]) -> Result<ObjectFacts> {
    crate::llvm_table_object::audit(program, object)
}

/// Re-audits the fixed Program/object and joins its image to the explicit retained map.
/// This performs no load, builder integration or generic LLVM qualification.
pub fn audit_linked(program: &Program, object: &[u8], image: &[u8], map: &str) -> Result<LinkedFacts> {
    if image.len() != 0x1000 { return Err(fail("image file extent profile")); }
    let facts = audit_object(program, object)?;
    if facts.functions.len() != 6 || facts.text_size != 0x6df || facts.table_size != 12
        || facts.relocation_offset != 0x698 || facts.table_symbol != 23
        || facts.upper_bound != 2 || facts.load_width != 4 || facts.element_scale != 4 {
        return Err(fail("object facts exceed the linked profile"));
    }
    let object = Object::read(object)?;
    let image = Image::read(image)?;
    geometry(&image)?;
    let map = read_map(map, 7)?;
    if map.image_base != image.header().image_base { return Err(map_fail("preferred base differs from actual image")); }
    let text_rva = contribution_rva(&image, &map.contributions[0], 0, 0, facts.text_size, ".text", "CODE")?;
    let flt_section = object.sections().iter().position(|s| s.name == ".rdata").ok_or_else(|| fail("missing object constant anchor"))?;
    let flt_rva = contribution_rva(&image, &map.contributions[1], 1, 0, object.sections()[flt_section].size, ".rdata", "DATA")?;
    let table_rva = contribution_rva(&image, &map.contributions[2], 1, 4, facts.table_size, ".rdata$MQ0000", "DATA")?;
    let xdata_rva = contribution_rva(&image, &map.contributions[3], 1, 0xcc, object.sections()[facts.xdata_section].size, ".xdata", "DATA")?;
    let pdata_rva = contribution_rva(&image, &map.contributions[4], 2, 0, object.sections()[facts.pdata_section].size, ".pdata", "DATA")?;
    if anchor_rva(&image, &map.table, 1, 4, "aud_table_0")? != table_rva { return Err(map_fail("static table/contribution join")); }
    for (index, function) in facts.functions.iter().enumerate() {
        let rva = anchor_rva(&image, &map.publics[index], 0, function.offset, &function.name)?;
        let export = image.exports().iter().find(|e| e.name == function.name).ok_or_else(|| fail("missing function export"))?;
        if export.rva != rva || export.raw != image.locate(rva, 1, true)?.1 { return Err(fail("map/object/export code anchor join")); }
    }
    anchor_rva(&image, &map.publics[6], 1, 0, "_fltused")?;
    let mut exports: Vec<_> = image.exports().iter().collect();
    exports.sort_by_key(|e| e.name);
    if exports.iter().enumerate().any(|(index, export)| export.ordinal_index != index) { return Err(fail("six-export ordinal profile")); }
    let original = object.raw_section(facts.text_section)?;
    let linked = image.bytes_at(text_rva, facts.text_size, true)?;
    let relocation = object.sections()[facts.text_section].relocations.first().ok_or_else(|| fail("missing text relocation"))?;
    let symbol = object.symbols().get(relocation.symbol).and_then(Option::as_ref).ok_or_else(|| fail("missing text relocation symbol"))?;
    if relocation.kind != 4 || relocation.offset != facts.relocation_offset || relocation.symbol != facts.table_symbol
        || symbol.section != facts.table_section as i16 + 1 || symbol.value != 0 || word(original, relocation.offset)? != 0 {
        return Err(fail("object table relocation target or addend"));
    }
    let displacement_rva = end(text_rva, relocation.offset)?;
    let rip_end_rva = end(displacement_rva, 4)?;
    let displacement = word(linked, relocation.offset)? as i32;
    let target = (rip_end_rva as i64).checked_add(i64::from(displacement)).ok_or_else(|| fail("RIP displacement overflow"))?;
    if target != table_rva as i64 { return Err(fail(&format!("wrong RIP table displacement target: {target:#x}, expected {table_rva:#x}"))); }
    let field_end = end(relocation.offset, 4)?;
    for (offset, (a, b)) in original.iter().zip(linked).enumerate() {
        if !(relocation.offset..field_end).contains(&offset) && a != b { return Err(fail("linked code differs outside admitted REL32 field")); }
    }
    if image.bytes_at(table_rva, facts.table_size, false)? != object.raw_section(facts.table_section)? {
        return Err(fail("linked table resource contents or extent"));
    }
    if image.bytes_at(flt_rva, object.sections()[flt_section].size, false)? != object.raw_section(flt_section)?
        || image.bytes_at(xdata_rva, object.sections()[facts.xdata_section].size, false)? != object.raw_section(facts.xdata_section)? {
        return Err(fail("linked constant or unwind-data join"));
    }
    let runtime_function_count = join_pdata(&object, &facts, &image, text_rva, xdata_rva, pdata_rva)?;
    for (index, section) in image.sections().iter().enumerate() {
        let padding = image.data().get(end(section.raw, section.virtual_size)?..end(section.raw, section.size)?)
            .ok_or_else(|| fail("section padding extent"))?;
        let expected = if index == 0 { 0xcc } else { 0 };
        if padding.iter().any(|b| *b != expected) { return Err(fail("extra code or noncanonical section padding")); }
    }
    Ok(LinkedFacts { image_base: image.header().image_base, text_rva, text_bytes: facts.text_size, table_rva,
        table_bytes: facts.table_size, displacement_rva, rip_end_rva, target_rva: target as usize,
        upper_bound: facts.upper_bound, load_width: facts.load_width, element_scale: facts.element_scale,
        function_count: facts.functions.len(), runtime_function_count,
        maximum_stack_bytes: facts.functions.iter().map(|f| f.stack_bytes).max().ok_or_else(|| fail("missing frame facts"))? })
}
