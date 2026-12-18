//! C029 dedicated internal native tables. Fixtures contain literal raw-word
//! expectations. Mutants go only to pure audits; never link/load/execute them.
use musicalqcompiler::{artifact::{self, Artifact, Backend}, compile,
    host::{self, ExecutionMode, Instance, ParameterEvent, ProcessError}, module::{self, BlockV1},
    native, plan::{Instruction, IntegerArithmetic, Located, Plan, ScalarType}, table_audit};
use musicalqlang::Span;
use std::{alloc::{GlobalAlloc, Layout, System}, cell::Cell, ffi::c_void, fs, mem,
    path::{Path, PathBuf}, sync::OnceLock};
#[path = "../docs/development/C029/fixtures/oracle.rs"] mod oracle;
#[path = "support/c399_native_ring.rs"] mod native_literal_ring;
#[path = "support/c417_frozen_ring.rs"] mod native_frozen_ring;
#[path = "support/c420_native_numeric.rs"] mod native_numeric_controls;
#[path = "support/c424_native_integer.rs"] mod native_integer_controls;
#[path = "support/c431_native_numeric_tables.rs"] mod native_numeric_table_controls;
#[path = "support/c439_native_table_ring.rs"] mod native_table_ring_controls;
#[path = "support/c442_allocated_float_tables.rs"] mod allocated_float_table_controls;
#[path = "support/c444_allocated_integer_tables.rs"] mod allocated_integer_table_controls;

#[test]
#[ignore = "requires both exact admitted C447 images and a bounded native launch"]
fn c448_allocated_scalar_preserves_raw_numeric_contract() {
    let out = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap());
    let float_manifest = PathBuf::from(std::env::var_os("MUSICALQ_C448_FLOAT").unwrap());
    let integer_manifest = PathBuf::from(std::env::var_os("MUSICALQ_C448_INTEGER").unwrap());
    let float = out.join("float");
    let integer = out.join("integer");
    fs::create_dir(&float).unwrap();
    fs::create_dir(&integer).unwrap();
    native_numeric_controls::verify_numeric_images(&float_manifest, &float, 1);
    native_integer_controls::verify_integer_images(&integer_manifest, &integer, 1);
}

const DYNAMIC: &str = include_str!("../docs/development/C029/fixtures/dynamic.aud");
const FOLDED: &str = include_str!("../docs/development/C029/fixtures/folded.aud");
const CANARY: u32 = 0x4f123456;
const MODES: [u32; 6] = [0x1f80,0x9fc0,0x3f80,0x5f80,0x7f80,0x9fe5];

struct Counter;
thread_local! {
    static TRACK: Cell<bool> = const { Cell::new(false) };
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
    static FREES: Cell<usize> = const { Cell::new(0) };
    static REALLOCS: Cell<usize> = const { Cell::new(0) };
}
fn increment(counter: &'static std::thread::LocalKey<Cell<usize>>) {
    if TRACK.try_with(Cell::get).unwrap_or(false) { let _ = counter.try_with(|n| n.set(n.get()+1)); }
}
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 { increment(&ALLOCS); System.alloc(layout) }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 { increment(&ALLOCS); System.alloc_zeroed(layout) }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) { increment(&FREES); System.dealloc(pointer, layout); }
    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        increment(&REALLOCS); System.realloc(pointer, layout, size)
    }
}
#[global_allocator] static ALLOCATOR: Counter = Counter;
struct StopCounting;
impl Drop for StopCounting { fn drop(&mut self) { TRACK.with(|n| n.set(false)); } }
fn counted<T>(f: impl FnOnce() -> T) -> (T, [usize;3]) {
    TRACK.with(|n| assert!(!n.get())); ALLOCS.with(|n| n.set(0)); FREES.with(|n| n.set(0)); REALLOCS.with(|n| n.set(0));
    TRACK.with(|n| n.set(true)); let guard = StopCounting; let result = f(); drop(guard);
    (result, [ALLOCS.with(Cell::get), FREES.with(Cell::get), REALLOCS.with(Cell::get)])
}
fn root() -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C029"))
        .join("native-tables")
}
fn witness(name: &str, fields: String) {
    let directory = root().join("witnesses"); fs::create_dir_all(&directory).unwrap();
    let path = directory.join(format!("{name}.json")); assert!(!path.exists());
    fs::write(path, format!("{{\"schema\":1,\"test\":\"{name}\",{fields}}}\n")).unwrap();
}
fn maximum_plan() -> Plan {
    let mut table = vec![0;65536]; table[0]=0x80000000; table[1]=0x3f800000; table[65534]=0x3f800000; table[65535]=0xc0000000;
    Plan { delays: vec![], channels: None, name:"MaximumNativeTable".into(), has_input:false,
        values: vec![Instruction::State(0),Instruction::IntConstant(1),Instruction::IntBinary(IntegerArithmetic::Add,0,1),
            Instruction::TableRead {resource:0,index:0}].into_iter().map(|instruction|Located {instruction,span:Span::default()}).collect(),
        state_initial:vec![(-2i32) as u32],state_types:vec![ScalarType::I32],parameter_initial:vec![],
        completion: None, tables:vec![table],writes:vec![(0,2)],output:3 }
}
// A failed first construction is cached too: subsequent harness tests cannot
// retry an incomplete module factory or select a favorable outcome.
fn artifacts() -> &'static [Artifact] {
    static BUILDS: OnceLock<musicalqcompiler::Result<Vec<Artifact>>> = OnceLock::new();
    BUILDS.get_or_init(|| (|| {
        let dynamic=compile(DYNAMIC,None)?;
        let mut program=musicalqlang::compile(FOLDED,None).map_err(|e|e.to_string())?;
        program.fold_constants().map_err(|e|e.to_string())?; program.eliminate_dead().map_err(|e|e.to_string())?;
        let folded=Plan::lower(&program)?; let maximum=maximum_plan(); maximum.verify()?;
        let first=artifact::build_table_native(&dynamic,&root().join("dynamic"))?;
        let second=artifact::build_table_native(&folded,&root().join("folded"))?;
        let third=artifact::build_table_native(&maximum,&root().join("maximum"))?;
        Ok(vec![first,second,third])
    })()).as_ref().expect("exclusive C029 module construction failed").as_slice()
}
fn bytes(a:&Artifact)->(Vec<u8>,Vec<u8>,String) {
    (fs::read(&a.object).unwrap(),fs::read(&a.dll).unwrap(),fs::read_to_string(a.object.with_extension("map")).unwrap())
}
fn directory_bytes(directory:&Path)->(Vec<PathBuf>,Vec<(PathBuf,Vec<u8>)>) {
    fn visit(root:&Path,path:&Path,directories:&mut Vec<PathBuf>,files:&mut Vec<(PathBuf,Vec<u8>)>) {
        let metadata=fs::symlink_metadata(path).unwrap();
        assert!(!metadata.file_type().is_symlink(),"snapshot rejects symbolic links");
        #[cfg(windows)] {
            use std::os::windows::fs::MetadataExt;
            assert_eq!(metadata.file_attributes()&0x400,0,"snapshot rejects reparse points");
        }
        let relative=path.strip_prefix(root).unwrap().to_path_buf();
        if metadata.is_dir() {
            directories.push(relative);
            let mut entries:Vec<_>=fs::read_dir(path).unwrap().map(|entry|entry.unwrap().path()).collect();
            entries.sort();
            for entry in entries {visit(root,&entry,directories,files);}
        } else {
            assert!(metadata.is_file(),"snapshot rejects other physical entry types");
            files.push((relative,fs::read(path).unwrap()));
        }
    }
    assert!(fs::symlink_metadata(directory).unwrap().is_dir());
    let mut directories=Vec::new();let mut files=Vec::new();
    visit(directory,directory,&mut directories,&mut files);
    directories.sort();files.sort_by(|a,b|a.0.cmp(&b.0));
    (directories,files)
}
fn bits(samples:&[f32])->Vec<u32> { samples.iter().map(|s|s.to_bits()).collect() }
fn events()->[ParameterEvent;5] {
    std::array::from_fn(|i|ParameterEvent {offset:oracle::EVENT_OFFSETS[i],parameter:0,value:f32::from_bits(oracle::EVENT_VALUES[i])})
}
fn mxcsr()->u32 { let mut value=0; unsafe {std::arch::asm!("stmxcsr [{p}]",p=in(reg)&mut value,options(nostack,preserves_flags));} value }
unsafe fn set_mxcsr(value:u32) {std::arch::asm!("ldmxcsr [{p}]",p=in(reg)&value,options(nostack));}
struct Restore(u32);
impl Drop for Restore {fn drop(&mut self){unsafe{set_mxcsr(self.0);}}}

#[repr(C)]
struct MemoryBasicInformation {
    base:*mut c_void,allocation_base:*mut c_void,allocation_protect:u32,partition:u16,padding:u16,
    region_size:usize,state:u32,protect:u32,mapping_type:u32,
}
#[link(name="kernel32")]
extern "system" {
    fn LoadLibraryW(path:*const u16)->*mut c_void;
    fn GetProcAddress(module:*mut c_void,name:*const i8)->*mut c_void;
    fn FreeLibrary(module:*mut c_void)->i32;
    fn VirtualQuery(address:*const c_void,buffer:*mut MemoryBasicInformation,length:usize)->usize;
}
type Tick=unsafe extern "C" fn(*mut u32,*const f32,f32,f32)->f32;
type Process=unsafe extern "C" fn(*mut u32,*const f32,*const BlockV1);
type Query=unsafe extern "C" fn()->*const u8;
struct Loaded {module:*mut c_void,tick:Tick,process:Process,query:Query}
impl Loaded {
    unsafe fn open(path:&Path)->Self {
        use std::os::windows::ffi::OsStrExt;
        let path=fs::canonicalize(path).unwrap(); let wide:Vec<u16>=path.as_os_str().encode_wide().chain(Some(0)).collect();
        let module=LoadLibraryW(wide.as_ptr()); assert!(!module.is_null());
        let symbol=|name:&[u8]| {let value=GetProcAddress(module,name.as_ptr().cast());assert!(!value.is_null());value};
        Self {module,tick:mem::transmute::<*mut c_void,Tick>(symbol(b"mq_tick_v1\0")),
            process:mem::transmute::<*mut c_void,Process>(symbol(b"mq_process_v1\0")),query:mem::transmute::<*mut c_void,Query>(symbol(b"mq_query_v1\0"))}
    }
    unsafe fn words(&self,rva:u32,count:usize)->Vec<u32> {
        let address=(self.module as usize).checked_add(rva as usize).unwrap();assert_eq!(address%4,0);
        let mut info=MemoryBasicInformation {base:std::ptr::null_mut(),allocation_base:std::ptr::null_mut(),
            allocation_protect:0,partition:0,padding:0,region_size:0,state:0,protect:0,mapping_type:0};
        let size=mem::size_of::<MemoryBasicInformation>();
        assert_eq!(VirtualQuery(address as *const c_void,&mut info,size),size);
        assert_eq!(info.allocation_base,self.module);assert_eq!(info.state,0x1000);assert_eq!(info.mapping_type,0x1000000);
        assert_eq!(info.protect&0xff,0x02,"resource page must be PAGE_READONLY, never writable/executable");
        assert_eq!(info.protect&0x100,0,"no guard page");
        let end=address.checked_add(count.checked_mul(4).unwrap()).unwrap();
        assert!(end<= (info.base as usize).checked_add(info.region_size).unwrap());
        std::slice::from_raw_parts(address as *const u32,count).to_vec()
    }
}
impl Drop for Loaded {fn drop(&mut self){assert_ne!(unsafe{FreeLibrary(self.module)},0);}}
fn guarded_context(p:&Plan)->Vec<u32> {
    let mut context=vec![CANARY;p.context_words()+4];context[2..2+p.context_words()].fill(0);
    context[2..2+p.state_initial.len()].copy_from_slice(&p.state_initial);context
}
fn check_canaries(context:&[u32],p:&Plan) {assert_eq!(&context[..2],&[CANARY;2]);assert_eq!(&context[2+p.context_words()..],&[CANARY;2]);}
fn word(data:&[u8],at:usize)->u32 {u32::from_le_bytes(data[at..at+4].try_into().unwrap())}
fn put(data:&mut[u8],at:usize,value:u32){data[at..at+4].copy_from_slice(&value.to_le_bytes());}
fn coff_header(object:&[u8],name:&[u8])->usize {
    let count=u16::from_le_bytes(object[2..4].try_into().unwrap()) as usize;
    (0..count).map(|i|20+i*40).find(|at|object[*at..*at+8].split(|b|*b==0).next().unwrap()==name).unwrap()
}
fn pe_header(pe:&[u8],name:&[u8])->usize {
    let at=word(pe,0x3c) as usize;let count=u16::from_le_bytes(pe[at+6..at+8].try_into().unwrap()) as usize;
    let optional=u16::from_le_bytes(pe[at+20..at+22].try_into().unwrap()) as usize;
    (0..count).map(|i|at+24+optional+i*40).find(|at|pe[*at..*at+8].split(|b|*b==0).next().unwrap()==name).unwrap()
}
fn pe_offset(pe:&[u8],rva:u32)->usize {
    let at=word(pe,0x3c) as usize;let count=u16::from_le_bytes(pe[at+6..at+8].try_into().unwrap()) as usize;
    let optional=u16::from_le_bytes(pe[at+20..at+22].try_into().unwrap()) as usize;
    for i in 0..count {let h=at+24+optional+i*40;let base=word(pe,h+12);let size=word(pe,h+16);
        if rva>=base && rva-base<size{return (word(pe,h+20)+rva-base) as usize;}}
    panic!("RVA lacks file-backed data")
}

#[test]
fn native_table_encoding_matches_handwritten_clamp_and_rel32_sites() {
    let mut totals=[0;3];
    for (cell,a) in artifacts().iter().enumerate() {
        let (object,pe,map)=bytes(a);let facts=table_audit::audit_object(&a.plan,&object).unwrap();
        table_audit::audit_linked(&a.plan,&object,&pe,&map).unwrap();
        let reads:Vec<_>=a.plan.values.iter().enumerate().filter_map(|(value,v)|match v.instruction {
            Instruction::TableRead {resource,index}=>Some((value,resource,index)),_=>None}).collect();
        assert_eq!(facts.sites.len(),reads.len()*2);assert_eq!(facts.resources.len(),a.plan.tables.len());
        if cell<2 {
            assert_eq!(facts.rdata_size,36);
            for (id,resource) in facts.resources.iter().enumerate() {
                assert_eq!(resource.id,id as u32);assert_eq!(resource.word_count as usize,oracle::RESOURCE_COUNTS[id]);
                assert_eq!(resource.section_offset,oracle::RESOURCE_OFFSETS[id]);
                let at=(facts.rdata_file_offset+resource.section_offset) as usize;
                let actual:Vec<u32>=(0..resource.word_count as usize).map(|i|word(&object,at+i*4)).collect();
                assert_eq!(&actual[..],oracle::RESOURCE_WORDS[id]);assert_eq!(&a.plan.tables[id][..],oracle::RESOURCE_WORDS[id]);
            }
        } else {
            assert_eq!(facts.rdata_size,262144);assert_eq!(facts.resources[0].section_offset,0);
            assert_eq!(facts.resources[0].word_count,65536);
            let at=facts.rdata_file_offset as usize;
            for index in 0..65536 {
                let expected=match index {0=>0x80000000,1|65534=>0x3f800000,65535=>0xc0000000,_=>0};
                assert_eq!(word(&object,at+index*4),expected);
            }
        }
        for (entry,encoded) in [("tick",native::encode_table_tick(&a.plan).unwrap()),("block",native::encode_table_block(&a.plan).unwrap())] {
            assert_eq!(encoded.relocations.len(),reads.len());
            for (relocation,(value,resource,index)) in encoded.relocations.iter().zip(&reads) {
                assert_eq!(relocation.resource,*resource);let start=relocation.offset as usize-31;
                let mut expected=oracle::CLAMP_TEMPLATE;
                put(&mut expected,2,((a.plan.state_initial.len()+*index)*4) as u32);
                put(&mut expected,17,(a.plan.tables[*resource as usize].len()-1) as u32);
                put(&mut expected,45,((a.plan.state_initial.len()+*value)*4) as u32);
                assert_eq!(&encoded.encoding.bytes[start..start+49],&expected);
                let site=facts.sites.iter().find(|s|s.entry==entry&&s.value==*value).unwrap();
                assert_eq!(site.resource,*resource);assert_eq!(site.relocation_offset,site.clamp_offset+31);
                assert_eq!(site.upper_bound,(a.plan.tables[*resource as usize].len()-1) as u32);
                assert_eq!(site.index_offset,((a.plan.state_initial.len()+*index)*4) as u32);
                assert_eq!(site.output_offset,((a.plan.state_initial.len()+*value)*4) as u32);
                assert_eq!(&object[facts.text_file_offset as usize+site.clamp_offset as usize..][..49],&expected);
            }
        }
        totals[cell]=facts.sites.len();
    }
    assert_eq!(totals,[6,0,2]);
    witness("encoding",format!("\"sites\":{:?},\"modules\":3,\"pattern_bytes\":49,\"rel32_offset\":31",totals));
}

#[test]
fn native_signed_boundaries_use_raw_words_in_tick_and_block() {
    let mut tick_calls=0;let mut block_calls=0;let mut zero_calls=0;let mut got=Vec::new();
    for cell in [0,2] {let a=&artifacts()[cell];let loaded=unsafe{Loaded::open(&a.dll)};
        let descriptor=module::descriptor(&a.plan).unwrap();assert_eq!(unsafe{std::slice::from_raw_parts((loaded.query)(),descriptor.len())},descriptor);
        for rate in oracle::RATES {for mode in MODES {
            let _restore=Restore(mxcsr());unsafe{set_mxcsr(mode);}
            let mut context=guarded_context(&a.plan);let original=context.clone();
            let parameters:Vec<f32>=a.plan.parameter_initial.iter().map(|v|f32::from_bits(*v)).collect();
            let empty=BlockV1 {input:std::ptr::null(),output:std::ptr::null_mut(),frames:0,sample_rate:rate as f32};
            unsafe{(loaded.process)(context.as_mut_ptr().add(2),parameters.as_ptr(),&empty);}zero_calls+=1;
            assert_eq!(context,original);assert_eq!(mxcsr(),mode);
            let choices=if cell==0 {2}else{1};
            for pick in 0..choices {
                let (indices,expected,states):(&[i32],&[u32],&[u32])=if cell==0 {
                    (&oracle::INDICES,if pick==0 {&oracle::SINGLE}else{&oracle::STEPS},&oracle::EDGE_STATES)
                }else{(&oracle::MAX_INDICES,&oracle::MAX_WORDS,&oracle::MAX_STATES)};
                let parameters=if cell==0 {vec![pick as f32]}else{vec![]};
                for ((index,expected),state) in indices.iter().zip(expected).zip(states) {
                    let mut context=guarded_context(&a.plan);context[2]=*index as u32;
                    let result=unsafe{(loaded.tick)(context.as_mut_ptr().add(2),parameters.as_ptr(),0.0,rate as f32)};tick_calls+=1;
                    assert_eq!(result.to_bits(),*expected);assert_eq!(context[2],*state);assert_eq!(mxcsr(),mode);check_canaries(&context,&a.plan);got.push(result.to_bits());
                    let mut context=guarded_context(&a.plan);context[2]=*index as u32;
                    let input=[0.0];let mut output=[f32::from_bits(CANARY);3];
                    let block=BlockV1{input:input.as_ptr(),output:unsafe{output.as_mut_ptr().add(1)},frames:1,sample_rate:rate as f32};
                    unsafe{(loaded.process)(context.as_mut_ptr().add(2),parameters.as_ptr(),&block);}block_calls+=1;
                    assert_eq!(output[1].to_bits(),*expected);assert_eq!(bits(&output[..1]),[CANARY]);assert_eq!(output[2].to_bits(),CANARY);
                    assert_eq!(context[2],*state);assert_eq!(mxcsr(),mode);check_canaries(&context,&a.plan);got.push(output[1].to_bits());
                }
            }
        }}
    }
    assert_eq!((tick_calls,block_calls,zero_calls),(414,414,36));
    witness("boundaries",format!("\"module_loads\":2,\"tick_calls\":{tick_calls},\"block_calls\":{block_calls},\"zero_block_calls\":{zero_calls},\"frames\":828,\"words\":{:?}",got));
}

#[test]
fn native_prepared_host_events_partitions_inplace_and_lifecycle_match_literal_trace() {
    let a=&artifacts()[0];let input=[0.0;10];let declared_events=events();let mut loads=0;let mut calls=0;let mut frames=0;let mut invalid=0;let mut preparation_errors=0;
    for mode in [ExecutionMode::Tick,ExecutionMode::Block] {for rate in oracle::RATES {for route in 0..3 {
        let mut instance=unsafe{Instance::load_prepared(&a.dll,&a.plan,rate as f32,10).unwrap()};loads+=1;instance.set_execution_mode(mode);
        let mut output=[f32::from_bits(CANARY);10];
        if route==1 {let mut start=0;
            for count in oracle::PARTITION {let end=start+count;let mut local=[ParameterEvent{offset:0,parameter:0,value:0.0};5];let mut used=0;
                for event in declared_events {if event.offset as usize>=start&&(event.offset as usize)<end {
                    local[used]=ParameterEvent{offset:event.offset-start as u32,..event};used+=1;}}
                instance.process_events(&input[start..end],&mut output[start..end],&local[..used]).unwrap();calls+=1;frames+=count;
                let expected_state=if end==0 {(-2i32) as u32}else{oracle::STEP_STATES[end-1]};
                assert_eq!(instance.state(),&[expected_state]);start=end;
            }assert_eq!(start,10);
        }else if route==2 {output.copy_from_slice(&input);instance.process_in_place(&mut output,&declared_events).unwrap();calls+=1;frames+=10;
        }else{instance.process_events(&input,&mut output,&declared_events).unwrap();calls+=1;frames+=10;}
        assert_eq!(bits(&output),oracle::EVENT_WORDS);assert_eq!(instance.state(),&[8]);assert_eq!(bits(instance.parameters()),[0x3f800000]);
        instance.process_events(&[],&mut[],&[]).unwrap();calls+=1;assert_eq!(instance.state(),&[8]);
        instance.parameters_mut()[0]=0.0;instance.reset();assert_eq!(instance.state(),&[(-2i32) as u32]);assert_eq!(bits(instance.parameters()),[0]);
        let mut one=[0.0];instance.process(&input[..1],&mut one).unwrap();calls+=1;frames+=1;
        assert_eq!(one[0].to_bits(),0x80000000);assert_eq!(instance.state(),&[(-1i32) as u32]);
        instance.reprepare(rate as f32,10).unwrap();assert_eq!(instance.state(),&[(-2i32) as u32]);assert_eq!(bits(instance.parameters()),[0x3f800000]);
        for bad in [0.0,-1.0,7999.0,192001.0,f32::INFINITY,f32::NAN] {
            assert!(instance.reprepare(bad,10).is_err());preparation_errors+=1;assert_eq!(instance.sample_rate(),rate as f32);assert_eq!(instance.max_frames(),10);
            assert_eq!(instance.state(),&[(-2i32) as u32]);assert_eq!(bits(instance.parameters()),[0x3f800000]);
        }
        for capacity in [0,4097] {assert!(instance.reprepare(rate as f32,capacity).is_err());preparation_errors+=1;assert_eq!(instance.max_frames(),10);}
        let mut too_big=[f32::from_bits(CANARY);11];assert_eq!(instance.process(&[0.0;11],&mut too_big),Err(ProcessError::InvalidBuffers));invalid+=1;
        assert!(too_big.iter().all(|v|v.to_bits()==CANARY));
        let mut one=[f32::from_bits(CANARY)];assert_eq!(instance.process(&[],&mut one),Err(ProcessError::InvalidBuffers));invalid+=1;assert_eq!(one[0].to_bits(),CANARY);
        let too_many=[ParameterEvent{offset:0,parameter:0,value:0.0};1025];
        let bad_lists: [&[ParameterEvent];4]=[
            &[ParameterEvent{offset:10,parameter:0,value:0.0}],&[ParameterEvent{offset:0,parameter:1,value:0.0}],
            &[ParameterEvent{offset:1,parameter:0,value:0.0},ParameterEvent{offset:0,parameter:0,value:0.0}],&too_many];
        for bad in bad_lists {output.fill(f32::from_bits(CANARY));assert_eq!(instance.process_events(&input,&mut output,bad),Err(ProcessError::InvalidEvents));invalid+=1;
            assert!(output.iter().all(|v|v.to_bits()==CANARY));assert_eq!(instance.state(),&[(-2i32) as u32]);assert_eq!(bits(instance.parameters()),[0x3f800000]);}
        assert_eq!(instance.process_events(&[],&mut[],&declared_events[..1]),Err(ProcessError::InvalidEvents));invalid+=1;
    }}}
    // Prepared MAX_FRAMES is a real native block, with the same literal prefix
    // and last word, not a generated reference-program fallback.
    let mut maximum=unsafe{Instance::load_prepared(&a.dll,&a.plan,48000.0,4096).unwrap()};
    let input=vec![0.0;4096];let mut output=vec![0.0;4096];maximum.process(&input,&mut output).unwrap();
    assert_eq!(bits(&output[..10]),oracle::STEP_WORDS);assert!(output[4..].iter().all(|v|v.to_bits()==0xc0000000));assert_eq!(maximum.state(),&[4094]);
    assert_eq!((loads,calls,frames,invalid,preparation_errors),(18,90,198,126,144));
    witness("lifecycle",format!("\"instance_loads\":19,\"ordinary_host_calls\":{calls},\"ordinary_frames\":{frames},\"invalid_process_calls\":{invalid},\"invalid_preparations\":{preparation_errors},\"max_frame_calls\":1,\"max_frames\":4096,\"final_max_state\":4094"));
}

#[test]
fn native_resources_remain_readonly_nonexecuting_shared_and_instance_independent() {
    assert_eq!(mem::size_of::<MemoryBasicInformation>(),48);let mut resident=Vec::new();let mut resident_words=Vec::new();
    for (cell,a) in artifacts().iter().enumerate() {let (object,pe,map)=bytes(a);let facts=table_audit::audit_linked(&a.plan,&object,&pe,&map).unwrap();
        let first=unsafe{Loaded::open(&a.dll)};let second=unsafe{Loaded::open(&a.dll)};assert_eq!(first.module,second.module);
        for resource in &facts.resources {let expected=&a.plan.tables[resource.id as usize];assert_eq!(resource.bytes as usize,expected.len()*4);
            assert_eq!(resource.characteristics&0xa0000000,0);assert_ne!(resource.characteristics&0x40000000,0);
            let actual=unsafe{first.words(resource.rva,expected.len())};assert_eq!(actual,*expected);resident_words.push(actual);
            assert_eq!(unsafe{second.words(resource.rva,expected.len())},*expected);resident.push([cell as u32,resource.id,resource.rva,resource.bytes]);}
        for (i,resource) in facts.resources.iter().enumerate(){for other in &facts.resources[i+1..]{assert_ne!(resource.rva,other.rva);}}
        if cell==1 {assert!(!a.plan.values.iter().any(|v|matches!(v.instruction,Instruction::TableRead{..})));
            let mut instance=unsafe{Instance::load(&a.dll,&a.plan,48000.0).unwrap()};let mut output=[0.0;10];instance.process(&[],&mut output).unwrap();assert_eq!(bits(&output),[0x41000000;10]);}
        if cell==0 {
            let mut a=unsafe{Instance::load_prepared(&a.dll,&a.plan,48000.0,10).unwrap()};
            let mut b=unsafe{Instance::load_prepared(&artifacts()[0].dll,&artifacts()[0].plan,48000.0,10).unwrap()};let mut output=[0.0;3];a.process(&[0.0;3],&mut output).unwrap();
            assert_eq!(bits(&output),[0x80000000;3]);assert_eq!(a.state(),&[1]);assert_eq!(b.state(),&[(-2i32) as u32]);
            b.parameters_mut()[0]=0.0;let mut one=[0.0];b.process(&[0.0],&mut one).unwrap();assert_eq!(one[0].to_bits(),0x80000000);assert_eq!(b.state(),&[(-1i32) as u32]);assert_eq!(a.state(),&[1]);
            a.reset();a.reprepare(192000.0,10).unwrap();assert_eq!(a.state(),&[(-2i32) as u32]);assert_eq!(b.state(),&[(-1i32) as u32]);
        }
        for resource in &facts.resources {assert_eq!(unsafe{first.words(resource.rva,a.plan.tables[resource.id as usize].len())},a.plan.tables[resource.id as usize]);}
    }
    assert_eq!(resident.len(),9);
    witness("resident",format!("\"module_loads\":9,\"native_frames\":14,\"resources_checked\":9,\"virtual_query_calls\":27,\"rows\":{:?},\"resident_words\":{:?},\"readonly_nx\":true,\"two_instance_independence\":true",resident,resident_words));
}

#[test]
fn native_table_audits_reject_mutated_objects_images_and_identity_before_execution() {
    let a=&artifacts()[0];let (object,pe,map)=bytes(a);let facts=table_audit::audit_object(&a.plan,&object).unwrap();
    let linked=table_audit::audit_linked(&a.plan,&object,&pe,&map).unwrap();let text=coff_header(&object,b".text");let rdata=coff_header(&object,b".rdata");let mut rejected=Vec::new();
    for case in 0..9 {let mut bad=object.clone();match case {
        0=>{let at=facts.rdata_file_offset as usize;let value=word(&bad,at);put(&mut bad,at,value^0x80000000);},
        1|2=>{let value=word(&bad,rdata+36);put(&mut bad,rdata+36,value|if case==1{0x80000000}else{0x20000000});},
        3=>bad[facts.text_file_offset as usize+facts.sites[0].clamp_offset as usize+11]=0x90,
        4=>{let at=word(&bad,text+24) as usize;put(&mut bad,at+4,facts.resources[0].symbol_index);},
        5=>{let at=word(&bad,text+24) as usize;bad[at+8..at+10].copy_from_slice(&2u16.to_le_bytes());},
        6=>{let value=word(&bad,rdata+16);put(&mut bad,rdata+16,value-4);},
        7=>{let symbols=word(&bad,8) as usize;let id=facts.resources.last().unwrap().symbol_index as usize;bad[symbols+id*18+12..symbols+id*18+14].copy_from_slice(&0u16.to_le_bytes());},
        _=>{let at=facts.text_file_offset as usize+facts.query_offset as usize+8+64;bad[at]^=1;},
    }assert_ne!(bad,object);assert!(table_audit::audit_object(&a.plan,&bad).is_err(),"object mutant {case} admitted");rejected.push(format!("object-{case}"));}
    let rdata=pe_header(&pe,b".rdata");
    for case in 0..5 {let mut bad=pe.clone();match case {
        0=>bad[linked.resources[0].file_offset as usize]^=1,
        1|2=>{let value=word(&bad,rdata+36);put(&mut bad,rdata+36,value|if case==1{0x80000000}else{0x20000000});},
        3|4=>{let at=pe_offset(&bad,linked.sites[0].field_rva);let value=word(&bad,at);put(&mut bad,at,if case==3{value.wrapping_add(4)}else{0x7fffffff});},
        _=>unreachable!(),
    }assert_ne!(bad,pe);assert!(table_audit::audit_linked(&a.plan,&object,&bad,&map).is_err(),"PE mutant {case} admitted");rejected.push(format!("image-{case}"));}
    let changed_map=map.replacen("mq_table_0","mq_wrong_0",1);assert_ne!(changed_map,map);assert!(table_audit::audit_linked(&a.plan,&object,&pe,&changed_map).is_err());rejected.push("map-missing-resource".into());
    let mut wrong=a.plan.clone();wrong.tables[3][0]=0x42000000;wrong.verify().unwrap();
    assert!(table_audit::audit_object(&wrong,&object).is_err());assert!(table_audit::audit_linked(&wrong,&object,&pe,&map).is_err());rejected.push("identity-unused-resource".into());
    assert_eq!(rejected.len(),16);
    witness("mutations",format!("\"rejections\":16,\"mutated_images_linked\":0,\"mutated_images_loaded\":0,\"mutated_code_executed\":0,\"cases\":[{}]",rejected.iter().map(|n|format!("\"{n}\"")).collect::<Vec<_>>().join(",")));
}

#[test]
fn native_table_processing_has_no_rust_heap_operations() {
    let a=&artifacts()[0];let input=[0.0;10];let declared_events=events();let mut scopes=0;let mut frames=0;
    for mode in [ExecutionMode::Tick,ExecutionMode::Block] {
        let mut instance=unsafe{Instance::load_prepared(&a.dll,&a.plan,48000.0,10).unwrap()};instance.set_execution_mode(mode);let mut output=[0.0;10];
        instance.process(&input,&mut output).unwrap(); // warm outside observation
        for route in 0..4 {instance.reprepare(48000.0,10).unwrap();output.fill(0.0);
            let (result,counts)=match route {
                0=>counted(||instance.process_events(&input,&mut output,&declared_events)),
                1=>{output.copy_from_slice(&input);counted(||instance.process_in_place(&mut output,&declared_events))},
                2=>counted(||instance.process(&input,&mut output)),
                _=>counted(||instance.process_events(&input,&mut output,&[ParameterEvent{offset:0,parameter:1,value:0.0}])),
            };assert_eq!(counts,[0,0,0]);scopes+=1;
            if route==3 {assert_eq!(result,Err(ProcessError::InvalidEvents));assert_eq!(instance.state(),&[(-2i32) as u32]);}
            else {result.unwrap();frames+=10;assert_eq!(bits(&output),if route==2{&oracle::STEP_WORDS[..]}else{&oracle::EVENT_WORDS[..]});assert_eq!(instance.state(),&[8]);}
        }
    }
    assert_eq!((scopes,frames),(8,60));
    witness("allocations",format!("\"module_loads\":2,\"warmup_frames\":20,\"scopes\":{scopes},\"native_frames\":{frames},\"rust_allocations\":0,\"rust_deallocations\":0,\"rust_reallocations\":0,\"scope\":\"host process calls only, preallocated buffers/events\""));
}

#[test]
fn native_table_default_paths_stay_refused_and_native_traces_match_literal_words() {
    let a=&artifacts()[0];let absent=root().join("ordinary-must-not-exist");assert!(!absent.exists());
    for backend in [Backend::Native,Backend::NativeAllocated,Backend::Llvm] {
        let error=artifact::build(&a.plan,backend,&absent,3).err().unwrap();assert!(error.contains("unsupported in C028"));assert!(!absent.exists());
    }
    // Invalid Plan admission must precede namespace creation. Occupied and
    // already-built directories must remain byte-for-byte closed without a
    // fourth positive factory or any mutated-code execution.
    let invalid_parent=root().join("invalid-plan-parent-must-not-exist");assert!(!invalid_parent.exists());
    let mut invalid=a.plan.clone();invalid.output=invalid.values.len();
    assert!(artifact::build_table_native(&invalid,&invalid_parent.join("child")).is_err());assert!(!invalid_parent.exists());
    let occupied=root().join("occupied-control");fs::create_dir(&occupied).unwrap();
    let sentinel=occupied.join("sentinel.bin");fs::write(&sentinel,b"C029 occupied namespace: preserve these bytes\0").unwrap();
    let before=directory_bytes(&occupied);let error=artifact::build_table_native(&a.plan,&occupied).err().unwrap();
    assert!(error.contains("exclusively fresh directory"));assert_eq!(directory_bytes(&occupied),before);
    let existing=a.dll.parent().unwrap();let before=directory_bytes(existing);
    let error=artifact::build_table_native(&a.plan,existing).err().unwrap();assert!(error.contains("exclusively fresh directory"));
    assert_eq!(directory_bytes(existing),before);
    let mut ordinary=unsafe{Instance::load_prepared(&a.dll,&a.plan,48000.0,10).unwrap()};let mut eventful=unsafe{Instance::load_prepared(&a.dll,&a.plan,48000.0,10).unwrap()};
    let mut step=[0.0;10];let mut selected=[0.0;10];ordinary.process(&[0.0;10],&mut step).unwrap();eventful.process_events(&[0.0;10],&mut selected,&events()).unwrap();
    assert_eq!(bits(&step),oracle::STEP_WORDS);assert_eq!(bits(&selected),oracle::EVENT_WORDS);assert_eq!(ordinary.state(),&[8]);assert_eq!(eventful.state(),&[8]);
    let directory=root().join("witnesses");fs::create_dir_all(&directory).unwrap();
    for (name,samples) in [("step",step),("events",selected)] {let path=directory.join(format!("{name}.wav"));assert!(!path.exists());host::write_wav(&path,&samples,48000).unwrap();}
    witness("traces",format!("\"module_loads\":2,\"default_factory_refusals\":3,\"invalid_plan_factory_refusals\":1,\"occupied_factory_refusals\":2,\"negative_factory_tool_calls\":0,\"native_frames\":20,\"step_words\":{:?},\"event_words\":{:?},\"final_states\":[8,8],\"wav_frames\":[10,10]",bits(&step),bits(&selected)));
}


#[test]
#[ignore = "requires exact C379 image admission and a bounded native launch"]
fn c380_allocated_table_tick_and_block_match_mixed_oracle() {
    use musicalqlang::table_resource::sha256;
    use std::io::Write;

    const FRAMES: usize = 4117;
    const SECTIONS: &[(&str, &[usize])] = &[
        ("wide", &[0, 1, 4096, 3, 17]),
        ("split", &[0, 1, 31, 32, 128, 3904, 4, 17]),
    ];
    const SCHEDULE: [(usize, f32); 7] = [
        (0, 0.25), (0, -0.5), (63, 0.25), (63, 0.75), (4095, -0.25), (4096, 1.5), (4116, -1.0),
    ];
    let admitted = PathBuf::from(std::env::var_os("MUSICALQ_C380_IMAGE").unwrap());
    assert_eq!(sha256(&fs::read(&admitted).unwrap()), "592afd89622abf39580737218c815bdf83b5953761b787eab4c85596d4d218df");
    let plan = compile(include_str!("../docs/development/C379/mixed.aud"), None).unwrap();
    assert_eq!(fs::read(admitted.with_extension("plan")).unwrap(), plan.dump().as_bytes());
    let capture_root = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap());
    let input: Vec<_> = (0..FRAMES).map(|frame| ((frame % 127) as f32 - 63.0) / 32.0).collect();

    for rate in [44100, 96000] {
        for (mode_name, mode) in [("tick", ExecutionMode::Tick), ("block", ExecutionMode::Block)] {
            for geometry in ["disjoint", "in-place"] {
                for &(partition, chunks) in SECTIONS {
                    for fp in [0x1f80, 0x7fa5, 0x9fc0] {
                        // The launcher holds the admitted exact DLL through all calls.
                        let mut instance = unsafe { Instance::load(&admitted, &plan, rate as f32) }.unwrap();
                        instance.set_execution_mode(mode);
                        let name = format!("{rate}-{mode_name}-{geometry}-{partition}-{fp:x}.bin");
                        let mut file = std::io::BufWriter::new(fs::File::create_new(capture_root.join(name)).unwrap());
                        let mut cursor = i32::MAX;
                        let mut gain = 0.5;
                        let mut start = 0;
                        for &size in chunks {
                            let end = start + size;
                            let events: Vec<_> = SCHEDULE.iter().filter(|&&(frame, _)| (start..end).contains(&frame))
                                .map(|&(frame, value)| ParameterEvent { offset: (frame - start) as u32, parameter: 0, value }).collect();
                            let mut output = vec![f32::from_bits(CANARY); size + 2];
                            if geometry == "in-place" {
                                output[1..size + 1].copy_from_slice(&input[start..end]);
                            }
                            {
                                let _restore = Restore(mxcsr());
                                unsafe { set_mxcsr(fp) };
                                let (result, allocations) = counted(|| {
                                    if geometry == "in-place" {
                                        instance.process_in_place(&mut output[1..size + 1], &events)
                                    } else {
                                        instance.process_events(&input[start..end], &mut output[1..size + 1], &events)
                                    }
                                });
                                assert_eq!(mxcsr(), fp);
                                assert_eq!(allocations, [0; 3]);
                                result.unwrap();
                            }
                            assert_eq!(output[0].to_bits(), CANARY);
                            assert_eq!(output[size + 1].to_bits(), CANARY);
                            for (local, x) in input[start..end].iter().enumerate() {
                                let frame = start + local;
                                for &(_, value) in SCHEDULE.iter().filter(|&&(at, _)| at == frame) { gain = value; }
                                let a = [-0.0, 0.5, -2.0][cursor.clamp(0, 2) as usize];
                                let b = [1.0, -1.0, 0.25, 2.0, -0.125][cursor.rem_euclid(5) as usize];
                                let expected = ((a + x) + b * gain) + rate as f32 / 65536.0;
                                let actual = output[local + 1].to_bits();
                                assert_eq!(actual, expected.to_bits(), "{mode_name} {geometry} frame {frame}");
                                file.write_all(&actual.to_le_bytes()).unwrap();
                                cursor = cursor.wrapping_add(1);
                            }
                            assert_eq!(instance.state(), &[cursor as u32]);
                            assert_eq!(instance.parameters()[0].to_bits(), gain.to_bits());
                            file.write_all(&instance.state()[0].to_le_bytes()).unwrap();
                            file.write_all(&instance.parameters()[0].to_bits().to_le_bytes()).unwrap();
                            start = end;
                        }
                        assert_eq!(start, FRAMES);
                        file.flush().unwrap();

                        let events = [
                            ParameterEvent { offset: 0, parameter: 0, value: 0.125 },
                            ParameterEvent { offset: 1, parameter: 1, value: 1.0 },
                        ];
                        let baseline = [f32::from_bits(CANARY); 2];
                        let mut output = baseline;
                        {
                            let _restore = Restore(mxcsr());
                            unsafe { set_mxcsr(fp) };
                            let result = if geometry == "in-place" {
                                instance.process_in_place(&mut output, &events)
                            } else {
                                instance.process_events(&input[..2], &mut output, &events)
                            };
                            assert_eq!(mxcsr(), fp);
                            assert_eq!(result, Err(ProcessError::InvalidEvents));
                        }
                        assert_eq!(output, baseline);
                        assert_eq!(instance.state(), &[cursor as u32]);
                        assert_eq!(instance.parameters()[0].to_bits(), gain.to_bits());
                    }
                }
            }
        }
    }
    println!("allocated_captures=48\nframes={FRAMES}\nlate_event_refusals=48");
}


#[test]
#[ignore = "requires exact C381 image admission and a bounded native launch"]
fn c382_allocated_lerp_matches_exact_fraction_and_state_words() {
    const FRACTIONS: &[u32] = &[
        0, 0x80000000, 0x007fffff, 0x00800000, 0x80000001,
        0xbf000000, 0x7fc00110, 0x7f800001, 0x7f800000, 0xff800000,
        0x3d000000, 0x3e800000, 0x3effffff, 0x3f000000, 0x3f400000,
        0x3f7fffff, 0x3f800000, 0x3f800001, 0x40000000, 0x7f7fffff,
    ];
    check_allocated_interpolation(
        "MUSICALQ_C382_IMAGES", include_str!("../docs/development/C381/lerp.aud"), [
        ("allocated", "0c4dd38630f2c378e00f1331d776a48e6f584ac4b8fe57faab02b795b09a7cc2"),
        ("maximum", "6bcbfa2769b82d8b54fc7dfb9ddca211b4deb12d0787826550da8d7f93deac66"),
        ], FRACTIONS, true, musicalqlang::table_resource::lerp_wrap,
    );
}

#[test]
#[ignore = "requires exact C383 image admission and a bounded native launch"]
fn c384_allocated_cycle_matches_exact_phase_and_state_words() {
    check_allocated_cycle("MUSICALQ_C384_IMAGES", [
        ("allocated", "1daf4d69c90b67bf982d70e73c57e4115e28816d1035f09e765f00d977282dec"),
        ("maximum", "c4c6dcbb930135eb9cd95a58111dcd4de8a2f3fdec5095f77e5f33e96f57201e"),
    ]);
}

#[test]
#[ignore = "requires exact C393 image admission and a bounded native launch"]
fn c394_cycle_phase_mask_matches_exact_predecessor() {
    check_allocated_cycle("MUSICALQ_C394_IMAGES", [
        ("allocated", "6b6302bdee33bd8b47c5242d06ca4bb6eee82a7141a1900bbd5a51fa5d3c979d"),
        ("maximum", "a545b30199423fcb045f4c3aa07fe9b89783abc7264af3a882ad55ecb664c4f5"),
    ]);
}

fn check_allocated_cycle(image_env: &str, profiles: [(&str, &str); 2]) {
    const PHASES: &[u32] = &[
        0, 0x80000000, 1, 0x80000001, 0x007fffff, 0x807fffff, 0x00800000, 0x80800000,
        0x7f800000, 0xff800000, 0x7fc00110, 0xffc00110, 0x7f800001, 0xff800001,
        0x3f7fffff, 0xbf7fffff, 0x3f800000, 0xbf800000, 0x3f800001, 0xbf800001,
        0x3f000000, 0xbf000000, 0x3eaaaaab, 0xbeaaaaab, 0x3d000000, 0xbd000000,
        0x4affffff, 0xcaffffff, 0x4b000000, 0xcb000000, 0x7f7fffff, 0xff7fffff,
        0x418a0000, 0xc18a0000, 0x3f333333,
    ];
    check_allocated_interpolation(
        image_env, include_str!("../docs/development/C383/cycle.aud"), profiles,
        PHASES, false, |table, _, phase| musicalqlang::table_resource::cycle(table, phase),
    );
}

fn check_allocated_interpolation(
    image_env: &str, source: &str, profiles: [(&str, &str); 2], words: &[u32], has_cursor: bool,
    sample_word: fn(&[u32], i32, f32) -> u32,
) {
    use musicalqlang::table_resource::sha256;
    use std::io::Write;
    const FRAMES: usize = 4103;
    const SECTIONS: &[(&str, &[usize])] = &[
        ("wide", &[0, 1, 4096, 6]),
        ("split", &[0, 1, 62, 1, 4033, 6]),
    ];
    const EVENTS: [(usize, f32); 4] = [(0, 0.25), (63, 0.75), (63, -0.25), (4096, 1.25)];
    let inputs: Vec<_> = (0..FRAMES).map(|frame| f32::from_bits(words[frame % words.len()])).collect();
    let image_root = PathBuf::from(std::env::var_os(image_env).unwrap());
    let capture_root = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap());
    for (profile, digest) in profiles {
        let image = image_root.join(profile).join("native-allocated-tables.dll");
        assert_eq!(sha256(&fs::read(&image).unwrap()), digest);
        let mut plan = compile(source, None).unwrap();
        if profile == "maximum" {
            plan.tables[0] = (-32768..32768).map(|index| (index as f32).to_bits()).collect();
        }
        assert_eq!(fs::read(image.with_extension("plan")).unwrap(), plan.dump().as_bytes());
        for rate in [44100, 96000] {
            for (entry, mode) in [("tick", ExecutionMode::Tick), ("block", ExecutionMode::Block)] {
                for geometry in ["disjoint", "in-place"] {
                    for &(partition, chunks) in SECTIONS {
                        for fp in [0x1f80, 0x9fc0, 0x7fe5] {
                            // The bounded launcher holds each audited image through these calls.
                            let mut instance = unsafe { Instance::load(&image, &plan, rate as f32) }.unwrap();
                            instance.set_execution_mode(mode);
                            let name = format!("{profile}-{rate}-{entry}-{geometry}-{partition}-{fp:x}.bin");
                            let mut out = std::io::BufWriter::new(fs::File::create_new(capture_root.join(name)).unwrap());
                            let mut frontier = 0;
                            let mut gain = 0.5;
                            for &frames in chunks {
                                let end = frontier + frames;
                                let local: Vec<_> = EVENTS.iter().filter(|&&(frame, _)| (frontier..end).contains(&frame))
                                    .map(|&(frame, value)| ParameterEvent { offset: (frame-frontier) as u32, parameter: 0, value })
                                    .collect();
                                let mut output = vec![f32::from_bits(CANARY); frames + 2];
                                if geometry == "in-place" {
                                    output[1..frames + 1].copy_from_slice(&inputs[frontier..end]);
                                }
                                {
                                    let _restore = Restore(mxcsr());
                                    unsafe { set_mxcsr(fp) };
                                    let (status, allocations) = counted(|| {
                                        if geometry == "in-place" {
                                            instance.process_in_place(&mut output[1..frames+1], &local)
                                        } else {
                                            instance.process_events(&inputs[frontier..end], &mut output[1..frames+1], &local)
                                        }
                                    });
                                    status.unwrap();
                                    assert_eq!(mxcsr(), fp);
                                    assert_eq!(allocations, [0; 3]);
                                }
                                assert_eq!((output[0].to_bits(), output[frames+1].to_bits()), (CANARY, CANARY));
                                for (offset, sample) in output[1..frames+1].iter().enumerate() {
                                    let frame = frontier + offset;
                                    let expected = sample_word(&plan.tables[0], frame as i32 - 1, inputs[frame]);
                                    assert_eq!(sample.to_bits(), expected, "{profile}/{entry}/{geometry} frame {frame}");
                                    out.write_all(&sample.to_bits().to_le_bytes()).unwrap();
                                }
                                for event in local { gain = event.value; }
                                let held = if end == 0 { 0 } else { 0x80000000 };
                                let probe = if end == 0 { 0.0 } else { gain * 0.25 + rate as f32 / 65536.0 };
                                let state = [(end as i32 - 1) as u32, held, probe.to_bits()];
                                let first = usize::from(!has_cursor);
                                assert_eq!(instance.state(), &state[first..]);
                                assert_eq!(instance.parameters()[0].to_bits(), gain.to_bits());
                                for word in instance.state().iter().copied().chain([gain.to_bits()]) {
                                    out.write_all(&word.to_le_bytes()).unwrap();
                                }
                                frontier = end;
                            }
                            assert_eq!(frontier, FRAMES);
                            out.flush().unwrap();
                        }
                    }
                }
            }
        }
    }
    println!("interpolation_captures=96\nframes={FRAMES}");
}
