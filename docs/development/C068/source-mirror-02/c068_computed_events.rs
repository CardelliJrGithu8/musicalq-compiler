//! C068 compile/assembler qualification only; never link/load/execute generated DSP.
use crate::{artifact, module, native_public::{self, PublicEncoding},
            plan::{Instruction, Plan, ScalarType}, public::{self, Layout}};
use std::{fmt::Write as _, fs::{self, OpenOptions}, io::Write as _,
          path::{Path,PathBuf}, process::Command};
#[path = "c068_computed_oracle.rs"]
mod oracle;
const EXPORTS:[&str;10]=["aud_query","aud_prepare","aud_reset","aud_release","aud_set_param",
    "aud_process","aud_query_events","aud_process_events","aud_completion_info_v1","aud_completion_read_v1"];
const FINGERPRINT:u32=12_575_451;
const NORM:[u8;8]=[0x85,0xc0,0x0f,0x95,0xc0,0x0f,0xb6,0xc0];
// Literal raw fragment: computed next at private16, flags at32, current tokens
// from8/12 to36/40, reserved44=0. A shape obligation, not machine interpretation.
const CAPTURE:[u8;51]=[
    0x8b,0x81,16,0,0,0, 0xd1,0xe0, 0x83,0xc8,1, 0x89,0x81,32,0,0,0,
    0x8b,0x81,8,0,0,0, 0x89,0x81,36,0,0,0,
    0x8b,0x81,12,0,0,0, 0x89,0x81,40,0,0,0,
    0xc7,0x81,44,0,0,0,0,0,0,0];

fn fixture(source:&str)->(musicalqlang::ir::Program,Plan,Layout){
    let program=musicalqlang::compile(source,None).unwrap();
    let plan=Plan::lower(&program).unwrap();let layout=Layout::new(&program,&plan).unwrap();
    (program,plan,layout)
}
fn output(name:&str)->PathBuf{
    let root=PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap());
    assert!(root.is_absolute()&&root.is_dir());let out=root.join(name);fs::create_dir(&out).unwrap();out
}
fn save(path:impl AsRef<Path>,bytes:impl AsRef<[u8]>){
    let mut file=OpenOptions::new().write(true).create_new(true).open(path).unwrap();
    file.write_all(bytes.as_ref()).unwrap();file.flush().unwrap();file.sync_all().unwrap();
}
fn function<'a>(e:&'a PublicEncoding,name:&str)->&'a native_public::Function{
    e.functions.iter().find(|f|f.name==name).unwrap()
}
fn import_shape(code:&[u8],frame:u32,context:u32)->bool{
    let prolog:&[u8]=match frame{
        120=>&[0x48,0x83,0xec,0x78],
        152=>&[0x48,0x81,0xec,0x98,0,0,0],
        _=>return false,
    };
    let sites:Vec<_>=code.windows(NORM.len()).enumerate().filter(|(_,v)|*v==NORM).map(|(i,_)|i).collect();
    if sites.len()!=1{return false} let at=sites[0];
    if at<6||at+15>code.len(){return false}
    let mut load=vec![0x8b,0x81];load.extend_from_slice(&16u32.to_le_bytes());
    let mut store=vec![0x89,0x84,0x24];store.extend_from_slice(&context.to_le_bytes());
    code.starts_with(prolog)
        && code[at-6..at]==load && code[at+8..at+15]==store
}
fn capture_shape(code:&[u8])->Option<usize>{
    let sites:Vec<_>=code.windows(CAPTURE.len()).enumerate().filter(|(_,v)|*v==CAPTURE).map(|(i,_)|i).collect();
    if sites.len()==1{Some(sites[0])}else{None}
}
fn check_globals(coff:&Coff<'_>,encoding:&PublicEncoding,trusted:bool){
    let mut globals=coff.symbols.iter().flatten().filter(|s|s.storage==2).map(|s|s.name.as_str()).collect::<Vec<_>>();
    globals.sort();let mut names=EXPORTS.to_vec();names.sort();assert_eq!(globals,names);
    for f in &encoding.functions{
        // Clang has no .def for the eight wrapper labels; both appended query leaves do.
        let expected_kind=if trusted&&!matches!(f.name,"aud_completion_info_v1"|"aud_completion_read_v1"){0}else{0x20};
        assert!(coff.symbols.iter().flatten().any(|s|s.name==f.name&&s.value==f.start&&s.section>0
            &&coff.sections[s.section as usize-1].name==".text"&&s.kind==expected_kind&&s.storage==2));
    }
}

#[test]
fn c068_independent_computed_literals_raw_bool_and_partitions(){
    let directory=output("c068-oracle");
    save(directory.join("oracle-observations.txt"),oracle::verify_contract());
    assert_eq!(oracle::FINGERPRINT,FINGERPRINT);
    assert_eq!(oracle::PUBLIC_FIRST_FLAGS,[3;5]);
    for (raw,want) in oracle::PUBLIC_QUIET_WORDS.into_iter().zip(oracle::PUBLIC_FIRST_FLAGS){
        let mut model=oracle::Oracle::from_public_quiet(raw);
        let block=model.block(1,&[]).unwrap();assert_eq!(block.report[0],want);
        assert_eq!(block.state,[1]);assert_eq!(block.frames[0].incoming_quiet,u32::from(raw!=0));
    }
    let first=oracle::Oracle::new().ordinary(1).unwrap();assert_eq!(first.report[0],3);
    let wrong_incoming_first_flags=1u32|(u32::from(0u32!=0)<<1);
    assert_eq!(wrong_incoming_first_flags,1);
    assert_ne!(first.report[0],wrong_incoming_first_flags,"incoming quiet is the wrong completion root");
    save(directory.join("scope.json"),r#"{"modeled_only":true,"literal_frames":4,"ordered_events":7,"raw_bool_boundary_rows":5,"wrong_incoming_root_counterfactual":true,"machine_mutations_observed":0,"generated_native_executions":0}"#);
}

#[test]
fn c068_source_layout_capture_and_historical_preservation(){
    let (_,plan,layout)=fixture(oracle::SOURCE);
    let directory=output("c068-contract");
    save(directory.join("source.aud"),oracle::SOURCE);save(directory.join("plan.txt"),plan.dump());
    save(directory.join("descriptor.bin"),module::descriptor(&plan).unwrap());
    save(directory.join("layout.json"),format!("{{\"state_bytes\":{},\"parameter_offset\":{},\"report_offset\":{},\"fingerprint\":{},\"context_bytes\":{},\"private_report_offset\":{},\"saved_mode_offset\":{},\"mode_offset\":{},\"ordinary_frame\":{},\"event_frame\":{}}}\n",
        layout.state_bytes,layout.parameter_offset,layout.completion_offset(&plan).unwrap(),layout.fingerprint,
        layout.context_words(&plan)*4,layout.report_offset(&plan).unwrap(),layout.saved_mode_offset(&plan),layout.mode_offset(&plan),
        layout.frame_bytes,public::event_frame_bytes(&plan,&layout).unwrap()));
    assert_eq!(plan.name,"ComputedBody");assert_eq!(plan.state_initial,[0]);
    assert_eq!(plan.persistent_types().unwrap(),[ScalarType::Bool]);
    assert_eq!(plan.parameter_initial,[0x3f800000,0x40000000]);assert_eq!(plan.values.len(),5);
    assert!(matches!(plan.values[0].instruction,Instruction::State(0)));
    assert!(matches!(plan.values[1].instruction,Instruction::Parameter(0)));
    assert!(matches!(plan.values[2].instruction,Instruction::Parameter(1)));
    assert!(matches!(plan.values[3].instruction,Instruction::BoolConstant(true)));
    assert!(matches!(plan.values[4].instruction,Instruction::Constant(0)));
    let c=plan.completion.unwrap();assert_eq!((c.complete,c.on_token,c.off_token,c.on_parameter,c.off_parameter),(3,1,2,0,1));
    assert_eq!(plan.writes,[(0,3)]);assert_eq!(plan.output,4);
    assert_eq!((layout.state_bytes,layout.parameter_offset,layout.fingerprint),(44,20,FINGERPRINT));
    assert_eq!(layout.completion_offset(&plan),Some(28));
    assert_eq!((plan.saved_mode_offset(),plan.mode_offset(),plan.report_offset()),(24,28,Some(32)));
    assert_eq!((layout.context_words(&plan),layout.frame_bytes),(12,120));
    let e=native_public::encode_completion_legacy_events(&plan,&layout).unwrap();
    assert_eq!(e.stack_bytes,152);assert_eq!(e.functions.iter().map(|f|f.name).collect::<Vec<_>>(),EXPORTS);
    for (name,frame,context,prolog) in [("aud_process",120,64,4),("aud_process_events",152,96,7)]{
        let f=function(&e,name);let bytes=&e.bytes[f.start as usize..f.end as usize];
        save(directory.join(format!("{name}-original-fragment.bin")),bytes);
        assert!(import_shape(bytes,frame,context));
        let at=capture_shape(bytes).expect("one computed-next capture fragment per function");
        let mut wrong_root=bytes.to_vec();wrong_root[at+2..at+6].copy_from_slice(&4u32.to_le_bytes());
        save(directory.join(format!("{name}-wrong-incoming-root.bin")),&wrong_root);
        assert!(capture_shape(&wrong_root).is_none());
        let mut wrong_token=bytes.to_vec();wrong_token[at+19..at+23].copy_from_slice(&12u32.to_le_bytes());
        save(directory.join(format!("{name}-wrong-on-token.bin")),&wrong_token);
        assert!(capture_shape(&wrong_token).is_none());
        assert_eq!(f.stack_bytes,frame as usize);assert_eq!(f.prolog_bytes,prolog);
    }
    let cases=[
        ("none-ordinary",include_str!("../../examples/cooperation_effect.aud"),"C060_NONE_ORDINARY_ROOT","original",false),
        ("none-events",include_str!("../../examples/cooperation_effect.aud"),"C060_NONE_EVENTS_ROOT","original",true),
        ("dyadic-ordinary",include_str!("../../docs/development/C053/fixtures/dyadic.aud"),"C060_C055_ORDINARY_ROOT","wrapper",false),
        ("latched-events",include_str!("../../docs/development/C035/fixtures/latched.aud"),"C060_C057_EVENTS_ROOT","wrapper",true),
        ("event-dyadic",include_str!("../../docs/development/C060/fixtures/event-dyadic.aud"),"C064_C060_EVENTS_ROOT","wrapper",true),
        ("incoming-events",include_str!("../../docs/development/C035/fixtures/incoming.aud"),"C068_C064_INCOMING_ROOT","wrapper",true)];
    for (name,source,variable,stem,events) in cases{
        let (_,p,l)=fixture(source);
        let encoded=match(p.completion.is_some(),events){
            (true,true)=>native_public::encode_completion_legacy_events(&p,&l),
            (true,false)=>native_public::encode_completion_legacy(&p,&l),
            (false,true)=>native_public::encode_with_events(&p,&l),
            (false,false)=>native_public::encode(&p,&l)}.unwrap();
        let baseline=PathBuf::from(std::env::var_os(variable).unwrap());
        let sub=directory.join(name);fs::create_dir(&sub).unwrap();
        for (extension,data) in [("bin",encoded.bytes.as_slice()),("obj",encoded.object.as_slice()),("s",encoded.assembly.as_bytes())]{
            let filename=format!("{stem}.{extension}");save(sub.join(&filename),data);
            assert_eq!(data,fs::read(baseline.join(&filename)).unwrap(),"historical {name}/{filename}");
        }
    }
    assert!(native_public::encode_with_events(&plan,&layout).is_err());
    assert!(public::emit_llvm(&plan,&layout).is_err());
    save(directory.join("scope.json"),r#"{"complete_historical_files_equal":18,"static_capture_shape_controls":4,"normalization_shape_only":true,"machine_admission":false,"public_factories_remain_closed":true,"generated_native_executions":0}"#);
}

#[test]
fn c068_original_event_object_matches_trusted_assembler(){
    let (_,plan,layout)=fixture(oracle::SOURCE);
    let e=native_public::encode_completion_legacy_events(&plan,&layout).unwrap();
    let directory=output("c068-object");let source=directory.join("wrapper.s");
    let obj=directory.join("wrapper.obj");let trusted=directory.join("trusted.obj");
    // Retain all original complete output before representation assertions/tools.
    save(&source,&e.assembly);save(&obj,&e.object);save(directory.join("wrapper.bin"),&e.bytes);
    let original=Coff::parse(&e.object);
    assert_eq!(original.sections.iter().map(|s|s.name.as_str()).collect::<Vec<_>>(),[".text",".pdata",".xdata"]);
    assert_eq!(e.bytes.len(),3555);assert_eq!(original.section(".text").bytes,e.bytes);
    assert!(original.section(".text").relocations.is_empty());
    assert_eq!(e.functions.iter().map(|f|f.name).collect::<Vec<_>>(),EXPORTS);check_globals(&original,&e,false);
    let mut expected=Vec::new();
    for (i,(name,next,frame,prolog,epilog)) in [
        ("aud_process","aud_query_events",120usize,&[0x48,0x83,0xec,0x78][..],&[0x48,0x83,0xc4,0x78,0xc3][..]),
        ("aud_process_events","aud_completion_info_v1",152usize,&[0x48,0x81,0xec,0x98,0,0,0][..],&[0x48,0x81,0xc4,0x98,0,0,0,0xc3][..])].into_iter().enumerate(){
        let f=function(&e,name);let at=i as u32*12;let code=&e.bytes[f.start as usize..f.end as usize];
        assert_eq!(f.end,function(&e,next).start);assert_eq!(f.stack_bytes,frame);
        assert_eq!(f.prolog_bytes as usize,prolog.len());assert!(code.starts_with(prolog)&&code.ends_with(epilog));
        expected.extend([(at,".text".into(),f.start,3),(at+4,".text".into(),function(&e,next).start,3),(at+8,".xdata".into(),i as u32*8,3)]);
    }
    assert_eq!(original.normalized_pdata(),expected);
    assert_eq!(original.section(".xdata").bytes,&[1,4,1,0,4,226,0,0,1,7,2,0,7,1,19,0]);
    assert!(original.section(".xdata").relocations.is_empty());
    tool(&directory,"assemble","clang",&["--target=x86_64-pc-windows-msvc".into(),"-march=x86-64".into(),
        "-mno-incremental-linker-compatible".into(),"-x".into(),"assembler".into(),"-c".into(),
        source.display().to_string(),"-o".into(),trusted.display().to_string()]);
    let bytes=fs::read(trusted).unwrap();let assembled=Coff::parse(&bytes);
    assert_eq!(assembled.section(".text").bytes,e.bytes);assert!(assembled.section(".text").relocations.is_empty());
    assert_eq!(assembled.section(".xdata").bytes,original.section(".xdata").bytes);
    assert!(assembled.section(".xdata").relocations.is_empty());
    assert_eq!(assembled.normalized_pdata(),expected);check_globals(&assembled,&e,true);
    let listing=tool(&directory,"disassembly","llvm-objdump",&["-d".into(),"--x86-asm-syntax=intel".into(),obj.display().to_string()]);
    save(directory.join("wrapper.disassembly.txt"),&listing);
    let listing=String::from_utf8(listing).unwrap();
    assert_eq!(listing.matches("setne").count(),2);assert_eq!(listing.matches("stmxcsr").count(),2);
    assert_eq!(listing.matches("ldmxcsr").count(),4);
    assert!(!listing.lines().any(|line|line.split_whitespace().any(|word|matches!(word,"call"|"callq"))));
    let unwind=tool(&directory,"unwind-symbols","llvm-readobj",&["--unwind".into(),"--symbols".into(),obj.display().to_string()]);
    save(directory.join("wrapper.unwind-symbols.txt"),unwind);
    save(directory.join("scope.json"),format!("{{\"source\":\"ComputedBody\",\"backend\":\"native\",\"opt\":3,\"events\":true,\"text_bytes\":{},\"text_equal\":true,\"unwind_bytes_equal\":16,\"pdata_meanings_equal\":6,\"exact_function_symbols\":10,\"linked\":false,\"loaded\":false,\"machine_admission\":false,\"generated_native_executions\":0}}\n",e.bytes.len()));
}

// COFF/command reader reused byte-exact from the frozen C060 test utility.
fn u16_at(bytes: &[u8], at: usize) -> u16 { u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap()) }
fn u32_at(bytes: &[u8], at: usize) -> u32 { u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) }
fn cstring(bytes: &[u8]) -> String {
    String::from_utf8(bytes[..bytes.iter().position(|value| *value == 0).unwrap_or(bytes.len())].to_vec()).unwrap()
}
struct Section<'a> { name: String, bytes: &'a [u8], relocations: &'a [u8] }
struct Symbol { name: String, value: u32, section: i16, kind: u16, storage: u8 }
struct Coff<'a> { sections: Vec<Section<'a>>, symbols: Vec<Option<Symbol>> }
impl<'a> Coff<'a> {
    fn parse(bytes: &'a [u8]) -> Self {
        assert_eq!(u16_at(bytes, 0), 0x8664);
        assert_eq!(u16_at(bytes, 16), 0);
        let symbol_start = u32_at(bytes, 8) as usize;
        let symbol_count = u32_at(bytes, 12) as usize;
        let strings_start = symbol_start + symbol_count * 18;
        let strings_len = u32_at(bytes, strings_start) as usize;
        let strings = &bytes[strings_start..strings_start + strings_len];
        let mut sections = Vec::new();
        for index in 0..u16_at(bytes, 2) as usize {
            let at = 20 + index * 40;
            let start = u32_at(bytes, at + 20) as usize;
            let size = u32_at(bytes, at + 16) as usize;
            let relocation_start = u32_at(bytes, at + 24) as usize;
            let relocation_bytes = u16_at(bytes, at + 32) as usize * 10;
            sections.push(Section { name: cstring(&bytes[at..at + 8]), bytes: &bytes[start..start + size],
                relocations: &bytes[relocation_start..relocation_start + relocation_bytes] });
        }
        let mut symbols: Vec<Option<Symbol>> = (0..symbol_count).map(|_| None).collect();
        let mut index = 0;
        while index < symbol_count {
            let at = symbol_start + index * 18;
            let name = if u32_at(bytes, at) == 0 { cstring(&strings[u32_at(bytes, at + 4) as usize..]) }
                else { cstring(&bytes[at..at + 8]) };
            symbols[index] = Some(Symbol { name, value: u32_at(bytes, at + 8), section: u16_at(bytes, at + 12) as i16,
                kind: u16_at(bytes, at + 14), storage: bytes[at + 16] });
            index += 1 + usize::from(bytes[at + 17]);
        }
        Self { sections, symbols }
    }
    fn section(&self, name: &str) -> &Section<'a> { self.sections.iter().find(|item| item.name == name).unwrap() }
    fn normalized_pdata(&self) -> Vec<(u32, String, u32, u16)> {
        let pdata = self.section(".pdata");
        assert_eq!((pdata.bytes.len(), pdata.relocations.len()), (24, 60));
        let mut rows = Vec::new();
        for relocation in pdata.relocations.chunks_exact(10) {
            let offset = u32_at(relocation, 0);
            let symbol = self.symbols[u32_at(relocation, 4) as usize].as_ref().unwrap();
            assert!(symbol.section > 0);
            rows.push((offset, self.sections[symbol.section as usize - 1].name.clone(),
                symbol.value.checked_add(u32_at(pdata.bytes, offset as usize)).unwrap(), u16_at(relocation, 8)));
        }
        rows.sort(); rows
    }
}

fn tool(directory: &Path, stage: &str, name: &str, arguments: &[String]) -> Vec<u8> {
    let executable = artifact::tool(name);
    let mut command = format!("tool={executable:?}\n");
    for (index, argument) in arguments.iter().enumerate() { writeln!(command, "argv[{index}]={argument:?}").unwrap(); }
    command.push_str("removed_env=CCC_OVERRIDE_OPTIONS,LINK,_LINK_\nroot_owns_overall_timeout=true\n");
    save(directory.join(format!("{stage}.command.txt")), command);
    let child = Command::new(&executable).args(arguments)
        .env_remove("CCC_OVERRIDE_OPTIONS").env_remove("LINK").env_remove("_LINK_").output();
    let result = match child {
        Ok(value) => value,
        Err(error) => {
            save(directory.join(format!("{stage}.spawn-error.txt")), error.to_string());
            panic!("root-pinned {name} failed to start: {error}");
        }
    };
    save(directory.join(format!("{stage}.stdout")), &result.stdout);
    save(directory.join(format!("{stage}.stderr")), &result.stderr);
    save(directory.join(format!("{stage}.status.txt")), format!("{}\n", result.status));
    assert!(result.status.success(), "{name}: {}", String::from_utf8_lossy(&result.stderr));
    result.stdout
}
