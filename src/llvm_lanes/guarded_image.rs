//! COFF-to-PE correspondence for the opt-in guarded internal lanes module.

use super::{guarded_avx2::{AVX2, SSE2}, kernel_name};
use crate::{plan::Plan, public_image::Image, public_object::{Object, Relocation}, Result};

fn reject(reason: &str) -> String {
    format!("guarded lanes linked image rejected: {reason}")
}

fn unique_object_section(object: &Object<'_>, name: &str) -> Result<usize> {
    let mut matches = object.sections().iter().enumerate().filter(|(_, section)| section.name == name);
    let (index, _) = matches.next().ok_or_else(|| reject("missing COFF section"))?;
    if matches.next().is_some() {
        return Err(reject("duplicate COFF section"));
    }
    Ok(index)
}

fn object_symbol(object: &Object<'_>, relocation: &Relocation) -> Result<(usize, usize)> {
    let symbol = object.symbols()[relocation.symbol].as_ref().ok_or_else(|| reject("relocation symbol"))?;
    if symbol.section <= 0 {
        return Err(reject("undefined relocation symbol"));
    }
    Ok((symbol.section as usize - 1, symbol.value))
}

fn text_symbol(object: &Object<'_>, text: usize, name: &str) -> Result<usize> {
    let mut symbols = object.symbols().iter().flatten().filter(|symbol| symbol.name == name);
    let symbol = symbols.next().ok_or_else(|| reject("missing COFF code symbol"))?;
    if symbols.next().is_some() || symbol.section != text as i16 + 1
        || symbol.value >= object.sections()[text].size
    {
        return Err(reject("COFF code symbol extent"));
    }
    Ok(symbol.value)
}

fn word(bytes: &[u8], offset: usize) -> Result<[u8; 4]> {
    bytes.get(offset..offset.checked_add(4).ok_or_else(|| reject("word overflow"))?)
        .and_then(|word| word.try_into().ok()).ok_or_else(|| reject("word exceeds section"))
}

fn bind_text(object: &Object<'_>, image: &Image<'_>, text: usize, linked_rva: usize, linked_len: usize) -> Result<()> {
    let input = object.raw_section(text)?;
    let output = image.bytes_at(linked_rva, linked_len, true)?;
    if input.len() != output.len() {
        return Err(reject("executable extent differs from the object"));
    }
    let mut owners = vec![None; object.sections().len()];
    owners[text] = Some(linked_rva);
    let mut relocations: Vec<_> = object.sections()[text].relocations.iter().collect();
    relocations.sort_unstable_by_key(|relocation| relocation.offset);
    let mut cursor = 0;
    for relocation in relocations {
        let at = relocation.offset;
        if !(4..=9).contains(&relocation.kind) || at < cursor || at >= input.len() {
            return Err(reject("invalid or overlapping code relocation"));
        }
        if input[cursor..at] != output[cursor..at] {
            return Err(reject("executable bytes differ from the object"));
        }
        let (section, symbol) = object_symbol(object, relocation)?;
        let addend = i32::from_le_bytes(word(input, at)?) as i64;
        let displacement = i32::from_le_bytes(word(output, at)?) as i64;
        let target_offset = symbol as i64 + addend;
        if target_offset < 0 || target_offset >= object.sections()[section].size as i64 {
            return Err(reject("relocation target outside the object section"));
        }
        let next_pc = (linked_rva + at + usize::from(relocation.kind)) as i64;
        let base = usize::try_from(next_pc + displacement - target_offset)
            .map_err(|_| reject("relative relocation out of range"))?;
        if let Some(owner) = owners[section] {
            if owner != base {
                return Err(reject("relocations disagree on the section placement"));
            }
        } else {
            if !object.sections()[section].name.starts_with(".rdata") {
                return Err(reject("code relocation targets a non-constant section"));
            }
            let data = object.raw_section(section)?;
            let (linked_section, _) = image.locate(base, data.len(), false)?;
            let linked = &image.sections()[linked_section];
            if linked.name != *b".rdata\0\0"
                || base - linked.rva + data.len() > linked.virtual_size
                || image.bytes_at(base, data.len(), false)? != data
            {
                return Err(reject("relocation does not resolve to the exact constant section"));
            }
            owners[section] = Some(base);
        }
        cursor = at + 4;
    }
    if input[cursor..] != output[cursor..] {
        return Err(reject("executable bytes differ from the object"));
    }
    Ok(())
}

fn bind_unwind(object: &Object<'_>, image: &Image<'_>, text: usize, text_rva: usize) -> Result<Vec<(usize, usize)>> {
    let pdata = unique_object_section(object, ".pdata")?;
    let xdata = unique_object_section(object, ".xdata")?;
    let input = object.raw_section(pdata)?;
    let xdata_bytes = object.raw_section(xdata)?;
    let (rva, length) = image.header().directories[3];
    let output = image.bytes_at(rva as usize, length as usize, false)?;
    let pdata_section = &image.sections()[image.locate(rva as usize, output.len(), false)?.0];
    if pdata_section.name != *b".pdata\0\0" || pdata_section.rva != rva as usize
        || pdata_section.virtual_size != output.len() || input.len() != output.len()
        || !object.sections()[xdata].relocations.is_empty() || input.len() % 12 != 0
    {
        return Err(reject("unwind section inventory"));
    }
    let relocations = &object.sections()[pdata].relocations;
    if relocations.len() != input.len() / 4 {
        return Err(reject("unwind relocation inventory"));
    }
    let mut linked = Vec::with_capacity(relocations.len());
    let mut unwind_owner = None;
    for relocation in relocations {
        let at = relocation.offset;
        if relocation.kind != 3 || at % 4 != 0 {
            return Err(reject("invalid unwind relocation"));
        }
        let (section, symbol) = object_symbol(object, relocation)?;
        let offset = symbol.checked_add(u32::from_le_bytes(word(input, at)?) as usize)
            .ok_or_else(|| reject("unwind target overflow"))?;
        let address = u32::from_le_bytes(word(output, at)?) as usize;
        if at % 12 == 8 {
            if section != xdata || offset >= xdata_bytes.len() {
                return Err(reject("unwind target outside COFF unwind data"));
            }
            let owner = address.checked_sub(offset).ok_or_else(|| reject("unwind placement underflow"))?;
            if unwind_owner.replace(owner).is_some_and(|base| base != owner) {
                return Err(reject("unwind records disagree on placement"));
            }
        } else if section != text || address != text_rva + offset || offset > object.sections()[text].size {
            return Err(reject("unwind range differs from object"));
        }
        linked.push(at);
    }
    linked.sort_unstable();
    if !linked.into_iter().eq((0..output.len()).step_by(4)) {
        return Err(reject("missing or repeated unwind relocation"));
    }
    let owner = unwind_owner.ok_or_else(|| reject("missing unwind data"))?;
    let section = &image.sections()[image.locate(owner, xdata_bytes.len(), false)?.0];
    if section.name != *b".rdata\0\0" || owner - section.rva + xdata_bytes.len() > section.virtual_size
        || image.bytes_at(owner, xdata_bytes.len(), false)? != xdata_bytes
    {
        return Err(reject("unwind bytes differ from object"));
    }
    output.chunks_exact(12).map(|row| Ok((
        (u32::from_le_bytes(word(row, 0)?) as usize).checked_sub(text_rva).ok_or_else(|| reject("unwind begin RVA"))?,
        (u32::from_le_bytes(word(row, 4)?) as usize).checked_sub(text_rva).ok_or_else(|| reject("unwind end RVA"))?,
    ))).collect()
}

pub(crate) fn verify(plan: &Plan, object_bytes: &[u8], image_bytes: &[u8]) -> Result<()> {
    let image = Image::read_guarded_lanes(image_bytes, plan.channels.is_some())?;
    let [code, constants, unwind] = image.sections() else {
        return Err(reject("PE section inventory"));
    };
    if code.name != *b".text\0\0\0" || constants.name != *b".rdata\0\0" || unwind.name != *b".pdata\0\0"
        || code.flags != 0x6000_0020 || constants.flags != 0x4000_0040 || unwind.flags != 0x4000_0040
        || image.header().directories.iter().enumerate().any(|(index, value)| index != 0 && index != 3 && *value != (0, 0))
        || image.sections().iter().any(|section| section.virtual_size > section.size)
        || image.sections().windows(2).any(|pair| pair[0].rva + pair[0].size > pair[1].rva || pair[0].raw + pair[0].size > pair[1].raw)
    {
        return Err(reject("PE section placement or directories"));
    }
    let object = Object::read(object_bytes)?;
    let text = unique_object_section(&object, ".text")?;
    if object.sections().iter().enumerate().any(|(index, section)| index != text && section.flags & 0x2000_0000 != 0) {
        return Err(reject("multiple executable COFF sections"));
    }
    for export in image.exports() {
        if export.rva != code.rva + text_symbol(&object, text, export.name)? {
            return Err(reject("export does not resolve to its COFF symbol"));
        }
    }
    bind_text(&object, &image, text, code.rva, code.virtual_size)?;
    let frames = bind_unwind(&object, &image, text, code.rva)?;
    let dispatcher = text_symbol(&object, text, kernel_name(plan))?;
    let sse = text_symbol(&object, text, SSE2)?;
    let avx = text_symbol(&object, text, AVX2)?;
    let (_, dispatch_end) = frames.iter().find(|(start, _)| *start == dispatcher)
        .ok_or_else(|| reject("dispatcher unwind record"))?;
    if sse == avx || sse == dispatcher || avx == dispatcher {
        return Err(reject("guarded kernel symbol alias"));
    }
    let bytes = object.raw_section(text)?;
    let mut targets = Vec::new();
    for relocation in object.sections()[text].relocations.iter()
        .filter(|relocation| dispatcher <= relocation.offset && relocation.offset < *dispatch_end)
    {
        let (section, target) = object_symbol(&object, relocation)?;
        let at = relocation.offset;
        if relocation.kind != 4 || section != text || at == dispatcher || at + 4 > *dispatch_end
            || bytes[at - 1] != 0xe9 || word(bytes, at)? != [0; 4]
        {
            return Err(reject("dispatcher relocation is not a private tail jump"));
        }
        targets.push(target);
    }
    targets.sort_unstable();
    let mut expected = [sse, avx];
    expected.sort_unstable();
    if targets != expected {
        return Err(reject("dispatcher does not target the two exact kernels"));
    }
    Ok(())
}
