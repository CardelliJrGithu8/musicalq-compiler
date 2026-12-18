//! C075 external API qualification only: emit and independently assemble; never
//! link, load, interpret, or execute generated DSP. This held draft is copied
//! byte-exact to tests/c075_completion_public.rs only after root intake.
use musicalqcompiler::{
    artifact::{self, Backend}, emit_native_completion_legacy,
    emit_native_completion_legacy_events, llvm, native,
    native_public::{self, Function, PublicEncoding}, plan::Plan,
    public::{self, Layout, Storage},
};
use musicalqlang::ir::{Op, Program, Rate, TableResource, Type};
use std::{collections::BTreeSet, ffi::OsString, fmt::Write as _,
    fs::{self, OpenOptions}, io::Write as _, path::{Path, PathBuf},
    process::{Command, Output}};

const INCOMING: &str = include_str!("../docs/development/C035/fixtures/incoming.aud");
const COMPUTED: &str = include_str!("../docs/development/C035/fixtures/computed.aud");
const LATCHED: &str = include_str!("../docs/development/C035/fixtures/latched.aud");
const DYADIC: &str = include_str!("../docs/development/C053/fixtures/dyadic.aud");
const EVENT_DYADIC: &str = include_str!("../docs/development/C060/fixtures/event-dyadic.aud");
const NONE: &str = include_str!("../examples/cooperation_effect.aud");
const EXPORTS: [&str; 8] = ["aud_query", "aud_prepare", "aud_reset", "aud_release",
    "aud_set_param", "aud_process", "aud_completion_info_v1", "aud_completion_read_v1"];
const NONE_ERROR: &str = "Native completion emission requires a completion declaration";
type Emit = fn(&Program) -> musicalqcompiler::Result<PublicEncoding>;

fn json(value: &str) -> String {
    let mut result = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => result.push_str("\\\""), '\\' => result.push_str("\\\\"),
            '\n' => result.push_str("\\n"), '\r' => result.push_str("\\r"),
            '\t' => result.push_str("\\t"), ch if ch <= '\u{1f}' => {
                write!(result, "\\u{:04x}", ch as u32).unwrap();
            }, ch => result.push(ch),
        }
    }
    result.push('"'); result
}
fn save(path: impl AsRef<Path>, data: impl AsRef<[u8]>) {
    let mut file = OpenOptions::new().write(true).create_new(true)
        .open(path.as_ref()).expect("exclusive retained C075 output");
    file.write_all(data.as_ref()).unwrap(); file.flush().unwrap(); file.sync_all().unwrap();
}
fn required_path(name: &str) -> PathBuf {
    let value = PathBuf::from(std::env::var_os(name).unwrap_or_else(|| panic!("root must set {name}")));
    assert!(value.is_absolute(), "absolute root-declared {name}"); value
}
fn directory(name: &str) -> PathBuf {
    let root = required_path("MUSICALQ_TEST_ARTIFACT_ROOT"); assert!(root.is_dir());
    let path = root.join(name); fs::create_dir(&path).expect("fresh C075 method directory"); path
}
fn child_environment() -> Vec<(OsString, OsString)> {
    let system = std::env::var_os("SystemRoot").expect("root-declared SystemRoot");
    let mut result = vec![(OsString::from("SystemRoot"), system.clone()),
        (OsString::from("PATH"), PathBuf::from(system).join("System32").into_os_string())];
    for key in ["TEMP", "TMP", "MUSICALQ_LLVM_BIN"] {
        let value = required_path(key); assert!(value.is_dir(), "root provisions {key}");
        result.push((key.into(), value.into_os_string()));
    }
    result
}
fn capture(dir: &Path, label: &str, executable: &Path, arguments: &[String]) -> Output {
    assert!(executable.is_absolute() && executable.is_file());
    let environment = child_environment();
    let args = arguments.iter().map(|x| json(x)).collect::<Vec<_>>().join(",");
    let env = environment.iter().map(|(key,value)| format!("{}:{}",
        json(&key.to_string_lossy()), json(&value.to_string_lossy()))).collect::<Vec<_>>().join(",");
    save(dir.join(format!("{label}.invocation.json")), format!(
        "{{\"executable\":{},\"arguments\":[{}],\"cwd\":{},\"environment\":{{{}}},\"shell\":false,\"root_owns_overall_timeout\":true}}\n",
        json(&executable.display().to_string()), args, json(&dir.display().to_string()), env));
    let result = Command::new(executable).args(arguments).current_dir(dir).env_clear()
        .envs(environment).output();
    match result {
        Ok(output) => {
            save(dir.join(format!("{label}.stdout.bin")), &output.stdout);
            save(dir.join(format!("{label}.stderr.bin")), &output.stderr);
            save(dir.join(format!("{label}.result.json")), format!(
                "{{\"launched\":true,\"success\":{},\"exit_code\":{},\"stdout_bytes\":{},\"stderr_bytes\":{},\"launch_error\":null}}\n",
                output.status.success(), output.status.code().map_or("null".into(), |n|n.to_string()),
                output.stdout.len(), output.stderr.len()));
            // Raw bytes and status precede these extent/status assertions.
            assert!(output.stdout.len() <= 2*1024*1024 && output.stderr.len() <= 2*1024*1024,
                "root aggregate capture limit remains independently required");
            output
        },
        Err(error) => {
            save(dir.join(format!("{label}.stdout.bin")), []);
            save(dir.join(format!("{label}.stderr.bin")), []);
            save(dir.join(format!("{label}.result.json")), format!(
                "{{\"launched\":false,\"success\":false,\"exit_code\":null,\"stdout_bytes\":0,\"stderr_bytes\":0,\"launch_error\":{}}}\n", json(&error.to_string())));
            panic!("retained {label} launch error: {error}");
        },
    }
}
fn tool(dir: &Path, label: &str, name: &str, args: &[String]) -> Output {
    let executable = required_path("MUSICALQ_LLVM_BIN").join(format!("{name}.exe"));
    assert_eq!(artifact::tool(name), executable, "public tool selector joins declared origin");
    capture(dir,label,&executable,args)
}
fn compiled(source: &str) -> Program { musicalqlang::compile(source,None).expect("pinned canonical frontend") }
fn save_encoding(dir: &Path, stem: &str, value: &PublicEncoding) {
    save(dir.join(format!("{stem}.bin")), &value.bytes);
    save(dir.join(format!("{stem}.obj")), &value.object);
    save(dir.join(format!("{stem}.s")), value.assembly.as_bytes());
    save(dir.join(format!("{stem}.functions.txt")), format!("stack_bytes={}\n{:#?}\n",value.stack_bytes,value.functions));
}
fn refusal_row(label: &str, reason: Option<&str>) -> String {
    format!("{{\"label\":{},\"refused\":{},\"reason\":{}}}", json(label),reason.is_some(),
        reason.map_or("null".into(),json))
}
fn require_reason(reason: Option<&str>, fragments: &[&str]) {
    let value = reason.expect("expected explicit refusal, no fallback");
    for fragment in fragments { assert!(value.contains(fragment), "missing causal {fragment:?}: {value}"); }
}
fn metadata(value: &PublicEncoding) -> Vec<(&'static str,u32,u32,u8,usize,Option<u32>)> {
    value.functions.iter().map(|f|(f.name,f.start,f.end,f.prolog_bytes,f.stack_bytes,f.epilog_start)).collect()
}

#[test]
fn c075_program_only_admission_and_closed_defaults() {
    let dir = directory("c075-admission"); let original = compiled(COMPUTED);
    save(dir.join("source.aud"),COMPUTED);
    let emitters: [(&str,Emit);2] = [("ordinary",emit_native_completion_legacy),
        ("events",emit_native_completion_legacy_events)];
    let mut observations = Vec::new();
    for kind in 0..7 {
        let mut program = original.clone();
        let (label,fragments): (&str,&[&str]) = match kind {
            0 => { program.completion=None; ("none",&[NONE_ERROR]) },
            1 => { program.inputs=vec!["x".into()]; ("input",&["input-free"]) },
            2 => { program.tables.push(TableResource{id:0,name:"unused".into(),elements:vec![0]});
                ("declared-unused-table",&["table-free"]) },
            3 => { program.completion.as_mut().unwrap().complete=program.nodes.len();
                ("malformed-completion-root",&["completion roots","valid"]) },
            4 => { let c=program.completion.as_mut().unwrap();c.on_parameter=c.off_parameter;
                ("aliased-controls",&["completion controls","distinct"]) },
            5 => { let constant=program.nodes[program.outputs[0].node].clone();program.nodes.resize(1100,constant);
                ("overbound-context",&["frame","below 4096"]) },
            6 => {
                let a=program.nodes.iter().position(|node| node.ty==Type::F32 && matches!(&node.op,Op::Parameter(0))).unwrap();
                let b=program.nodes.iter().position(|node| node.ty==Type::F32 && matches!(&node.op,Op::Parameter(1))).unwrap();
                let at=program.nodes.len();assert!(a<at && b<at && a!=b);
                let mut node=program.nodes[program.outputs[0].node].clone();
                node.op=Op::Binary("%".into(),a,b);node.ty=Type::F32;node.rate=Rate::Parameter;node.owner=None;
                program.nodes.push(node);program.outputs[0].node=at;
                ("unsupported-program-op",&["operator '%'","unsupported"]) },
            _ => unreachable!(),
        };
        let case=dir.join(label);fs::create_dir(&case).unwrap();
        save(case.join("program-debug.txt"),format!("{program:#?}\n"));
        let source_verification=program.verify().map_err(|e|e.to_string());
        save(case.join("program-verification.json"),refusal_row("program.verify",source_verification.as_ref().err().map(String::as_str)));
        let mut reasons=Vec::new();
        for (mode,emit) in emitters {
            let result=emit(&program);
            if let Ok(encoded)=&result { save_encoding(&case,&format!("unexpected-{mode}"),encoded); }
            let reason=result.err();let row=refusal_row(mode,reason.as_deref());
            save(case.join(format!("{mode}-refusal.json")),format!("{row}\n"));
            observations.push(format!("{{\"case\":{},\"api\":{}}}",json(label),row));
            reasons.push(reason);
        }
        // Both API observations are durable before causal assertions.
        if matches!(kind,0|1|2|5) { assert!(source_verification.is_ok(), "isolated valid-Program capability/bound case"); }
        for reason in &reasons { require_reason(reason.as_deref(),fragments); }
        if kind==0 { for reason in reasons { assert_eq!(reason.as_deref(),Some(NONE_ERROR)); } }
    }
    save(dir.join("program-refusals.json"),format!("[{}]\n",observations.join(",")));
    assert_eq!(observations.len(),14);

    let plan=Plan::lower(&original).unwrap();let layout=Layout::new(&original,&plan).unwrap();
    let barrier=dir.join("output-parent-is-a-regular-file");save(&barrier,b"C075 unchanged output barrier\n");
    let barrier_bytes=fs::read(&barrier).unwrap();
    let mut factory_rows=Vec::new();let mut factory_count=0usize;
    for backend in [Backend::Native,Backend::Llvm,Backend::NativeAllocated] {
        for family in ["internal","ordinary-public","events-public"] {
            let label=format!("{}-{family}",backend.name());let target=barrier.join(&label);
            let result=match family {
                "internal"=>artifact::build(&plan,backend,&target,3).map(|_|()),
                "ordinary-public"=>public::build(&original,backend,&target,3).map(|_|()),
                "events-public"=>public::build_with_events(&original,backend,&target,3).map(|_|()),
                _=>unreachable!(),
            };
            let reason=result.err();let row=refusal_row(&label,reason.as_deref());
            save(dir.join(format!("factory-{label}.json")),format!("{row}\n"));factory_rows.push(row);
            require_reason(reason.as_deref(),&["completion"]);assert!(!target.exists());factory_count+=1;
        }
        for storage in [Storage::Legacy,Storage::Compact,Storage::Ssa] {
            for events in [false,true] {
                let label=format!("{}-{storage:?}-events-{events}",backend.name());let target=barrier.join(&label);
                let reason=public::build_with_options(&original,backend,&target,3,events,storage).err();
                let row=refusal_row(&label,reason.as_deref());save(dir.join(format!("options-{label}.json")),format!("{row}\n"));
                factory_rows.push(row);require_reason(reason.as_deref(),&["completion"]);
                assert!(!target.exists());factory_count+=1;
            }
        }
    }
    save(dir.join("factory-refusals.json"),format!("[{}]\n",factory_rows.join(",")));
    assert_eq!(factory_count,27);
    let encoders=[
        ("native-public",native_public::encode(&plan,&layout).map(|_|())),
        ("native-public-events",native_public::encode_with_events(&plan,&layout).map(|_|())),
        ("native-tick",native::encode(&plan).map(|_|())),
        ("native-block",native::encode_block(&plan).map(|_|())),
        ("llvm-internal",llvm::emit(&plan).map(|_|())),
        ("llvm-public",public::emit_llvm(&plan,&layout).map(|_|())),
    ];
    for (name,result) in encoders {
        let reason=result.err();save(dir.join(format!("encoder-{name}.json")),format!("{}\n",refusal_row(name,reason.as_deref())));
        require_reason(reason.as_deref(),&["completion"]);
    }
    let executable=PathBuf::from(env!("CARGO_BIN_EXE_audioc"));
    for (name,abi,events) in [("internal-off","internal","off"),("public-off","public","off"),("public-on","public","on")] {
        let target=barrier.join(format!("cli-{name}"));
        let output=capture(&dir,&format!("cli-{name}"),&executable,&[
            "build".into(),dir.join("source.aud").display().to_string(),"--backend".into(),"native".into(),
            "--abi".into(),abi.into(),"--public-events".into(),events.into(),"--out".into(),target.display().to_string()]);
        assert!(!output.status.success());let stderr=String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("completion")&&!stderr.contains("unknown flag"),"causal completion refusal: {stderr}");
        assert!(!target.exists());
    }
    assert!(barrier.is_file());assert_eq!(fs::read(&barrier).unwrap(),barrier_bytes);
    save(dir.join("scope.json"),b"{\"test_methods\":1,\"program_causes\":7,\"program_api_refusals\":14,\"factory_refusals\":27,\"encoder_refusals\":6,\"cli_refusals\":3,\"output_barrier_preserved\":true,\"generated_dsp_links\":0,\"generated_native_executions\":0}\n");
}

fn bytes(bytes: &[u8], at: usize, count: usize) -> &[u8] {
    bytes.get(at..at.checked_add(count).expect("bounded COFF sum")).expect("bounded COFF slice")
}
fn u16_at(value:&[u8],at:usize)->u16 {u16::from_le_bytes(bytes(value,at,2).try_into().unwrap())}
fn u32_at(value:&[u8],at:usize)->u32 {u32::from_le_bytes(bytes(value,at,4).try_into().unwrap())}
fn short_name(value:&[u8])->String {
    let end=value.iter().position(|b|*b==0).unwrap_or(value.len());String::from_utf8(value[..end].to_vec()).unwrap()
}
fn cstring(value:&[u8])->String {
    let end=value.iter().position(|b|*b==0).expect("terminated COFF string");String::from_utf8(value[..end].to_vec()).unwrap()
}
struct Section<'a>{name:String,data:&'a[u8],relocations:&'a[u8],characteristics:u32}
struct Symbol{name:String,value:u32,section:i16,kind:u16,storage:u8}
struct Coff<'a>{sections:Vec<Section<'a>>,symbols:Vec<Option<Symbol>>}
impl<'a>Coff<'a>{
    fn parse(raw:&'a[u8])->Self{
        assert!(raw.len()>=20);assert_eq!(u16_at(raw,0),0x8664);assert_eq!(u16_at(raw,16),0);
        let count=u16_at(raw,2)as usize;assert!(count<=16);bytes(raw,20,count*40);
        let symbol_at=u32_at(raw,8)as usize;let symbol_count=u32_at(raw,12)as usize;
        assert!(symbol_count<=4096);bytes(raw,symbol_at,symbol_count*18);
        let string_at=symbol_at.checked_add(symbol_count*18).unwrap();let string_len=u32_at(raw,string_at)as usize;
        assert!(string_len>=4);let strings=bytes(raw,string_at,string_len);assert_eq!(string_at+string_len,raw.len());
        let mut sections=Vec::new();
        for i in 0..count{
            let at=20+i*40;let size=u32_at(raw,at+16)as usize;let start=u32_at(raw,at+20)as usize;
            let rel=u32_at(raw,at+24)as usize;let rel_count=u16_at(raw,at+32)as usize;
            assert_eq!(u32_at(raw,at+28),0);assert_eq!(u16_at(raw,at+34),0);
            sections.push(Section{name:short_name(bytes(raw,at,8)),data:bytes(raw,start,size),
                relocations:bytes(raw,rel,rel_count*10),characteristics:u32_at(raw,at+36)});
        }
        assert_eq!(sections.iter().map(|s|s.name.as_str()).collect::<BTreeSet<_>>().len(),sections.len());
        let mut symbols:Vec<Option<Symbol>>=(0..symbol_count).map(|_|None).collect();let mut i=0usize;
        while i<symbol_count{
            let at=symbol_at+i*18;let name=if u32_at(raw,at)==0{
                let offset=u32_at(raw,at+4)as usize;assert!(offset>=4&&offset<string_len);cstring(&strings[offset..])
            }else{short_name(bytes(raw,at,8))};
            let aux=raw[at+17]as usize;assert!(i+aux<symbol_count);
            symbols[i]=Some(Symbol{name,value:u32_at(raw,at+8),section:u16_at(raw,at+12)as i16,
                kind:u16_at(raw,at+14),storage:raw[at+16]});i+=1+aux;
        }
        Self{sections,symbols}
    }
    fn section(&self,name:&str)->&Section<'a>{self.sections.iter().find(|s|s.name==name).unwrap()}
    fn pdata(&self)->Vec<(u32,String,u32,u16)>{
        let section=self.section(".pdata");assert_eq!((section.data.len(),section.relocations.len()),(12,30));
        let mut rows=Vec::new();
        for rel in section.relocations.chunks_exact(10){
            let at=u32_at(rel,0);assert!([0,4,8].contains(&at));assert_eq!(u16_at(rel,8),3);
            let symbol=self.symbols.get(u32_at(rel,4)as usize).unwrap().as_ref().unwrap();assert!(symbol.section>0);
            let target=self.sections.get(symbol.section as usize-1).unwrap();
            rows.push((at,target.name.clone(),symbol.value.checked_add(u32_at(section.data,at as usize)).unwrap(),u16_at(rel,8)));
        }
        rows.sort();rows
    }
    fn globals(&self,e:&PublicEncoding,trusted:bool){
        let globals=self.symbols.iter().flatten().filter(|s|s.storage==2).collect::<Vec<_>>();
        let mut names=globals.iter().map(|s|s.name.as_str()).collect::<Vec<_>>();names.sort();
        let mut expected=EXPORTS.to_vec();expected.sort();assert_eq!(names,expected);
        for f in &e.functions{
            let wanted=if trusted&&!matches!(f.name,"aud_completion_info_v1"|"aud_completion_read_v1"){0}else{0x20};
            let matches=globals.iter().filter(|s|s.name==f.name&&s.value==f.start&&s.section>0
                &&self.sections[s.section as usize-1].name==".text"&&s.kind==wanted).count();
            assert_eq!(matches,1,"exact function metadata {}",f.name);
        }
    }
}
fn function<'a>(value:&'a PublicEncoding,name:&str)->&'a Function{value.functions.iter().find(|f|f.name==name).unwrap()}

#[test]
fn c526_mono_effect_reproduces_admitted_objects() {
    use musicalqcompiler::emit_native_completion_legacy_effect;

    let program = compiled(include_str!("../docs/development/C526/fixtures/mono_effect.aud"));
    let plan = Plan::lower(&program).unwrap();
    let layout = Layout::new(&program, &plan).unwrap();
    assert!(plan.has_input && plan.channels.is_none());
    assert_eq!((layout.state_bytes, layout.completion_offset(&plan)), (44, Some(28)));

    for (events, expected) in [
        (false, "1005b3bc9b15238704d9a3146454d8753ea6ba0ab351132e63e4f7a3dd2c6781"),
        (true, "f56949790e1c508085031ea1b452013b5e74c883ecab53d9d3f5b71826e29e77"),
    ] {
        let encoded = emit_native_completion_legacy_effect(&program, events).unwrap();
        assert_eq!(musicalqlang::table_resource::sha256(&encoded.object), expected);
    }
    require_reason(emit_native_completion_legacy(&program).err().as_deref(), &["input-free"]);
    require_reason(emit_native_completion_legacy_events(&program).err().as_deref(), &["input-free"]);
}

#[test]
fn c528_mono_llvm_effect_reproduces_admitted_ir() {
    use musicalqcompiler::{
        emit_llvm_completion_legacy, emit_llvm_completion_legacy_effect,
        emit_llvm_completion_legacy_events,
    };

    let effect = compiled(include_str!("../docs/development/C526/fixtures/mono_effect.aud"));
    let generator = compiled(INCOMING);
    let mut table_effect = effect.clone();
    table_effect.tables.push(musicalqlang::ir::TableResource {
        id: 0,
        name: "unused".into(),
        elements: vec![0],
    });
    let mut unreported = effect.clone();
    unreported.completion = None;

    for (events, expected_ir) in [
        (false, "81de7b6b2b28949a082a91c907a41855778689b21fedb3954702a324c7d90f74"),
        (true, "f20e2a2d94cc2e19a5617929ef409b39b03bbf07949a5d9b2a23f7cb94e7fc85"),
    ] {
        let ir = emit_llvm_completion_legacy_effect(&effect, events).unwrap();
        assert_eq!(musicalqlang::table_resource::sha256(ir.as_bytes()), expected_ir);
        require_reason(
            emit_llvm_completion_legacy_effect(&generator, events).err().as_deref(),
            &["mono input"],
        );
        require_reason(
            emit_llvm_completion_legacy_effect(&table_effect, events).err().as_deref(),
            &["table-free"],
        );
        require_reason(
            emit_llvm_completion_legacy_effect(&unreported, events).err().as_deref(),
            &["completion declaration"],
        );
    }
    require_reason(emit_llvm_completion_legacy(&effect).err().as_deref(), &["input-free"]);
    require_reason(emit_llvm_completion_legacy_events(&effect).err().as_deref(), &["input-free"]);
}

#[test]
fn c530_mono_llvm_table_effect_reproduces_admitted_ir() {
    use musicalqcompiler::{emit_llvm_completion_legacy_effect, emit_llvm_completion_legacy_table_effect};

    let effect = compiled(include_str!("../docs/development/C530/fixtures/table_effect.aud"));
    let plain = compiled(include_str!("../docs/development/C526/fixtures/mono_effect.aud"));
    let mut no_observation = effect.clone();
    no_observation.completion = None;
    for (events, expected) in [
        (false, "ca2a108ebcdcf5b2461c0fb3403d3e2ead7c6ff148ea0080a4251c086c9469ba"),
        (true, "ac26a5b636f1360d4bee20c9bb21a1db99a88cd69ac12b6e4c199b879be59718"),
    ] {
        let ir = emit_llvm_completion_legacy_table_effect(&effect, events).unwrap();
        assert_eq!(musicalqlang::table_resource::sha256(ir.as_bytes()), expected);
        require_reason(emit_llvm_completion_legacy_effect(&effect, events).err().as_deref(), &["table-free"]);
        require_reason(
            emit_llvm_completion_legacy_table_effect(&plain, events).err().as_deref(),
            &["immutable tables"],
        );
        require_reason(
            emit_llvm_completion_legacy_table_effect(&no_observation, events).err().as_deref(),
            &["completion declaration"],
        );
    }
}

#[test]
fn c538_fixed_delay_completion_reproduces_admitted_payloads() {
    use musicalqcompiler::{emit_llvm_completion_legacy_fixed_delay_effect, emit_native_completion_legacy_fixed_delay_effect};
    use musicalqlang::table_resource::sha256;

    const SOURCE: &str = include_str!("../docs/development/C536/delay-effect.aud");
    let program = compiled(SOURCE);
    let (plan, layout) = Layout::for_fixed_delay_completion(&program).unwrap();
    layout.verify_program(&program, &plan).unwrap();
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan)), (64, 40, Some(48)));
    assert!(Plan::lower(&program).unwrap_err().contains("delay"));

    let changed = compiled(&SOURCE.replace("tap(history, 2 + 2)", "tap(history, 3)"));
    let (other_plan, other_layout) = Layout::for_fixed_delay_completion(&changed).unwrap();
    assert_eq!(other_layout.fingerprint, layout.fingerprint);
    assert!(layout.verify_program(&changed, &plan).unwrap_err().contains("certificate differs"));
    assert!(layout.verify_program(&program, &other_plan).unwrap_err().contains("certificate"));
    let dynamic = compiled(&SOURCE.replace("tap(history, 2 + 2)", "tap(history, to_i32(x))"));
    assert!(Layout::for_fixed_delay_completion(&dynamic).unwrap_err().contains("delay"));

    for (events, coff, ir) in [
        (false, "d25a986b5f1d902bad190226480b1156c497480c748b9273c333f7744f2f7292",
                "6456ac0f68ca1c00dd1f2177d8f7cd9198afc0750b3f3b6e25e646732586d16d"),
        (true, "57c18a1725598f6ac22a2cb52fada9075fc1b5e9d7c5d4642e32679e802188b1",
               "9136b3823bac4da8f85726d74920c6b80265cfc85946483d7f584b719225c1c7"),
    ] {
        let native = emit_native_completion_legacy_fixed_delay_effect(&program, events).unwrap();
        let llvm = emit_llvm_completion_legacy_fixed_delay_effect(&program, events).unwrap();
        assert_eq!(sha256(&native.object), coff);
        assert_eq!(sha256(llvm.as_bytes()), ir);
    }
}

#[test]
fn c532_mono_native_table_effect_reproduces_admitted_objects() {
    use musicalqcompiler::{emit_native_completion_legacy_table_effect, table_audit};

    let effect = compiled(include_str!("../docs/development/C530/fixtures/table_effect.aud"));
    let plan = Plan::lower(&effect).unwrap();
    let layout = Layout::new(&effect, &plan).unwrap();
    let plain = compiled(include_str!("../docs/development/C526/fixtures/mono_effect.aud"));
    let mut no_observation = effect.clone();
    no_observation.completion = None;

    for (events, expected) in [
        (false, "8b71d0dd0a2b7e0c81e51f59c5a08db93c3e950ba86fef680ee75bed58b2e56b"),
        (true, "abd05be09a808b26b6424ec33399e8b743f6ef9f1c7e94eadb5fc8ee0781497d"),
    ] {
        let encoding = emit_native_completion_legacy_table_effect(&effect, events).unwrap();
        assert_eq!(musicalqlang::table_resource::sha256(&encoding.object), expected);
        let facts = table_audit::audit_public_completion_table_object(&plan, &layout, events, &encoding.object).unwrap();
        assert_eq!(facts.resources.iter().map(|table| table.word_count).collect::<Vec<_>>(), [4, 3]);
        assert_eq!(facts.sites.len(), if events { 4 } else { 2 });
        assert_eq!(facts.events.is_some(), events);
        require_reason(
            emit_native_completion_legacy_table_effect(&plain, events).err().as_deref(),
            &["immutable tables"],
        );
        require_reason(
            emit_native_completion_legacy_table_effect(&no_observation, events).err().as_deref(),
            &["completion declaration"],
        );
    }
}

#[test]
fn c531_legacy_descriptor_queries_refuse_extended_completion() {
    use musicalqcompiler::{completion::EMISSION_UNSUPPORTED, module};

    let source = include_str!("../docs/development/C530/fixtures/table_effect.aud");
    let newer = source.replace("x + cell + held", "abs(x + cell + held)");
    for (version, program) in [(8, compiled(source)), (9, compiled(&newer))] {
        let plan = Plan::lower(&program).unwrap();
        assert_eq!(module::identity_version(&plan), version);
        let descriptor = module::descriptor(&plan).unwrap();
        let initial = vec![0x90, 0x90, 0xc3];
        let mut code = initial.clone();
        assert_eq!(module::llvm_query(&descriptor).unwrap_err(), EMISSION_UNSUPPORTED);
        assert_eq!(module::append_native_query(&mut code, &descriptor).unwrap_err(), EMISSION_UNSUPPORTED);
        assert_eq!(code, initial);

        let mut bad = descriptor.clone();
        let trailer = bad.len() - 24;
        bad[trailer] = 0;
        assert_eq!(module::llvm_query(&bad).unwrap_err(), "invalid extended module descriptor extent");
        assert!(module::append_native_query(&mut code, &descriptor[..descriptor.len() - 1]).is_err());
        assert_eq!(code, initial);
    }

    let planar = r#"
table steps: f32[3] = [0.25, 0.5, -0.125];
processor Both {
    input a: sample;
    input b: sample;
    output first: sample;
    output second: sample;
    state n: i32 = 0;
    delay memory: sample[3];
    process {
        first = a + table_read_wrap(steps, n) + tap(memory, 1);
        second = b;
        n <- n + 1;
        memory <- a;
    }
}
"#;
    let typed = planar.replace("second = b;", "second = abs(b);");
    for (version, source) in [(8, planar), (9, typed.as_str())] {
        let plan = public::lower(&compiled(source)).unwrap();
        assert_eq!(module::identity_version(&plan), version);
        assert!(plan.channels.is_some());
        assert_eq!((plan.delays.len(), plan.tables.len()), (1, 1));
        let descriptor = module::descriptor(&plan).unwrap();
        assert!(module::llvm_query(&descriptor).unwrap().contains("@mq_query_v1"));
        let mut bytes = Vec::new();
        let offset = module::append_native_query(&mut bytes, &descriptor).unwrap() as usize;
        assert_eq!(&bytes[offset+8..], descriptor.as_slice());
    }
}

#[test]
fn c075_ordinary_api_matches_trusted_assembler_and_is_deterministic(){
    let parent=directory("c075-ordinary");
    for (label,source,frame,state_bytes,param_offset,report_offset,fingerprint) in [
        ("incoming",INCOMING,120usize,44u32,20u32,28u32,12_439_219u32),
        ("computed",COMPUTED,120,44,20,28,12_575_451),
        ("latched",LATCHED,136,48,24,32,13_207_594),
        ("dyadic",DYADIC,152,48,24,32,13_551_907)]{
        let program=compiled(source);
        // The caller passes only Program; Plan/Layout below are diagnostics,
        // never arguments to either new public facade.
        let first=emit_native_completion_legacy(&program).unwrap();
        let second=emit_native_completion_legacy(&program).unwrap();
        let dir=parent.join(label);fs::create_dir(&dir).unwrap();save(dir.join("source.aud"),source);
        save_encoding(&dir,"wrapper",&first);save_encoding(&dir,"determinism",&second);
        let plan=Plan::lower(&program).unwrap();let layout=Layout::new(&program,&plan).unwrap();
        save(dir.join("plan.txt"),plan.dump());save(dir.join("descriptor.bin"),musicalqcompiler::module::descriptor(&plan).unwrap());
        save(dir.join("layout.json"),format!("{{\"state_bytes\":{},\"parameter_offset\":{},\"report_offset\":{},\"fingerprint\":{},\"frame_bytes\":{}}}\n",
            layout.state_bytes,layout.parameter_offset,layout.completion_offset(&plan).unwrap(),layout.fingerprint,layout.frame_bytes));
        let assembly=tool(&dir,"assemble","clang",&["--target=x86_64-pc-windows-msvc".into(),"-march=x86-64".into(),
            "-mno-incremental-linker-compatible".into(),"-x".into(),"assembler".into(),"-c".into(),
            dir.join("wrapper.s").display().to_string(),"-o".into(),dir.join("trusted.obj").display().to_string()]);
        let disassembly=tool(&dir,"disassembly","llvm-objdump",&["-d".into(),"--x86-asm-syntax=intel".into(),dir.join("wrapper.obj").display().to_string()]);
        let unwind=tool(&dir,"unwind-symbols","llvm-readobj",&["--file-headers".into(),"--sections".into(),"--symbols".into(),"--relocations".into(),"--unwind".into(),dir.join("wrapper.obj").display().to_string()]);
        // Every original/repeated complete file and every raw tool result is
        // durable before the representation/determinism assertions below.
        for result in [&assembly,&disassembly,&unwind]{assert!(result.status.success(),"retained LLVM failure: {}",String::from_utf8_lossy(&result.stderr));}
        assert_eq!(first.bytes,second.bytes);assert_eq!(first.object,second.object);assert_eq!(first.assembly,second.assembly);
        assert_eq!(metadata(&first),metadata(&second));assert_eq!(first.stack_bytes,second.stack_bytes);
        assert_eq!((layout.state_bytes,layout.parameter_offset,layout.completion_offset(&plan),layout.fingerprint,layout.frame_bytes),
            (state_bytes,param_offset,Some(report_offset),fingerprint,frame));
        assert_eq!(first.stack_bytes,frame);assert!(frame<4096&&frame%16==8);
        assert_eq!(first.functions.iter().map(|f|f.name).collect::<Vec<_>>(),EXPORTS);
        let mut end=0u32;
        for f in &first.functions{
            assert_eq!(f.start,end);assert!(f.end>f.start);end=f.end;
            if f.name!="aud_process"{assert_eq!((f.prolog_bytes,f.stack_bytes,f.epilog_start),(0,0,None));}
        }
        assert_eq!(end as usize,first.bytes.len());let process=function(&first,"aud_process");
        assert_eq!(process.end,function(&first,"aud_completion_info_v1").start);
        let (prolog,epilog,xdata):(Vec<u8>,Vec<u8>,[u8;8])=if frame==120{
            (vec![0x48,0x83,0xec,120],vec![0x48,0x83,0xc4,120,0xc3],[1,4,1,0,4,226,0,0])
        }else{
            let mut p=vec![0x48,0x81,0xec];p.extend_from_slice(&(frame as u32).to_le_bytes());
            let mut e=vec![0x48,0x81,0xc4];e.extend_from_slice(&(frame as u32).to_le_bytes());e.push(0xc3);
            (p,e,[1,7,2,0,7,1,(frame/8)as u8,0])
        };
        let code=&first.bytes[process.start as usize..process.end as usize];
        assert!(code.starts_with(&prolog)&&code.ends_with(&epilog));assert_eq!(process.prolog_bytes as usize,prolog.len());
        assert_eq!(process.stack_bytes,frame);assert_eq!(process.epilog_start.unwrap()as usize+epilog.len(),process.end as usize);
        let own=Coff::parse(&first.object);let trusted_bytes=fs::read(dir.join("trusted.obj")).unwrap();let trusted=Coff::parse(&trusted_bytes);
        assert_eq!(own.sections.iter().map(|s|s.name.as_str()).collect::<Vec<_>>(),[".text",".pdata",".xdata"]);
        assert_eq!(trusted.sections.iter().map(|s|s.name.as_str()).collect::<Vec<_>>(),[".text",".data",".bss",".xdata",".pdata"]);
        for name in [".data",".bss"]{assert!(trusted.section(name).data.is_empty()&&trusted.section(name).relocations.is_empty());}
        for coff in [&own,&trusted]{
            assert_eq!(coff.section(".text").data,first.bytes);assert!(coff.section(".text").relocations.is_empty());
            assert_eq!(coff.section(".xdata").data,&xdata);assert!(coff.section(".xdata").relocations.is_empty());
            assert_eq!(coff.pdata(),[(0,".text".into(),process.start,3),(4,".text".into(),process.end,3),(8,".xdata".into(),0,3)]);
        }
        assert_eq!(own.section(".text").characteristics,0x6050_0020);
        for name in [".pdata",".xdata"]{assert_eq!(own.section(name).characteristics,0x4030_0040);}
        own.globals(&first,false);trusted.globals(&first,true);
        let listing=String::from_utf8(disassembly.stdout).unwrap();
        assert!(!listing.lines().any(|line|line.split_whitespace().any(|w|matches!(w,"call"|"callq"))));
        assert_eq!(listing.matches("stmxcsr").count(),1);assert_eq!(listing.matches("ldmxcsr").count(),2);
        save(dir.join("scope.json"),format!("{{\"public_api_only\":true,\"exports\":8,\"ordinary_frame\":{frame},\"pdata_rows\":1,\"pdata_relocation_meanings\":3,\"xdata_bytes\":8,\"complete_determinism\":true,\"trusted_text_equal\":true,\"linked\":false,\"generated_native_executions\":0}}\n"));
    }
}

#[test]
fn c075_facades_preserve_twenty_one_complete_files(){
    let parent=directory("c075-compatibility");let mut comparisons=Vec::new();let mut equality=Vec::new();
    for (name,source,variable,stem,some,events) in [
        ("none-ordinary",NONE,"C075_NONE_ORDINARY_ROOT","original",false,false),
        ("none-events",NONE,"C075_NONE_EVENTS_ROOT","original",false,true),
        ("dyadic-ordinary",DYADIC,"C075_DYADIC_ORDINARY_ROOT","wrapper",true,false),
        ("latched-events",LATCHED,"C075_LATCHED_EVENTS_ROOT","wrapper",true,true),
        ("event-dyadic",EVENT_DYADIC,"C075_EVENT_DYADIC_ROOT","wrapper",true,true),
        ("incoming-events",INCOMING,"C075_INCOMING_EVENTS_ROOT","wrapper",true,true),
        ("computed-events",COMPUTED,"C075_COMPUTED_EVENTS_ROOT","wrapper",true,true)]{
        let program=compiled(source);
        let encoded=if some{
            if events{emit_native_completion_legacy_events(&program)}else{emit_native_completion_legacy(&program)}
        }else{
            let plan=Plan::lower(&program).unwrap();let layout=Layout::new(&program,&plan).unwrap();
            if events{native_public::encode_with_events(&plan,&layout)}else{native_public::encode(&plan,&layout)}
        }.unwrap();
        let dir=parent.join(name);fs::create_dir(&dir).unwrap();save(dir.join("source.aud"),source);
        save_encoding(&dir,stem,&encoded);let baseline=required_path(variable);assert!(baseline.is_dir());
        for (extension,data) in [("bin",encoded.bytes.as_slice()),("obj",encoded.object.as_slice()),("s",encoded.assembly.as_bytes())]{
            let old=baseline.join(format!("{stem}.{extension}"));let previous=fs::read(&old).unwrap();let equal=data==previous;
            comparisons.push(format!("{{\"route\":{},\"file\":{},\"baseline\":{},\"bytes\":{},\"baseline_bytes\":{},\"whole_file_equal\":{}}}",
                json(name),json(&format!("{stem}.{extension}")),json(&old.display().to_string()),data.len(),previous.len(),equal));
            equality.push(equal);
        }
    }
    save(parent.join("comparisons.json"),format!("[{}]\n",comparisons.join(",")));
    assert_eq!(comparisons.len(),21);assert!(equality.into_iter().all(|same|same),"retained complete-file comparison failed");
    save(parent.join("scope.json"),b"{\"routes\":7,\"complete_emitted_files_equal\":21,\"none_routes_unchanged\":2,\"some_routes_use_program_only_facades\":5,\"linked\":false,\"generated_native_executions\":0}\n");
}

#[test]
fn c337_computed_native_objects_match_replayed_images() {
    let program = compiled(COMPUTED);
    let plan = Plan::lower(&program).unwrap();
    let layout = Layout::new(&program, &plan).unwrap();
    assert_eq!((layout.state_bytes, layout.fingerprint), (44, 12_575_451));
    let output = directory("c337-computed-native");
    save(output.join("computed.aud"), COMPUTED);
    let modes: [(&str, &str, Emit); 2] = [
        ("ordinary", "C337_COMPUTED_ORDINARY", emit_native_completion_legacy),
        ("events", "C337_COMPUTED_EVENTS", emit_native_completion_legacy_events),
    ];
    let mut outcomes = Vec::new();
    for (role, authority, emit) in modes {
        let generated = emit(&program).unwrap();
        save_encoding(&output, role, &generated);
        let retained = fs::read(required_path(authority)).unwrap();
        let digest = musicalqlang::table_resource::sha256(&generated.object);
        let matches = generated.object == retained;
        println!("C337 {role} {} {digest} exact={matches}", generated.object.len());
        outcomes.push(matches);
    }
    assert_eq!(outcomes, [true, true], "retained payloads identify the differing COFF family");
}

#[test]
fn c351_incoming_native_objects_match_admitted_images() {
    let program = compiled(INCOMING);
    let plan = Plan::lower(&program).unwrap();
    let layout = Layout::new(&program, &plan).unwrap();
    layout.verify_program(&program, &plan).unwrap();
    assert_eq!(
        (layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan), layout.fingerprint),
        (44, 20, Some(28), 12_439_219),
    );
    let output = directory("c351-incoming-native");
    save(output.join("incoming.aud"), INCOMING);
    let modes: [(&str, &str, Emit); 2] = [
        ("ordinary", "C351_INCOMING_ORDINARY", emit_native_completion_legacy),
        ("events", "C351_INCOMING_EVENTS", emit_native_completion_legacy_events),
    ];
    let mut equal = Vec::new();
    for (role, authority, emit) in modes {
        let generated = emit(&program).unwrap();
        save_encoding(&output, role, &generated);
        let historical = fs::read(required_path(authority)).unwrap();
        let same = generated.object == historical;
        println!("C351 {role} {} {} exact={same}", generated.object.len(),
            musicalqlang::table_resource::sha256(&generated.object));
        equal.push(same);
    }
    assert_eq!(equal, [true, true], "both complete Native COFFs must match");
}

#[test]
fn c353_canonical_latched_native_matches_admitted_images() {
    let program = compiled(LATCHED);
    let plan = Plan::lower(&program).unwrap();
    let layout = Layout::new(&program, &plan).unwrap();
    layout.verify_program(&program, &plan).unwrap();
    assert_eq!(
        (layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan), layout.fingerprint),
        (48, 24, Some(32), 13_207_594),
    );

    let output = directory("c353-latched-native");
    save(output.join("latched.aud"), LATCHED);
    let modes: [(&str, &str, Emit); 2] = [
        ("ordinary", "C353_LATCHED_ORDINARY", emit_native_completion_legacy),
        ("events", "C353_LATCHED_EVENTS", emit_native_completion_legacy_events),
    ];
    let mut matches = [false; 2];
    for (comparison, (role, authority, emit)) in matches.iter_mut().zip(modes) {
        let generated = emit(&program).unwrap();
        save_encoding(&output, role, &generated);
        *comparison = generated.object == fs::read(required_path(authority)).unwrap();
    }
    assert_eq!(matches, [true, true], "complete ordinary and event COFFs");
}

#[test]
fn c339_latched_release_legacy_emission_is_reproducible() {
    use musicalqcompiler::{emit_llvm_completion_legacy, emit_llvm_completion_legacy_events};

    const SOURCE: &str = include_str!("../docs/development/C338/latched_release.aud");
    let program = compiled(SOURCE);
    let plan = Plan::lower(&program).unwrap();
    let layout = Layout::new(&program, &plan).unwrap();
    layout.verify_program(&program, &plan).unwrap();
    let report_offset = layout.completion_offset(&plan).unwrap();
    assert_eq!((layout.state_bytes, layout.parameter_offset, report_offset), (56, 28, 40));

    let output = directory("c339-latched-release-legacy");
    save(output.join("latched_release.aud"), SOURCE);
    save(output.join("program.txt"), program.dump());
    save(output.join("layout.json"), format!(
        "{{\"state_bytes\":{},\"parameter_offset\":{},\"completion_offset\":{},\"fingerprint\":{}}}\n",
        layout.state_bytes, layout.parameter_offset, report_offset, layout.fingerprint,
    ));

    let native_modes: [(&str, Emit); 2] = [
        ("ordinary", emit_native_completion_legacy),
        ("events", emit_native_completion_legacy_events),
    ];
    for (role, emit) in native_modes {
        let encoded = emit(&program).unwrap();
        save_encoding(&output, &format!("native-{role}"), &encoded);
        let repeated = emit(&program).unwrap();
        save_encoding(&output, &format!("native-{role}-repeat"), &repeated);
        assert_eq!(encoded.object, repeated.object, "{role} Native object");
        assert_eq!(encoded.bytes, repeated.bytes, "{role} Native machine bytes");
        assert_eq!(encoded.assembly, repeated.assembly, "{role} Native listing");
        let mut names = EXPORTS.to_vec();
        if role == "events" {
            names.extend(["aud_query_events", "aud_process_events"]);
        }
        let functions: Vec<_> = encoded.functions.iter().map(|function| function.name).collect();
        assert_eq!(functions.len(), names.len());
        assert_eq!(functions.into_iter().collect::<BTreeSet<_>>(), names.into_iter().collect());
    }

    type EmitIr = fn(&Program) -> musicalqcompiler::Result<String>;
    let llvm_modes: [(&str, EmitIr); 2] = [
        ("ordinary", emit_llvm_completion_legacy),
        ("events", emit_llvm_completion_legacy_events),
    ];
    for (role, emit) in llvm_modes {
        let first = emit(&program).unwrap();
        save(output.join(format!("llvm-{role}.ll")), &first);
        let repeated = emit(&program).unwrap();
        save(output.join(format!("llvm-{role}-repeat.ll")), &repeated);
        assert_eq!(first, repeated, "{role} LLVM IR");
    }
}


#[test]
fn c543_llvm_ring_completion_reproduces_admitted_ir() {
    use musicalqcompiler::{emit_llvm_completion_ring_delay_effect, module::descriptor, public::Storage};
    use musicalqlang::table_resource::sha256;

    const SOURCE: &str = include_str!("../docs/development/C543/ring-effect.aud");
    let program = compiled(SOURCE);
    let (plan, layout) = Layout::for_ring_delay_completion(&program).unwrap();
    assert_eq!(layout.storage, Storage::Ssa);
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan), layout.fingerprint),
               (100, 24, Some(84), 0x0017c23e));
    layout.verify_program(&program, &plan).unwrap();
    assert!(Plan::lower(&program).unwrap_err().contains("delay"));
    let changed = compiled(&SOURCE.replace("tap(history, distance)", "tap(history, distance + 0.5)"));
    let (changed_plan, changed_layout) = Layout::for_ring_delay_completion(&changed).unwrap();
    assert_eq!(changed_layout.fingerprint, layout.fingerprint);
    assert!(layout.verify_program(&changed, &plan).unwrap_err().contains("certificate differs"));
    assert!(layout.verify_program(&program, &changed_plan).unwrap_err().contains("certificate"));

    assert_eq!(sha256(&descriptor(&plan).unwrap()), "8d891c7fef8a1d2def93bb2757d8f1a07a631330f222ec6754da90fb0a7ca4e0");
    for (events, expected) in [
        (false, "a12ba94d87a1ccc4b4b7d7506535051404a4e87d98234f10c7d685801e257b8e"),
        (true, "cda5b4c8b163aa7860bd6d3b5e623ec149ee07ec3144b8f56b43bdd9d41427e3"),
    ] {
        let ir = emit_llvm_completion_ring_delay_effect(&program, events).unwrap();
        assert_eq!(sha256(ir.as_bytes()), expected);
    }
}


#[test]
fn c546_native_ring_completion_reproduces_admitted_objects() {
    use musicalqcompiler::{emit_native_completion_ring_delay_effect, module::descriptor, native_public, public::Storage};
    use musicalqlang::table_resource::sha256;

    const SOURCE: &str = include_str!("../docs/development/C543/ring-effect.aud");
    let program = compiled(SOURCE);
    let (plan, layout) = Layout::for_native_ring_delay_completion(&program).unwrap();
    let (llvm_plan, llvm_layout) = Layout::for_ring_delay_completion(&program).unwrap();
    assert_eq!(layout.storage, Storage::Legacy);
    assert_eq!(descriptor(&plan).unwrap(), descriptor(&llvm_plan).unwrap());
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan), layout.fingerprint),
               (100, 24, Some(84), llvm_layout.fingerprint));
    layout.verify_program(&program, &plan).unwrap();
    assert!(native_public::encode(&plan, &layout).is_err());
    assert!(native_public::encode_with_events(&plan, &layout).is_err());
    let changed = compiled(&SOURCE.replace("tap(history, distance)", "tap(history, distance + 0.5)"));
    let (_, other) = Layout::for_native_ring_delay_completion(&changed).unwrap();
    assert_eq!(layout.fingerprint, other.fingerprint);
    assert!(layout.verify_program(&changed, &plan).unwrap_err().contains("certificate differs"));

    let long = compiled(&SOURCE.replace("history: f32[7]", "history: f32[96000]"));
    let (long_plan, long_layout) = Layout::for_native_ring_delay_completion(&long).unwrap();
    assert_eq!((long_layout.state_bytes, long_layout.completion_offset(&long_plan)), (384_072, Some(384_056)));
    for (events, stack, coff, text, assembly) in [
        (false, 168, "ba6289c358f3e11a2f5ac6d19aff11555b72bdb24539f58e81c40b43758363c8",
         "e103a0fcffccc2f26553b77f5a7ae7dc12b1d927f090247de632c6ef143cc7c6",
         "45c710962831f84649392a1e29c749f884272d94db0c6fd962fd0d810b8ca826"),
        (true, 200, "902ae38b00f58ad4598ef5a283401af163f87a546370f868af9a9933e465c999",
         "f1687b0785d18e04daf5ed1d4855e0e98e73421d34dc1df090a0ad76afda9145",
         "96c8f0725845f28e49b850887691f663e755a61466d351c3c1ffb3821ed79caf"),
    ] {
        let actual = emit_native_completion_ring_delay_effect(&program, events).unwrap();
        assert_eq!(actual.stack_bytes, stack);
        assert_eq!(sha256(&actual.object), coff);
        assert_eq!(sha256(&actual.bytes), text);
        assert_eq!(sha256(actual.assembly.as_bytes()), assembly);
        assert_eq!(emit_native_completion_ring_delay_effect(&long, events).unwrap().stack_bytes, stack);
    }
}


#[test]
fn c552_llvm_planar_completion_reproduces_admitted_ir() {
    use musicalqcompiler::{emit_llvm_planar_completion, module::descriptor, public::Storage};
    use musicalqlang::table_resource::sha256;

    const SOURCE: &str = include_str!("../docs/development/C552/sidechain-ring.aud");
    let program = compiled(SOURCE);
    let (plan, layout) = Layout::for_planar_completion(&program).unwrap();
    assert_eq!(layout.storage, Storage::Ssa);
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan)),
               (100, 24, Some(84)));
    layout.verify_program(&program, &plan).unwrap();
    assert_eq!(sha256(&descriptor(&plan).unwrap()),
               "7f10a88441311e188944546b88e457526682f634a6c32fb29eba5f43bf02f6eb");
    for (events, expected) in [
        (false, "7d586b506c414d468532cff10343c3396adf74d45c1d85b6cd72c55c6b1115d6"),
        (true, "885cd3cc6c417df0a6b926e9412d3dc21008227212147a19b87686532e1ac6f9"),
    ] {
        let ir = emit_llvm_planar_completion(&program, events).unwrap();
        assert_eq!(sha256(ir.as_bytes()), expected);
    }
    assert!(public::emit_llvm(&plan, &layout).is_err());
    assert!(public::emit_llvm_with_events(&plan, &layout).is_err());
    let changed = compiled(&SOURCE.replace("tap(history, distance)", "tap(history, distance + 0.5)"));
    let (other_plan, other_layout) = Layout::for_planar_completion(&changed).unwrap();
    assert_eq!(layout.fingerprint, other_layout.fingerprint);
    assert!(layout.verify_program(&changed, &plan).unwrap_err().contains("certificate differs"));
    assert!(layout.verify_program(&program, &other_plan).is_err());
}


#[test]
fn c557_native_planar_completion_reproduces_admitted_objects() {
    use musicalqcompiler::{emit_native_planar_completion, module::descriptor};
    use musicalqlang::table_resource::sha256;

    const SOURCE: &str = include_str!("../docs/development/C552/sidechain-ring.aud");
    let program = compiled(SOURCE);
    let (plan, layout) = Layout::for_native_planar_completion(&program).unwrap();
    let (llvm_plan, llvm_layout) = Layout::for_planar_completion(&program).unwrap();
    assert_eq!(layout.storage, Storage::Legacy);
    assert_eq!(descriptor(&plan).unwrap(), descriptor(&llvm_plan).unwrap());
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan), layout.fingerprint),
               (100, 24, Some(84), llvm_layout.fingerprint));
    layout.verify_program(&program, &plan).unwrap();
    assert!(native_public::encode(&plan, &layout).is_err());
    assert!(native_public::encode_with_events(&plan, &layout).is_err());
    let changed = compiled(&SOURCE.replace("tap(history, distance)", "tap(history, distance + 0.5)"));
    let (_, other) = Layout::for_native_planar_completion(&changed).unwrap();
    assert_eq!(layout.fingerprint, other.fingerprint);
    assert!(layout.verify_program(&changed, &plan).unwrap_err().contains("certificate differs"));
    for (events, stack, coff, text, asm) in [
        (false, 264, "9a0154ac57ce22f7ef49d5209965e255562a6f81ef5cf3ccde1643d6bdf3bf94",
         "5b9ef3114266373cf7eac167d3d5ce2bccf4835b62faa54c5d829641d4f59a7a",
         "88b4539b28da989599d1c12ca8bd4c966f85b344df3c2a6e92dacf8ca53cd3cb"),
        (true, 296, "41131ce9a6483bc2bddd6fb7638895102773469b403486f33169ea3e08d3440e",
         "ef626e91a8b3adfe21ad9d7cbcdbbfc6ca94417b1485bb564da4e1a145cff63f",
         "43fd92da39040d639a63396ef73087456a1b7fe5b19ffe4ad6c6bc52abff251e"),
    ] {
        let emitted = emit_native_planar_completion(&program, events).unwrap();
        assert_eq!(emitted.stack_bytes, stack);
        assert_eq!(sha256(&emitted.object), coff);
        assert_eq!(sha256(&emitted.bytes), text);
        assert_eq!(sha256(emitted.assembly.as_bytes()), asm);
    }
}


#[test]
fn c563_llvm_planar_table_completion_reproduces_replayed_ir() {
    use musicalqcompiler::{emit_llvm_planar_completion, emit_llvm_planar_table_completion, module::descriptor};
    use musicalqlang::table_resource::sha256;

    const SOURCE: &str = include_str!("../docs/development/C563/sidechain-table.aud");
    let program = compiled(SOURCE);
    let (plan, layout) = Layout::for_planar_table_completion(&program).unwrap();
    assert_eq!(layout.storage, Storage::Ssa);
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan)),
               (56, 28, Some(40)));
    layout.verify_program(&program, &plan).unwrap();
    assert_eq!(sha256(&descriptor(&plan).unwrap()),
               "a29ccd9055c755a3dc27407092276bc6dd2fe0a426d4be9be9cc3a267fcf76ec");
    assert!(public::lower(&program).is_err());
    assert!(public::emit_llvm(&plan, &layout).is_err());
    assert!(public::emit_llvm_with_events(&plan, &layout).is_err());
    let changed = compiled(&SOURCE.replace("0.25, -0.5]", "0.25, -0.375]"));
    let (_, other) = Layout::for_planar_table_completion(&changed).unwrap();
    assert_eq!(layout.fingerprint, other.fingerprint);
    assert!(layout.verify_program(&changed, &plan).unwrap_err().contains("certificate differs"));
    for (events, expected) in [
        (false, "34d86acb455af1942b9523b910844f7285915f0e4f0b1033314bed87b277c0de"),
        (true, "5996dc7af66b984fce620f66231001c1f6aeb400a218dd728b02cc9c0d4b8eda"),
    ] {
        assert!(emit_llvm_planar_completion(&program, events).is_err());
        assert_eq!(sha256(emit_llvm_planar_table_completion(&program, events).unwrap().as_bytes()), expected);
    }
}

#[test]
fn c564_native_planar_table_completion_decodes_both_wrappers() {
    use musicalqcompiler::{emit_native_planar_completion, emit_native_planar_table_completion, table_audit};

    const SOURCE: &str = include_str!("../docs/development/C563/sidechain-table.aud");
    let program = compiled(SOURCE);
    let (plan, layout) = Layout::for_native_planar_table_completion(&program).unwrap();
    let (_, llvm) = Layout::for_planar_table_completion(&program).unwrap();
    assert_eq!(layout.storage, Storage::Legacy);
    assert_eq!(layout.fingerprint, llvm.fingerprint);
    assert_eq!(layout.completion_offset(&plan), Some(40));
    layout.verify_program(&program, &plan).unwrap();

    let changed = compiled(&SOURCE.replace("0.25, -0.5]", "0.25, -0.375]"));
    let (other_plan, other_layout) = Layout::for_native_planar_table_completion(&changed).unwrap();
    assert_eq!(layout.fingerprint, other_layout.fingerprint);
    assert!(layout.verify_program(&changed, &plan).is_err());
    assert!(public::lower(&program).is_err());

    for events in [false, true] {
        assert!(emit_native_planar_completion(&program, events).is_err());
        let encoding = emit_native_planar_table_completion(&program, events).unwrap();
        assert!(encoding.stack_bytes < 4096);
        let facts = table_audit::audit_public_planar_completion_table_object(&plan, &layout, events, &encoding.object).unwrap();
        assert_eq!(facts.resources.iter().map(|resource| resource.word_count).collect::<Vec<_>>(), [4, 3]);
        assert_eq!(facts.events.is_some(), events);
        assert!(table_audit::audit_public_planar_completion_table_object(&plan, &llvm, events, &encoding.object).is_err());
        assert!(table_audit::audit_public_planar_completion_table_object(&other_plan, &other_layout, events, &encoding.object).is_err());
        assert!(table_audit::audit_public_planar_completion_table_object(&plan, &layout, !events, &encoding.object).is_err());

        let mut write_report = vec![0xd1, 0xe0, 0x83, 0xc8, 1, 0x89, 0x81];
        write_report.extend_from_slice(&layout.report_offset(&plan).unwrap().to_le_bytes());
        let text = facts.text_file_offset as usize;
        let frame_bodies = std::iter::once((facts.body_start, facts.body_end))
            .chain(facts.events.iter().map(|event| (event.body_start, event.body_end)));
        for (start, end) in frame_bodies {
            let start = text + start as usize;
            let end = text + end as usize;
            let report = encoding.object[start..end].windows(write_report.len())
                .position(|window| window == write_report).expect("completion flags store");
            let mut wrong = encoding.object.clone();
            wrong[start + report + 7] ^= 4;
            assert!(table_audit::audit_public_planar_completion_table_object(&plan, &layout, events, &wrong).is_err());
        }
    }
}


#[test]
fn c572_llvm_planar_table_ring_reproduces_admitted_ir() {
    use musicalqcompiler::{emit_llvm_planar_table_ring_completion, emit_native_planar_table_completion};
    use musicalqlang::table_resource::sha256;

    let program = compiled(include_str!("../docs/development/C572/sidechain-table-ring.aud"));
    let (plan, layout) = Layout::for_planar_table_ring_completion(&program).unwrap();
    assert_eq!(layout.storage, Storage::Ssa);
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan)),
               (116, 32, Some(100)));
    layout.verify_program(&program, &plan).unwrap();
    assert!(public::lower(&program).is_err());
    assert!(public::emit_llvm(&plan, &layout).is_err() && public::emit_llvm_with_events(&plan, &layout).is_err());
    for (events, expected) in [
        (false, "09aa957378025f7e653de9828fc3b3a5bbd0225d2b2b4ec621b7db7924f7dc44"),
        (true, "371e32fd5e6fc027c78edd6db3b9fe7442da319a139503d9bd4f204940582374"),
    ] {
        assert!(emit_native_planar_table_completion(&program, events).is_err());
        assert_eq!(sha256(emit_llvm_planar_table_ring_completion(&program, events).unwrap().as_bytes()), expected);
    }
}

fn planar_span_sources() -> (&'static str, String) {
    use std::fmt::Write;

    let sidechain = include_str!("../docs/development/C572/sidechain-table-ring.aud");
    let mut inputs = String::new();
    let mut outputs = String::new();
    let mut stores = String::new();
    for port in 3..8 { writeln!(inputs, "    input x{port}: sample;").unwrap(); }
    for port in 2..8 {
        writeln!(outputs, "    output y{port}: sample;").unwrap();
        writeln!(stores, "        y{port} = ((mixed + composed) + held) + {:.2};", f64::from(port) * 0.25).unwrap();
    }
    let companion = sidechain.replace("    output y0:", &format!("{inputs}    output y0:"))
        .replace("    state cursor:", &format!("{outputs}    state cursor:"))
        .replace("        history <-", &format!("{stores}        history <-"))
        .replace("x0 + x1 + x2;", "x0 + x1 + x2 + x3 + x4 + x5 + x6 + x7;");
    (sidechain, companion)
}

#[test]
fn c658_planar_span_cycles_reproduce_the_admitted_ir_and_refuse_ineligible_phases() {
    use musicalqcompiler::{emit_llvm_planar_table_ring_completion as default,
        emit_llvm_planar_table_ring_completion_with_span_cycle as with_cycle};
    use musicalqlang::table_resource::sha256;

    let (sidechain, companion) = planar_span_sources();
    let shapes = [
        (sidechain, [
            ["09aa957378025f7e653de9828fc3b3a5bbd0225d2b2b4ec621b7db7924f7dc44", "10b11a832961265351779afa904eb8a9b14928a1a4a22c044e2de25eecabb13b"],
            ["371e32fd5e6fc027c78edd6db3b9fe7442da319a139503d9bd4f204940582374", "702e35d4c35c5ea284aac34d81e67c9cc43684eeddee9139a9c4bc9c0e04f635"],
        ]),
        (&companion, [
            ["adfb715c618364ec9ff05247439ad73d0cd00d62683f81e03b91fe03bf22fc1f", "14c189a3fa86bb29a13a3a0b01e356eedc6fbef8dd3ceca04299891986060e1e"],
            ["f19c088dd47b4a474991b39b1dd3e9f2b7bb9e2bf9941062e6b828ea63584fe3", "d9a5bbf1260bc71e14c13127b6310cc6b2e18e5397dd515ea306dfda0c807299"],
        ]),
    ];
    for (source, pairs) in shapes {
        let program = compiled(source);
        for (events, [original, candidate]) in [false, true].into_iter().zip(pairs) {
            assert_eq!(sha256(default(&program, events).unwrap().as_bytes()), original);
            assert_eq!(sha256(with_cycle(&program, events).unwrap().as_bytes()), candidate);
        }
    }

    let phase = "table_cycle(Tail, phase)";
    let alternate = compiled(&sidechain.replace(phase, "table_cycle(Tail, on_id)"));
    for events in [false, true] {
        let ir = with_cycle(&alternate, events).unwrap();
        let (setup, _) = ir.split_once("\nloop:\n").unwrap();
        assert!(setup.contains("%cycle_param_addr = getelementptr i8, ptr %parameters, i64 4\n"));
        assert!(setup.contains("phase_raw = bitcast float %cycle_param to i32"));
        for replacement in ["table_read(Tail, cursor)", "table_cycle(Tail, phase + 0.125)",
                            "table_cycle(Tail, phase) + table_cycle(Tail, on_id)"] {
            let ineligible = compiled(&sidechain.replace(phase, replacement));
            default(&ineligible, events).unwrap();
            assert_eq!(with_cycle(&ineligible, events).unwrap_err(),
                       "span cycle preparation requires one table cycle with a direct parameter phase");
        }
    }
}

#[test]
fn c667_planar_span_preparation_reproduces_the_admitted_schedule() {
    use musicalqcompiler::{
        emit_llvm_planar_table_ring_completion_with_span_cycle as with_cycle,
        emit_llvm_planar_table_ring_completion_with_span_preparation as prepare,
    };
    use musicalqlang::table_resource::sha256;

    let (sidechain, companion) = planar_span_sources();
    let shapes = [
        (sidechain, [
            "2aa181bb6ffd92b264b2304cfba7f2647980b610f768793f39fc81f6291d59ec",
            "6c7a84bff456a4e6e3ad77a7b7284930c3bb5e70b119fd85735384b49689e9f9",
        ]),
        (companion.as_str(), [
            "0f41c1da871bd4f309bd517501852104bfd559827bdeeb566b8895447c51aab5",
            "57a39d570c161c2f30e22693547299c7427454ebe5b8c64cd4883ba9f4a433b8",
        ]),
    ];
    for (source, expected) in shapes {
        let program = compiled(source);
        for (events, expected) in [false, true].into_iter().zip(expected) {
            let ir = prepare(&program, events).unwrap();
            assert_eq!(sha256(ir.as_bytes()), expected);
        }
    }

    let direct = "tap(history, distance)";
    let alternate = compiled(&sidechain.replace(direct, "tap(history, on_id)"));
    let missing_cycle = compiled(&sidechain.replace("table_cycle(Tail, phase)", "table_read(Tail, cursor)"));
    for events in [false, true] {
        let ir = prepare(&alternate, events).unwrap();
        let (setup, tail) = ir.split_once("\nloop:\n").unwrap();
        let (sample, restore) = tail.split_once("\nrestore:\n").unwrap();
        assert!(setup.contains("%span_distance_addr = getelementptr i8, ptr %parameters, i64 4\n"));
        assert!(setup.contains("fcmp.f32(float %span_distance"));
        assert!(!sample.contains("%completion_ptr0 ="));
        assert!(restore.starts_with("  %completion_bit ="));
        assert_eq!(prepare(&missing_cycle, events).unwrap_err(),
                   "span cycle preparation requires one table cycle with a direct parameter phase");
        for replacement in ["tap(history, 4)", "tap(history, distance + 0.25)",
                            "tap(history, distance) + tap(history, on_id)"] {
            let ineligible = compiled(&sidechain.replace(direct, replacement));
            with_cycle(&ineligible, events).unwrap();
            assert_eq!(prepare(&ineligible, events).unwrap_err(),
                       "span preparation requires one ring tap with a direct parameter distance");
        }
    }
}


#[test]
fn c576_native_planar_table_ring_reproduces_admitted_objects() {
    use musicalqcompiler::{emit_native_planar_table_ring_completion, native_public, table_audit};
    use musicalqlang::table_resource::sha256;

    let program = compiled(include_str!("../docs/development/C572/sidechain-table-ring.aud"));
    let (plan, layout) = Layout::for_native_planar_table_ring_completion(&program).unwrap();
    assert_eq!(layout.storage, Storage::Legacy);
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan)),
               (116, 32, Some(100)));
    assert!(layout.exact_size());
    layout.verify_program(&program, &plan).unwrap();
    assert!(native_public::encode(&plan, &layout).is_err());
    for (events, expected) in [
        (false, "03203896eab8b019e713532e9b4b37a5239cc44c042c6661a7b8298517cfab6f"),
        (true, "51c86ca2d3d36c0501bce7fb1f9cee875c74ba195d5e31828fed5b935b2db985"),
    ] {
        let emitted = emit_native_planar_table_ring_completion(&program, events).unwrap();
        assert_eq!(sha256(&emitted.object), expected);
        assert!(table_audit::audit_public_planar_completion_table_object(&plan, &layout, events, &emitted.object).is_err());
        let facts = table_audit::audit_public_planar_completion_table_ring_object(&plan, &layout, events, &emitted.object).unwrap();
        assert_eq!(facts.events.is_some(), events);
    }
}


#[test]
fn c583_llvm_mono_table_ring_reproduces_admitted_ir() {
    use musicalqcompiler::emit_llvm_completion_table_ring_effect;
    use musicalqlang::table_resource::sha256;

    let source = include_str!("../docs/development/C583/mono-table-ring.aud");
    let program = compiled(source);
    let (plan, layout) = Layout::for_table_ring_completion_effect(&program).unwrap();
    assert_eq!(layout.storage, Storage::Ssa);
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan)), (88, 24, Some(72)));
    assert!(layout.exact_size());
    layout.verify_program(&program, &plan).unwrap();
    let changed = compiled(&source.replace("0.5, -0.25", "0.75, -0.25"));
    let (other, foreign) = Layout::for_table_ring_completion_effect(&changed).unwrap();
    assert_eq!(layout.fingerprint, foreign.fingerprint);
    assert!(layout.verify(&other).is_err());
    for (events, digest) in [
        (false, "d24491785cdd94150cf191f94a155d9e4ea316730e8ae19dd39681237987fa92"),
        (true, "a8a05d76badff90f2d35818d470968b5cb584f636b01ce6f5514691df3be3df3"),
    ] {
        let ir = emit_llvm_completion_table_ring_effect(&program, events).unwrap();
        assert_eq!(sha256(ir.as_bytes()), digest);
        assert!(musicalqcompiler::emit_llvm_completion_ring_delay_effect(&program, events).is_err());
    }
}


#[test]
fn c587_native_mono_table_ring_reproduces_admitted_objects() {
    use musicalqcompiler::{emit_native_completion_table_ring_effect, table_audit};
    use musicalqlang::table_resource::sha256;

    let program = compiled(include_str!("../docs/development/C583/mono-table-ring.aud"));
    let (plan, layout) = Layout::for_native_table_ring_completion_effect(&program).unwrap();
    assert_eq!(layout.storage, Storage::Legacy);
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan)), (88, 24, Some(72)));
    assert!(layout.exact_size());
    layout.verify_program(&program, &plan).unwrap();
    for (events, digest) in [(false, "59501d1a43896a8d153e6606768197deee0a2a1398f8023b8b80e00f0e8a6133"), (true, "c4c8e34ce2f01ee77897719bd8bdef093996f4eebde47783689694045bdeb419")] {
        let object = emit_native_completion_table_ring_effect(&program, events).unwrap();
        assert_eq!(sha256(&object.object), digest);
        assert!(table_audit::audit_public_completion_table_object(&plan, &layout, events, &object.object).is_err());
        let admitted = table_audit::audit_public_completion_table_ring_object(&plan, &layout, events, &object.object).unwrap();
        assert_eq!(admitted.events.is_some(), events);
    }
}


#[test]
fn c596_llvm_generator_table_ring_reproduces_admitted_ir() {
    use musicalqcompiler::emit_llvm_completion_table_ring_generator;
    use musicalqlang::table_resource::sha256;

    let program = compiled(include_str!("../docs/development/C596/generator-table-ring.aud"));
    let (plan, layout) = Layout::for_table_ring_completion_generator(&program).unwrap();
    assert!(plan.channels.is_none() && !plan.has_input && layout.exact_size());
    assert_eq!(layout.storage, Storage::Ssa);
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan)), (72, 24, Some(56)));
    layout.verify_program(&program, &plan).unwrap();
    assert!(Layout::for_table_ring_completion_effect(&program).is_err());
    for (events, digest) in [
        (false, "48d7d816e8054a4875507d8694aac18a46fc4c8866768eb6c5264dcb653c0704"),
        (true, "a43eeeebf54ca3018161772db4151ef4a1c4af8cf3cf1cb307c2adb7e1c4434d"),
    ] {
        let ir = emit_llvm_completion_table_ring_generator(&program, events).unwrap();
        assert_eq!(sha256(ir.as_bytes()), digest);
        assert!(musicalqcompiler::emit_llvm_completion_table_ring_effect(&program, events).is_err());
    }
}


#[test]
fn c600_native_generator_table_ring_reproduces_admitted_objects() {
    use musicalqcompiler::{emit_native_completion_table_ring_generator, table_audit};
    use musicalqlang::table_resource::sha256;

    let program = compiled(include_str!("../docs/development/C596/generator-table-ring.aud"));
    let (plan, layout) = Layout::for_native_table_ring_completion_generator(&program).unwrap();
    assert_eq!(layout.storage, Storage::Legacy);
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan)), (72, 24, Some(56)));
    assert!(plan.channels.is_none() && !plan.has_input && layout.exact_size());
    assert!(Layout::for_native_table_ring_completion_effect(&program).is_err());
    layout.verify_program(&program, &plan).unwrap();
    for (events, digest) in [(false, "354b9c91ac4bf0ca4ae991fb43be92efa774e1b2ac7c5d91e972798d53840d5f"), (true, "979233e44974bd30fe8bf733789d38e5ca05083e8f03625a22ae0ed33b7300ef")] {
        let object = emit_native_completion_table_ring_generator(&program, events).unwrap();
        assert_eq!(sha256(&object.object), digest);
        assert!(table_audit::audit_public_completion_table_ring_object(&plan, &layout, events, &object.object).is_err());
        let admitted = table_audit::audit_public_generator_table_ring_object(&plan, &layout, events, &object.object).unwrap();
        assert_eq!(admitted.events.is_some(), events);
    }
}

#[test]
fn c609_table_generator_emits_both_completion_entries() {
    use musicalqcompiler::{emit_llvm_completion_legacy_table_generator, emit_native_completion_legacy_table_generator,
        reference::Evaluator, table_audit};

    let source = include_str!("../docs/development/C609/generator-table.aud");
    let program = compiled(source);
    let plan = Plan::lower(&program).unwrap();
    assert!(!plan.has_input && plan.channels.is_none() && plan.delays.is_empty());
    let layout = Layout::new(&program, &plan).unwrap();
    assert_eq!(layout.storage, Storage::Legacy);
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan)), (44, 20, Some(28)));
    layout.verify_program(&program, &plan).unwrap();

    let effect = compiled(&source.replace("    output y:", "    input x: sample;\n    output y:"));
    let with_ring = compiled(include_str!("../docs/development/C596/generator-table-ring.aud"));
    for events in [false, true] {
        for wrong in [&effect, &with_ring] {
            assert!(emit_llvm_completion_legacy_table_generator(wrong, events).is_err());
            assert!(emit_native_completion_legacy_table_generator(wrong, events).is_err());
        }
        assert!(musicalqcompiler::emit_llvm_completion_legacy_table_effect(&program, events).is_err());
        assert!(musicalqcompiler::emit_native_completion_legacy_table_effect(&program, events).is_err());
        let llvm = emit_llvm_completion_legacy_table_generator(&program, events).unwrap();
        assert!(llvm.contains("@aud_table_0 = internal constant [3 x i32]"));
        assert_eq!(llvm.contains("define i32 @aud_process_events("), events);
        let native = emit_native_completion_legacy_table_generator(&program, events).unwrap();
        let admitted = table_audit::audit_public_generator_table_object(&plan, &layout, events, &native.object).unwrap();
        assert_eq!(admitted.events.is_some(), events);
        assert!(table_audit::audit_public_completion_table_object(&plan, &layout, events, &native.object).is_err());
    }

    let cells = [-0.0f32, 0.25, -0.5];
    for seed in [-7, -1, 0, i32::MAX - 1, i32::MIN] {
        let mut seeded = plan.clone();
        seeded.state_initial[0] = seed as u32;
        let mut evaluator = Evaluator::new(&seeded);
        let mut index = seed;
        for frame in 0..4096 {
            let [on, off] = if frame < 2048 { [1.0f32, 2.0] } else { [3.0, -4.0] };
            evaluator.parameters_mut().copy_from_slice(&[on, off]);
            let expected = cells[index.rem_euclid(3) as usize];
            assert_eq!(evaluator.tick(&seeded, f32::NAN, 48_000.0).to_bits(), expected.to_bits());
            assert_eq!(evaluator.completion().words(), [1 + 2 * u32::from(expected > 0.0), on.to_bits(), off.to_bits(), 0]);
            index = index.wrapping_add(1);
            assert_eq!(evaluator.state()[0].to_bits(), index as u32);
        }
    }
}

#[test]
fn c617_ring_generator_preserves_old_samples_and_completion() {
    use musicalqcompiler::{emit_llvm_completion_ring_delay_generator, emit_native_completion_ring_delay_generator,
        reference::Evaluator};

    let source = include_str!("../docs/development/C617/generator-rings.aud");
    let program = compiled(source);
    let (plan, llvm_layout) = Layout::for_generator_ring_delay_completion(&program).unwrap();
    let (native_plan, native_layout) = Layout::for_native_generator_ring_delay_completion(&program).unwrap();
    assert!(!plan.has_input && plan.channels.is_none() && plan.tables.is_empty());
    assert_eq!(plan.delays.len(), 2);
    assert_eq!(llvm_layout.storage, Storage::Ssa);
    assert_eq!(native_layout.storage, Storage::Legacy);
    assert_eq!(native_layout.fingerprint, llvm_layout.fingerprint);
    for (checked, layout) in [(&plan, &llvm_layout), (&native_plan, &native_layout)] {
        layout.verify_program(&program, checked).unwrap();
        assert!(layout.exact_size());
        assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(checked)),
                   (100, 24, Some(84)));
    }

    let effect = compiled(&source.replace("    output y:", "    input x: sample;\n    output y:"));
    let tables = compiled(include_str!("../docs/development/C609/generator-table.aud"));
    let both = compiled(include_str!("../docs/development/C596/generator-table-ring.aud"));
    for events in [false, true] {
        for crossed in [&effect, &tables, &both] {
            assert!(emit_llvm_completion_ring_delay_generator(crossed, events).is_err());
            assert!(emit_native_completion_ring_delay_generator(crossed, events).is_err());
        }
        assert!(musicalqcompiler::emit_llvm_completion_ring_delay_effect(&program, events).is_err());
        assert!(musicalqcompiler::emit_native_completion_ring_delay_effect(&program, events).is_err());
        let ir = emit_llvm_completion_ring_delay_generator(&program, events).unwrap();
        assert!(ir.contains("%size_valid = icmp eq i32 %state_bytes, 100"));
        assert_eq!(ir.matches(" = sub i32 %tap_read_head").count(), 2);
        assert_eq!(ir.matches(" = select i1 %tap_head_ok").count(), 2);
        assert!(!ir.contains("%input_ptr = load") && !ir.contains("%inputsegment ="));
        assert_eq!(ir.contains("define i32 @aud_process_events("), events);
        let native = emit_native_completion_ring_delay_generator(&program, events).unwrap();
        assert_eq!(native.functions.iter().any(|function| function.name == "aud_process_events"), events);
        assert!(native.stack_bytes < 4096);
    }

    // The sequence is indexed by absolute frame. It does not share the evaluator's circular indexing.
    let pulse_at = |frame: i32| match frame {
        ..0 => 0.0f32,
        _ if frame % 2 == 0 => -0.25,
        _ => 0.25,
    };
    let mut evaluator = Evaluator::new(&plan);
    for frame in 0..4096i32 {
        let (distance, delay) = [(1.0f32, 1), (3.5, 4), (6.5, 6), (7.0, 7)][(frame as usize / 17) % 4];
        let (on, off) = if frame < 2048 { (1.0f32, 2.0f32) } else { (3.0, -4.0) };
        evaluator.parameters_mut().copy_from_slice(&[distance, on, off]);
        let prior = pulse_at(frame - 1);
        let delayed = pulse_at(frame - delay - 1);
        let expected = (pulse_at(frame) + delayed) + prior;
        assert_eq!(evaluator.tick(&plan, f32::NAN, 48_000.0).to_bits(), expected.to_bits());
        assert_eq!(evaluator.state()[0].to_bits(), pulse_at(frame + 1).to_bits());
        assert_eq!(evaluator.completion().words(),
                   [1 + 2 * u32::from(delayed > 0.0), on.to_bits(), off.to_bits(), 0]);
        let actual = evaluator.rings();
        let mut expected = Vec::new();
        for (capacity, source_delay) in [(3, 0), (7, 1)] {
            expected.push(((frame + 1) % capacity) as u32);
            for slot in 0..capacity {
                let latest_write = frame - (frame - slot).rem_euclid(capacity);
                expected.push(pulse_at(latest_write - source_delay).to_bits());
            }
        }
        assert_eq!(actual, expected);
    }
}

#[test]
fn c631_carried_cursors_reproduce_the_candidate_and_preserve_admission() {
    use musicalqlang::table_resource::sha256;
    use musicalqcompiler::{emit_llvm_completion_ring_delay_generator,
        emit_llvm_completion_ring_delay_generator_with_carried_cursors, emit_native_completion_ring_delay_generator};

    let source = include_str!("../docs/development/C617/generator-rings.aud");
    let program = compiled(source);
    let predecessors = [
        "fd6b092d48c8ace0e457daac7b775e81bd03dcb96044ac417e13c193e20e04a3",
        "e70f4e9da34702b59fd5aac68b9c5eac10224bfb901dbae53876dd1ab82f57d8",
    ];
    let candidates = [
        "75165968e0a5f077902aa54c7f1ecd415bdbbf13508d64d2dbb9b71197b893b0",
        "1f65fa039279ff0653499964edc496a38225a28a48434c78dadcd9fc3d9fd0c6",
    ];
    let native = [
        "9b48f7385820c10f54eda0a44f9a63c5525450a7fbe55b50804d0905926236a6",
        "0d17e3ef60a0ef45e9d4eab856aab897808a2f0e8429c34f9b9309043e85f600",
    ];

    let mut missing_write = program.clone();
    missing_write.delay_writes.retain(|write| write.slot == 0);
    let single_ring = compiled(&source.replace("delay history: f32[7];", "")
        .replace("history <- prior;", "").replace("tap(history, distance)", "tap(recent, distance)"));
    let wrong_family = compiled(include_str!("../docs/development/C609/generator-table.aud"));
    for (index, events) in [false, true].into_iter().enumerate() {
        assert_eq!(sha256(emit_llvm_completion_ring_delay_generator(&program, events).unwrap().as_bytes()), predecessors[index]);
        assert_eq!(sha256(emit_llvm_completion_ring_delay_generator_with_carried_cursors(&program, events).unwrap().as_bytes()), candidates[index]);
        assert_eq!(sha256(&emit_native_completion_ring_delay_generator(&program, events).unwrap().object), native[index]);
        assert!(emit_llvm_completion_ring_delay_generator_with_carried_cursors(&wrong_family, events).is_err());

        let refusal = emit_llvm_completion_ring_delay_generator(&missing_write, events).unwrap_err();
        assert!(refusal.contains("delay is not written exactly once per tick"));
        assert_eq!(emit_llvm_completion_ring_delay_generator_with_carried_cursors(&missing_write, events).unwrap_err(), refusal);

        let single = emit_llvm_completion_ring_delay_generator_with_carried_cursors(&single_ring, events).unwrap();
        assert!(single.contains("%ring_at0 = phi i32"));
        assert!(!single.contains("%ring_head_ptr1") && !single.contains("%ring_at1 = phi"));
        assert_eq!(single.matches(" = sub i32 %ring_at0").count(), 2);
        let restored = single.split_once("\nrestore:\n").unwrap().1;
        assert!(restored.starts_with("  store volatile i32 %ring_new0, ptr %ring_head_ptr0, align 4\n"));
    }
}

#[test]
fn c647_table_ring_carried_cursors_reproduce_the_raw_first_candidate() {
    use musicalqcompiler::{emit_llvm_completion_table_ring_generator,
        emit_llvm_completion_table_ring_generator_with_carried_cursors};
    use musicalqlang::table_resource::sha256;

    let source = include_str!("../docs/development/C596/generator-table-ring.aud");
    let program = compiled(source);
    let with_two_rings = compiled(&source
        .replace("delay tail: f32[5];", "delay tail: f32[5];\n    delay second: f32[7];")
        .replace("y = cell + history;", "y = (cell + history) + tap(second, 4);")
        .replace("tail <- cell;", "tail <- cell;\n        second <- history;"));
    let effect = compiled(&source.replace("    output y:", "    input x: sample;\n    output y:"));
    let rings = compiled(include_str!("../docs/development/C617/generator-rings.aud"));
    let tables = compiled(include_str!("../docs/development/C609/generator-table.aud"));
    let mut missing_write = program.clone();
    missing_write.delay_writes.clear();

    for (events, digest) in [
        (false, "47461cf964c6d59889a6a2b68a5f963348183a384a44aa1105ff47ff99c3099f"),
        (true, "f9b942cf4bc388176bb9eb36e66a00f5364abf48f5d07b2b8d57950b08f9ee48"),
    ] {
        let ir = emit_llvm_completion_table_ring_generator_with_carried_cursors(&program, events).unwrap();
        assert_eq!(sha256(ir.as_bytes()), digest);
        for crossed in [&effect, &rings, &tables, &missing_write] {
            let expected = emit_llvm_completion_table_ring_generator(crossed, events).unwrap_err();
            assert_eq!(emit_llvm_completion_table_ring_generator_with_carried_cursors(crossed, events).unwrap_err(), expected);
        }

        let ir = emit_llvm_completion_table_ring_generator_with_carried_cursors(&with_two_rings, events).unwrap();
        let (setup, body) = ir.split_once("\nloop:\n").unwrap();
        let (body, restore) = body.split_once("\nrestore:\n").unwrap();
        for slot in 0..2 {
            assert_eq!(setup.matches(&format!("load volatile i32, ptr %ring_head_ptr{slot}, align 4")).count(), 1);
            assert!(body.contains(&format!("%ring_read{slot} = phi i32 [ %ring_head{slot}, %setup ], [ %ring_new{slot}, %loop ]")));
            assert!(body.contains(&format!(" = sub i32 %ring_read{slot},")));
            assert!(!body.contains(&format!("ptr %ring_head_ptr{slot},")));
        }
        assert!(restore.starts_with(concat!(
            "  store volatile i32 %ring_new0, ptr %ring_head_ptr0, align 4\n",
            "  store volatile i32 %ring_new1, ptr %ring_head_ptr1, align 4\n",
        )));
    }
}
