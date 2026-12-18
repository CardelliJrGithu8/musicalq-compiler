// Offline acceptance of compiler-owned six-export images. No native code loads.
use crate::{native_public::{self, PublicEncoding}, public::{EXPORTS,EVENT_EXPORTS,MAX_STACK_BYTES},Result};

#[cfg(all(test, target_os = "windows", target_arch = "x86_64"))]
mod native_encoding_tests;

fn fail(message:&str)->String {format!("public image rejected: {message}")}
fn bytes(data:&[u8],at:usize,size:usize)->Result<&[u8]> {
    data.get(at..at.checked_add(size).ok_or_else(||fail("range overflow"))?).ok_or_else(||fail("truncated file"))
}
fn u16le(data:&[u8],at:usize)->Result<u16>{Ok(u16::from_le_bytes(bytes(data,at,2)?.try_into().unwrap()))}
fn u32le(data:&[u8],at:usize)->Result<u32>{Ok(u32::from_le_bytes(bytes(data,at,4)?.try_into().unwrap()))}
pub(crate) struct Section {pub(crate) name:[u8;8],pub(crate) virtual_size:usize,pub(crate) rva:usize,pub(crate) size:usize,pub(crate) raw:usize,pub(crate) flags:u32}
pub(crate) struct Header {
    pub(crate) machine:u16,pub(crate) timestamp:u32,pub(crate) characteristics:u16,
    pub(crate) image_base:u64,pub(crate) entry_rva:u32,pub(crate) image_size:u32,pub(crate) headers_size:u32,
    pub(crate) section_alignment:u32,pub(crate) file_alignment:u32,pub(crate) dll_characteristics:u16,
    pub(crate) directories:[(u32,u32);16],
}
pub(crate) struct Export<'a> {pub(crate) name:&'a str,pub(crate) ordinal_index:usize,pub(crate) rva:usize,pub(crate) raw:usize}
/// Immutable facts from the existing public-image checks, not table-address authorization.
pub(crate) struct Image<'a> {data:&'a [u8],header:Header,sections:Vec<Section>,exports:Vec<Export<'a>>,maximum_stack:usize}
impl<'a> Image<'a> {
    pub(crate) fn read(data:&'a [u8])->Result<Self>{read_exports(data,&EXPORTS)}
    pub(crate) fn read_events(data:&'a [u8])->Result<Self>{read_exports(data,&EVENT_EXPORTS)}
    pub(crate) fn read_guarded_lanes(data: &'a [u8], multichannel: bool) -> Result<Self> {
        let exports: &[&str] = if multichannel {
            &["mq_process_channels_v1", "mq_query_v1"]
        } else {
            &["mq_process_v1", "mq_query_v1", "mq_tick_v1"]
        };
        read_exports_with(data, exports, &exports[..1], crate::llvm_lanes::MAX_PROBE_DEPTH as usize)
    }
    pub(crate) fn data(&self)->&'a [u8]{self.data}
    pub(crate) fn header(&self)->&Header{&self.header}
    pub(crate) fn sections(&self)->&[Section]{&self.sections}
    pub(crate) fn exports(&self)->&[Export<'a>]{&self.exports}
    pub(crate) fn locate(&self,rva:usize,size:usize,executable:bool)->Result<(usize,usize)>{located(&self.sections,rva,size,executable)}
    pub(crate) fn bytes_at(&self,rva:usize,size:usize,executable:bool)->Result<&'a [u8]>{
        bytes(self.data,self.locate(rva,size,executable)?.1,size)
    }
}
fn located(sections:&[Section],rva:usize,size:usize,executable:bool)->Result<(usize,usize)>{
    let end=rva.checked_add(size).ok_or_else(||fail("RVA overflow"))?;
    let (index,section)=sections.iter().enumerate().find(|(_,s)|s.rva<=rva && end<=s.rva+s.size).ok_or_else(||fail("RVA outside backed section"))?;
    if (section.flags&0x20000000!=0)!=executable {return Err(fail("RVA executable placement"));}
    Ok((index,section.raw+rva-section.rva))
}
fn mapped(sections:&[Section],rva:usize,size:usize,executable:bool)->Result<usize>{
    Ok(located(sections,rva,size,executable)?.1)
}

pub(crate) fn verify(data:&[u8])->Result<usize>{
    verify_exports(data, &EXPORTS)
}

pub(crate) fn verify_with_events(data:&[u8])->Result<usize>{
    verify_exports(data, &EVENT_EXPORTS)
}

/// Join the plain Native object's executable bytes, export entries, and unwind
/// records to the retained PE. This route has no code relocations or literals.
pub(crate) fn verify_native_encoding(data: &[u8], encoded: &PublicEncoding, events: bool) -> Result<usize> {
    let planar = encoded.functions.iter().any(|function| function.name == "aud_process_channels");
    let exports: &[&str] = match (planar, events) {
        (true, true) => &crate::public::CHANNEL_EVENT_EXPORTS,
        (true, false) => &crate::public::CHANNEL_EXPORTS,
        (false, true) => &EVENT_EXPORTS,
        (false, false) => &EXPORTS,
    };
    verify_native_framed_image(data, &encoded.bytes, &encoded.functions, read_exports(data, exports)?)
}

pub(crate) fn verify_internal_native_planar(data: &[u8], code: &[u8], functions: &[native_public::Function]) -> Result<usize> {
    let exports = &crate::module::PLANAR_EXPORTS;
    let image = read_exports_with(data, exports, &exports[..1], MAX_STACK_BYTES - 1)?;
    verify_native_framed_image(data, code, functions, image)
}

fn verify_native_framed_image(data: &[u8], code: &[u8], functions: &[native_public::Function], image: Image<'_>) -> Result<usize> {
    let [text, rdata, pdata] = image.sections() else { return Err(fail("Native section inventory")); };
    let header = image.header();
    if header.section_alignment != 4096 || header.file_alignment != 512
        || header.directories.iter().enumerate().any(|(index, value)| index != 0 && index != 3 && *value != (0, 0))
    {
        return Err(fail("Native alignment or data directories"));
    }
    let mut raw = header.headers_size as usize;
    let mut rva = 4096;
    for (section, name, flags, padding) in [
        (text, b".text\0\0\0", 0x6000_0020, 0xcc),
        (rdata, b".rdata\0\0", 0x4000_0040, 0),
        (pdata, b".pdata\0\0", 0x4000_0040, 0),
    ] {
        let size = section.virtual_size;
        if &section.name != name || section.flags != flags || section.raw != raw || section.rva != rva
            || size == 0 || size > section.size || section.size - size >= 512 || section.size % 512 != 0
        {
            return Err(fail("Native section geometry"));
        }
        let body = bytes(data, raw, section.size)?;
        if body[size..].iter().any(|&byte| byte != padding) {
            return Err(fail("Native section padding"));
        }
        raw += section.size;
        rva = section.rva + ((size + 4095) & !4095);
    }
    if raw != data.len() || rva != header.image_size as usize {
        return Err(fail("Native file or image extent"));
    }
    if text.virtual_size != code.len() || image.bytes_at(text.rva, text.virtual_size, true)? != code
    {
        return Err(fail("Native linked text differs from the requested encoding"));
    }
    for export in image.exports() {
        let function = functions.iter().find(|function| function.name == export.name)
            .ok_or_else(|| fail("Native export has no encoded function"))?;
        if export.rva != text.rva + function.start as usize {
            return Err(fail("Native export does not target the encoded function start"));
        }
    }
    let (export_rva, export_size) = header.directories[0];
    let (exception_rva, exception_size) = header.directories[3];
    let framed = functions.iter().filter(|function| function.stack_bytes != 0);
    let count = framed.clone().count();
    let unwind_offset = (export_size as usize + 3) & !3;
    let unwind_rva = rdata.rva + unwind_offset;
    if export_rva as usize != rdata.rva || unwind_offset + 8 * count != rdata.virtual_size
        || exception_rva as usize != pdata.rva || exception_size as usize != 12 * count
        || pdata.virtual_size != 12 * count
    {
        return Err(fail("Native export or exception table extent"));
    }
    let rows = image.bytes_at(pdata.rva, pdata.virtual_size, false)?;
    for (index, function) in framed.enumerate() {
        let row = index * 12;
        let at = unwind_rva + index * 8;
        if u32le(rows, row)? as usize != text.rva + function.start as usize
            || u32le(rows, row + 4)? as usize != text.rva + function.end as usize
            || u32le(rows, row + 8)? as usize != at
            || image.bytes_at(at, 8, false)? != native_public::unwind(function)?
        {
            return Err(fail("Native unwind differs from the requested encoding"));
        }
    }
    Ok(image.maximum_stack)
}

/// CL11: a multichannel module's six exports, `aud_process_channels` in place of `aud_process`.
pub(crate) fn verify_channels(data:&[u8])->Result<usize>{
    verify_exports(data, &crate::public::CHANNEL_EXPORTS)
}

/// CL15: a multichannel module's eight exports, the six and the event pair.
pub(crate) fn verify_channels_with_events(data:&[u8])->Result<usize>{
    verify_exports(data, &crate::public::CHANNEL_EVENT_EXPORTS)
}

fn verify_exports(data:&[u8], expected_exports:&[&str])->Result<usize>{
    Ok(read_exports(data,expected_exports)?.maximum_stack)
}

fn read_exports<'a>(data:&'a [u8], expected_exports:&[&str])->Result<Image<'a>>{
    read_exports_with(data, expected_exports,
        &["aud_process", "aud_process_events", "aud_process_channels", "aud_process_channels_events"],
        MAX_STACK_BYTES - 1)
}

fn read_exports_with<'a>(
    data: &'a [u8], expected_exports: &[&str], processing_names: &[&str], max_stack: usize,
) -> Result<Image<'a>> {
    if bytes(data,0,2)?!=b"MZ"{return Err(fail("DOS signature"));}
    let pe=u32le(data,0x3c)? as usize;
    if bytes(data,pe,4)?!=b"PE\0\0" || u16le(data,pe+4)?!=0x8664 || u32le(data,pe+8)?!=0 || u16le(data,pe+22)?&0x2000==0{return Err(fail("x64 deterministic DLL header"));}
    let count=u16le(data,pe+6)? as usize;let optional=pe+24;let optional_size=u16le(data,pe+20)? as usize;
    if count==0 || count>96 || optional_size<240 || u16le(data,optional)?!=0x20b || u32le(data,optional+16)?!=0 || u32le(data,optional+108)?!=16{return Err(fail("PE32+ policy"));}
    let table=optional+optional_size;let mut sections=Vec::new();
    for i in 0..count {let at=table+i*40;let rva=u32le(data,at+12)? as usize;let size=u32le(data,at+16)? as usize;let raw=u32le(data,at+20)? as usize;let flags=u32le(data,at+36)?;
        bytes(data,raw,size)?;if flags&0x20000000!=0 && flags&0x80000000!=0{return Err(fail("writable executable section"));}sections.push(Section{name:bytes(data,at,8)?.try_into().unwrap(),virtual_size:u32le(data,at+8)? as usize,rva,size,raw,flags});}
    for i in [1,11,12,13] {if u32le(data,optional+112+i*8)?!=0 || u32le(data,optional+116+i*8)?!=0{return Err(fail("runtime imports"));}}
    let er=u32le(data,optional+112)? as usize;let es=u32le(data,optional+116)? as usize;let ep=mapped(&sections,er,40,false)?;
    let functions=u32le(data,ep+20)? as usize;let names=u32le(data,ep+24)? as usize;
    if functions!=expected_exports.len() || names!=expected_exports.len(){return Err(fail("declared export boundary"));}
    let ft=mapped(&sections,u32le(data,ep+28)? as usize,functions*4,false)?;let nt=mapped(&sections,u32le(data,ep+32)? as usize,names*4,false)?;let ot=mapped(&sections,u32le(data,ep+36)? as usize,names*2,false)?;
    let mut actual=Vec::new();let mut processing=Vec::new();let mut targets=Vec::new();let mut export_facts=Vec::new();
    for i in 0..names {let nr=u32le(data,nt+i*4)? as usize;let np=mapped(&sections,nr,1,false)?;
        let length=data[np..].iter().take(128).position(|b|*b==0).ok_or_else(||fail("export string"))?;
        let name=std::str::from_utf8(bytes(data,np,length)?).map_err(|_|fail("export UTF8"))?;
        let ordinal=u16le(data,ot+i*2)? as usize;if ordinal>=functions{return Err(fail("export ordinal"));}
        let rva=u32le(data,ft+ordinal*4)? as usize;if er<=rva && rva<er+es{return Err(fail("forwarded export"));}
        let raw=mapped(&sections,rva,1,true)?;export_facts.push(Export{name,ordinal_index:ordinal,rva,raw});actual.push(name);targets.push(rva);if processing_names.contains(&name){processing.push(rva);}
    }
    actual.sort();let mut expected=expected_exports.to_vec();expected.sort();targets.sort();targets.dedup();
    if actual!=expected || targets.len()!=expected_exports.len(){return Err(fail("export identity/alias"));}
    let pr=u32le(data,optional+112+3*8)? as usize;let ps=u32le(data,optional+116+3*8)? as usize;
    if ps==0 || ps%12!=0{return Err(fail("missing runtime functions"));}
    let pp=mapped(&sections,pr,ps,false)?;let mut end_previous=0;let mut maximum=0;let mut found=Vec::new();
    for i in 0..ps/12 {let begin=u32le(data,pp+i*12)? as usize;let end=u32le(data,pp+i*12+4)? as usize;let unwind=u32le(data,pp+i*12+8)? as usize;
        if begin<end_previous || begin>=end || unwind%4!=0{return Err(fail("runtime-function ranges"));}end_previous=end;mapped(&sections,begin,end-begin,true)?;
        if processing.contains(&begin){found.push(begin);}
        let up=mapped(&sections,unwind,4,false)?;let header=bytes(data,up,4)?;
        if header[0]!=1 || header[3]!=0 || header[1] as usize>end-begin{return Err(fail("unsupported handler/frame unwind"));}
        let codes=header[2] as usize;let cp=mapped(&sections,unwind+4,((codes+1)/2)*4,false)?;
        let mut index=0;let mut stack=0usize;let mut last=header[1];let mut saves=Vec::new();
        while index<codes {let offset=bytes(data,cp+index*2,2)?[0];let encoded=bytes(data,cp+index*2,2)?[1];let op=encoded&15;let info=encoded>>4;
            if offset>last{return Err(fail("unordered unwind codes"));}last=offset;
            let mut used=1;
            match op {
                0=>{if ![3,5,6,7,12,13,14,15].contains(&info){return Err(fail("invalid nonvolatile push"));}stack+=8;},
                1=>{used=if info==0{2}else if info==1{3}else{return Err(fail("large allocation form"));};if index+used>codes{return Err(fail("truncated unwind allocation"));}
                    let allocation=if info==0{u16le(data,cp+(index+1)*2)? as usize*8}else{u32le(data,cp+(index+1)*2)? as usize};if allocation==0 || allocation%8!=0{return Err(fail("unwind allocation alignment"));}stack+=allocation;},
                2=>stack+=info as usize*8+8,
                4|5|8|9=>{if (op==4 || op==5) && ![3,5,6,7,12,13,14,15].contains(&info) || (op==8 || op==9) && !(6..=15).contains(&info){return Err(fail("saved volatile register"));}
                    used=if op==4 || op==8{2}else{3};if index+used>codes{return Err(fail("truncated unwind save"));}
                    let offset=if used==2{u16le(data,cp+(index+1)*2)? as usize*if op==4{8}else{16}}else{u32le(data,cp+(index+1)*2)? as usize};saves.push((offset,if op==4 || op==5{8}else{16}));},
                _=>return Err(fail("unwind opcode outside supported fixed frame")),
            }
            index+=used;
        }
        if stack>max_stack || saves.iter().any(|(at,size)|at+size>stack){return Err(fail("actual stack frame reaches page bound or save outside frame"));}
        maximum=maximum.max(stack);
    }
    processing.sort();found.sort();if found!=processing{return Err(fail("processing export lacks unwind"));}
    let mut directories=[(0,0);16];
    for (i,entry) in directories.iter_mut().enumerate(){*entry=(u32le(data,optional+112+i*8)?,u32le(data,optional+116+i*8)?);}
    let header=Header{machine:u16le(data,pe+4)?,timestamp:u32le(data,pe+8)?,characteristics:u16le(data,pe+22)?,
        image_base:u64::from_le_bytes(bytes(data,optional+24,8)?.try_into().unwrap()),entry_rva:u32le(data,optional+16)?,image_size:u32le(data,optional+56)?,headers_size:u32le(data,optional+60)?,
        section_alignment:u32le(data,optional+32)?,file_alignment:u32le(data,optional+36)?,dll_characteristics:u16le(data,optional+70)?,directories};
    Ok(Image{data,header,sections,exports:export_facts,maximum_stack:maximum})
}
