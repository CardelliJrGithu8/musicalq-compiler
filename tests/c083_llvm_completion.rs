use musicalqcompiler::{
    artifact::{self, Backend}, emit_llvm_completion_legacy, emit_llvm_completion_legacy_events,
    llvm, plan::{Instruction, Plan}, public::{self, Layout, Storage},
};
use musicalqlang::ir::{Op, ParamInfo, Program, Rate, TableResource, Type};
use std::{collections::{BTreeMap, BTreeSet}, ffi::OsString, fmt::Write as _,
    fs::{self, OpenOptions}, io::Write as _, path::{Path, PathBuf}, process::{Command, Output, Stdio}};

const SOURCES: [(&str, &str); 4] = [
    ("incoming", include_str!("../docs/development/C035/fixtures/incoming.aud")),
    ("computed", include_str!("../docs/development/C035/fixtures/computed.aud")),
    ("latched", include_str!("../docs/development/C035/fixtures/latched.aud")),
    ("dyadic", include_str!("../docs/development/C053/fixtures/dyadic.aud")),
];
const NONE: &str = include_str!("../examples/cooperation_effect.aud");
const NONE_BASELINE_SOURCE: &str = include_str!("../docs/development/C028/fixtures/pulse.aud");
const ORDINARY: [&str; 8] = ["aud_query", "aud_prepare", "aud_reset", "aud_release",
    "aud_set_param", "aud_process", "aud_completion_info_v1", "aud_completion_read_v1"];
type Emit = fn(&Program) -> musicalqcompiler::Result<String>;
const EMITTERS: [(&str, Emit); 2] = [("ordinary", emit_llvm_completion_legacy),
    ("events", emit_llvm_completion_legacy_events)];

fn json(value: &str) -> String {
    let mut text = String::from("\"");
    for ch in value.chars() { match ch {
        '"' => text.push_str("\\\""), '\\' => text.push_str("\\\\"), '\n' => text.push_str("\\n"),
        '\r' => text.push_str("\\r"), '\t' => text.push_str("\\t"),
        c if c <= '\u{1f}' => { write!(text, "\\u{:04x}", c as u32).unwrap(); },
        c => text.push(c),
    }}
    text.push('"'); text
}
fn save(path: impl AsRef<Path>, data: impl AsRef<[u8]>) {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path).unwrap();
    file.write_all(data.as_ref()).unwrap(); file.sync_all().unwrap();
}
fn required(name: &str) -> PathBuf {
    let path = PathBuf::from(std::env::var_os(name).unwrap_or_else(|| panic!("root must set {name}")));
    assert!(path.is_absolute() && path.is_dir(), "root provisions absolute {name}"); path
}
fn directory(name: &str) -> PathBuf {
    let path = required("MUSICALQ_TEST_ARTIFACT_ROOT").join(name);
    fs::create_dir(&path).expect("exclusive C083 method directory"); path
}
fn program(source: &str) -> Program { musicalqlang::compile(source, None).unwrap() }
fn names(events: bool) -> BTreeSet<String> {
    ORDINARY.into_iter().chain(if events { vec!["aud_query_events", "aud_process_events"] }
        else { Vec::new() }).map(str::to_owned).collect()
}
fn capture(dir: &Path, label: &str, executable: &Path, args: &[String]) -> Output {
    let system = std::env::var_os("SystemRoot").unwrap();
    let environment: Vec<(OsString, OsString)> = vec![("SystemRoot".into(), system.clone()),
        ("PATH".into(), PathBuf::from(system).join("System32").into_os_string()),
        ("TEMP".into(), required("TEMP").into_os_string()),
        ("TMP".into(), required("TMP").into_os_string()),
        ("MUSICALQ_LLVM_BIN".into(), required("MUSICALQ_LLVM_BIN").into_os_string())];
    let env = environment.iter().map(|(k,v)|format!("{}:{}", json(&k.to_string_lossy()),
        json(&v.to_string_lossy()))).collect::<Vec<_>>().join(",");
    save(dir.join(format!("{label}.invocation.json")), format!(
        "{{\"executable\":{},\"arguments\":[{}],\"cwd\":{},\"environment\":{{{}}},\"shell\":false,\"capture_storage\":\"exclusive_files\",\"root_owns_process_campaign_capture_limits\":true,\"live_capture_monitor_has_polling_overshoot\":true}}\n",
        json(&executable.display().to_string()), args.iter().map(|s|json(s)).collect::<Vec<_>>().join(","),
        json(&dir.display().to_string()), env));
    let stdout_path=dir.join(format!("{label}.stdout.bin"));let stderr_path=dir.join(format!("{label}.stderr.bin"));
    let stdout=OpenOptions::new().write(true).create_new(true).open(&stdout_path).unwrap();
    let stderr=OpenOptions::new().write(true).create_new(true).open(&stderr_path).unwrap();
    let result = Command::new(executable).args(args).current_dir(dir).env_clear().envs(environment)
        .stdout(Stdio::from(stdout)).stderr(Stdio::from(stderr)).status();
    let stdout_bytes=fs::metadata(&stdout_path).unwrap().len();let stderr_bytes=fs::metadata(&stderr_path).unwrap().len();
    save(dir.join(format!("{label}.result.json")),format!(
        "{{\"launched\":{},\"success\":{},\"exit_code\":{},\"stdout_bytes\":{},\"stderr_bytes\":{},\"process_error\":{}}}\n",
        if result.is_ok(){"true"}else{"null"},result.as_ref().is_ok_and(|s|s.success()),
        result.as_ref().ok().and_then(|s|s.code()).map_or("null".into(),|n|n.to_string()),
        stdout_bytes,stderr_bytes,result.as_ref().err().map_or("null".into(),|e|json(&e.to_string()))));
    assert!(stdout_bytes<=2*1024*1024 && stderr_bytes<=2*1024*1024,
        "retained stream extent before allocation; root live monitor has polling overshoot");
    match result {
        Ok(status) => Output{status,stdout:fs::read(stdout_path).unwrap(),stderr:fs::read(stderr_path).unwrap()},
        Err(error) => panic!("retained process launch failure: {error}"),
    }
}
fn tool(dir: &Path, label: &str, name: &str, args: &[String]) -> Output {
    let executable = required("MUSICALQ_LLVM_BIN").join(format!("{name}.exe"));
    assert_eq!(artifact::tool(name), executable); capture(dir, label, &executable, args)
}
fn refusal(dir: &Path, label: &str, result: musicalqcompiler::Result<String>, fragments: &[&str]) {
    if let Ok(text) = &result { save(dir.join(format!("{label}.unexpected.ll")), text); }
    let reason = result.err();
    save(dir.join(format!("{label}.json")), format!("{{\"refused\":{},\"reason\":{}}}\n",
        reason.is_some(), reason.as_deref().map_or("null".into(), json)));
    let reason = reason.expect("expected causal refusal");
    for fragment in fragments { assert!(reason.contains(fragment), "{label}: {reason}"); }
}

#[test]
fn c083_program_only_eligibility_and_closed_defaults() {
    let dir = directory("c083-admission"); let original = program(SOURCES[1].1);
    let mut causes = 0;
    for kind in 0..12 {
        let mut p = original.clone();
        let (label, fragments): (&str, &[&str]) = match kind {
            0 => { p = program(NONE); ("none", &["requires a completion declaration"]) },
            1 => { p.inputs = vec!["x".into()]; ("input", &["input-free"]) },
            2 => { p.tables.push(TableResource{id:0,name:"unused".into(),elements:vec![0]}); ("unused-table", &["table-free"]) },
            3 => { p.completion.as_mut().unwrap().complete=p.nodes.len(); ("bad-root", &["completion", "roots"]) },
            4 => { let value=p.completion.as_ref().unwrap().on_token; p.completion.as_mut().unwrap().complete=value;
                ("wrong-root-type", &["completion", "BOOL/F32/F32"]) },
            5 => { let value=p.completion.as_ref().unwrap().off_parameter; p.completion.as_mut().unwrap().on_parameter=value;
                ("aliased-controls", &["completion", "distinct"]) },
            6 => { p.completion.as_mut().unwrap().on_parameter=p.params.len(); ("bad-control", &["completion", "parameters"]) },
            7 => {
                p.params[0].owner="foreign-owner".into();
                p.params[0].name=format!("foreign-owner.{}",p.params[0].name.rsplit('.').next().unwrap());
                for node in &mut p.nodes { if matches!(&node.op,Op::Parameter(0)) { node.owner=Some("foreign-owner".into()); } }
                ("foreign-control", &["completion", "owned"])
            },
            8 => { p.param_info.insert(0,ParamInfo{range:Some((0.0,1.0)),..ParamInfo::default()});
                ("ranged-control", &["completion", "range or steps"]) },
            9 => { p.param_info.insert(0,ParamInfo{range:Some((0.0,1.0)),steps:Some(2),..ParamInfo::default()});
                ("ranged-stepped-control", &["completion", "range or steps"]) },
            10 => { p.nodes.resize(1100,p.nodes[p.outputs[0].node].clone()); ("overbound-context", &["frame", "below 4096"]) },
            11 => {
                let a=p.nodes.iter().position(|n| n.ty==Type::F32 && matches!(&n.op,Op::Parameter(0))).unwrap();
                let b=p.nodes.iter().position(|n| n.ty==Type::F32 && matches!(&n.op,Op::Parameter(1))).unwrap();
                let mut node=p.nodes[p.outputs[0].node].clone(); node.op=Op::Binary("%".into(),a,b);
                node.ty=Type::F32;node.rate=Rate::Parameter;node.owner=None;
                p.outputs[0].node=p.nodes.len();p.nodes.push(node); ("unsupported-op", &["operator '%'", "unsupported"])
            },
            _ => unreachable!(),
        };
        save(dir.join(format!("{label}.program.txt")),format!("{p:#?}\n"));
        let verified=p.verify().map_err(|e|e.to_string());
        save(dir.join(format!("{label}.program-verification.json")),format!("{{\"valid\":{},\"reason\":{}}}\n",
            verified.is_ok(),verified.as_ref().err().map_or("null".into(),|s|json(s))));
        if matches!(kind,0|1|2|10) { assert!(verified.is_ok(),"valid Program capability/bound control"); }
        for (mode, emit) in EMITTERS { refusal(&dir,&format!("{label}-{mode}"),emit(&p),fragments); causes+=1; }
    }
    let plan=Plan::lower(&original).unwrap();let layout=Layout::new(&original,&plan).unwrap();
    let barrier=dir.join("regular-file-output-parent");let sentinel=b"C083 unchanged factory barrier\n";
    save(&barrier,sentinel);save(dir.join("computed.aud"),SOURCES[1].1);
    let mut factories=0;
    for backend in [Backend::Llvm,Backend::Native,Backend::NativeAllocated] {
        for (family,events) in [("internal",false),("public",false),("public-events",true)] {
            let label=format!("factory-{}-{family}",backend.name());let target=barrier.join(&label);
            let result=if family=="internal" { artifact::build(&plan,backend,&target,3).map(|_|String::new()) }
                else { public::build_with_options(&original,backend,&target,3,events,Storage::Legacy).map(|_|String::new()) };
            refusal(&dir,&label,result,&["completion"]);assert!(!target.exists());factories+=1;
        }
        for storage in [Storage::Legacy,Storage::Compact,Storage::Ssa] { for events in [false,true] {
            let label=format!("options-{}-{storage:?}-{events}",backend.name());let target=barrier.join(&label);
            refusal(&dir,&label,public::build_with_options(&original,backend,&target,3,events,storage)
                .map(|_|String::new()),&["completion"]);assert!(!target.exists());factories+=1;
        }}
    }
    for (label,result) in [("default-llvm",llvm::emit(&plan)),("default-public",public::emit_llvm(&plan,&layout)),
        ("default-events",public::emit_llvm_with_events(&plan,&layout))] {
        refusal(&dir,label,result,&["completion"]);
    }
    let cli=PathBuf::from(env!("CARGO_BIN_EXE_audioc"));
    for (label,abi,events) in [("internal","internal","off"),("ordinary","public","off"),("events","public","on")] {
        let target=barrier.join(format!("cli-{label}"));
        let output=capture(&dir,&format!("cli-{label}"),&cli,&["build".into(),dir.join("computed.aud").display().to_string(),
            "--backend".into(),"llvm".into(),"--abi".into(),abi.into(),"--public-events".into(),events.into(),
            "--out".into(),target.display().to_string()]);
        assert!(!output.status.success());let stderr=String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("completion") && !stderr.contains("unknown flag"));assert!(!target.exists());
    }
    assert_eq!(fs::read(barrier).unwrap(),sentinel);assert_eq!((causes,factories),(24,27));
    save(dir.join("scope.json"),b"{\"program_causes\":12,\"api_refusals\":24,\"factory_refusals\":27,\"default_refusals\":3,\"llvm_cli_refusals\":3,\"generated_dsp_executions\":0}\n");
}

fn function<'a>(ir: &'a str, signature: &str) -> &'a str {
    let start=ir.find(signature).unwrap_or_else(||panic!("missing {signature}"));let tail=&ir[start..];
    &tail[..tail.find("\n}\n").unwrap()+3]
}
fn blocks(text: &str) -> BTreeMap<&str, Vec<&str>> {
    let mut result=BTreeMap::new();let mut label="";
    for line in text.lines() { if line.ends_with(':') { label=line.trim_end_matches(':');result.insert(label,Vec::new()); }
        else if !label.is_empty() { result.get_mut(label).unwrap().push(line.trim()); } }
    result
}
fn require(condition: bool, reason: &'static str) -> Result<(), &'static str> {
    if condition { Ok(()) } else { Err(reason) }
}
fn publication(ir: &str, plan: &Plan, layout: &Layout, events: bool) -> Result<(), &'static str> {
    let text=function(ir,if events {"define i32 @aud_process_events("}else{"define i32 @aud_process("});
    let b=blocks(text);let destination=if events {"finish_copy"}else{"execute"};
    let body=b.get(destination).ok_or("publication block")?.join("\n");
    require(text.contains(&format!("%stateend = add i64 %stateaddr, {}",layout.state_bytes)),"full state extent")?;
    require(text.contains(if events {"br i1 %empty, label %zero, label %event_pointer_test"}
        else {"br i1 %empty, label %done, label %buffers"}),"zero bypass")?;
    for (label,lines) in &b {
        if *label!=destination { require(!lines.iter().any(|s|s.contains("completion_src") || s.contains("completion_word")
            || s.contains("completion_dst")),"publication only at successful finish")?; }
        let allowed=if events {matches!(*label,"execute"|"write_event"|"segment"|"finish_copy")}else{*label=="execute"};
        if !allowed { require(!lines.iter().any(|s|s.starts_with("store ")),"no stores on zero or rejection")?; }
    }
    let mut previous=0;
    for slot in 0..plan.state_initial.len() {
        let at=body.find(&format!("store i32 %next{slot}, ptr %pub{slot}, align 4")).ok_or("state commit copy")?;
        require(slot==0 || at>previous,"ordered state copy")?;previous=at;
    }
    for word in 0..4 {
        let needle=format!("%completion_src{word} = getelementptr i8, ptr %context, i64 {}\n%completion_word{word} = load i32, ptr %completion_src{word}, align 4\n%completion_dst{word} = getelementptr i8, ptr %state, i64 {}\nstore i32 %completion_word{word}, ptr %completion_dst{word}, align 4",
            plan.report_offset().unwrap()+word*4,layout.completion_offset(plan).unwrap()+word*4);
        let at=body.find(&needle).ok_or("exact four raw report words")?;
        require(at>previous,"publication after committed state copy")?;previous=at;
    }
    require(text.matches("store i32 %completion_word").count()==4,"exact four publication stores")?;
    if events {
        let preflight=text.find("preflight:\n").ok_or("preflight before import")?;
        let buffers=text.find("buffers:\n").ok_or("preflight before import")?;
        let execute=text.find("execute:\n").ok_or("preflight before import")?;
        require(preflight<buffers && buffers<execute,"preflight before import")?;
        for needle in ["%pre_offsetok = icmp ult i32 %pre_offset, %frames","%pre_orderok = icmp uge i32 %pre_offset, %pre_last",
            "%countok = icmp ule i32 %count, 4096","%same_frame = icmp eq i32 %offset, %start",
            "%pre_indexok = icmp ult i32 %pre_index, 2","br i1 %noevents, label %done, label %badevents"] {
            require(text.contains(needle),"event bounds and zero contract")?;
        }
        require(!text[..text.find("execute:\n").unwrap()].contains("%old0 = load"),"import after preflight")?;
        require(text.matches("%valuebits = load volatile i32").count()==1
            && b["write_event"].contains(&"%valuebits = load volatile i32, ptr %valueptr, align 4"),"payload only after full preflight")?;
        require(b["write_event"].contains(&"store i32 %valuebits, ptr %destination, align 4"),"raw ordered event store")?;
        require(b["apply_next"].contains(&"%next_cursor = add i32 %cursor, 1"),"duplicate event cursor progress")?;
        require(text.matches("call void @mq_public_body_v1(").count()==1
            && b["segment"].iter().any(|s|s.starts_with("call void @mq_public_body_v1(")),"body after event application")?;
        require(!text.contains("stmxcsr") && !text.contains("ldmxcsr"),"public rejection paths leave FP unchanged")?;
    }
    Ok(())
}
fn changed_once(text: &str, before: &str, after: &str) -> String {
    assert_eq!(text.matches(before).count(),1,"unique causal mutation anchor");text.replacen(before,after,1)
}

#[test]
fn c083_ir_publication_and_causal_controls() {
    let dir=directory("c083-ir");let mut controls=Vec::new();
    for (name,source) in SOURCES {
        let p=program(source);let plan=Plan::lower(&p).unwrap();let layout=Layout::new(&p,&plan).unwrap();
        save(dir.join(format!("{name}.source.aud")),source);
        save(dir.join(format!("{name}.plan-layout.txt")),format!("{}\n{layout:#?}\n",plan.dump()));
        for (mode,emit) in EMITTERS {
            let ir=emit(&p).unwrap();save(dir.join(format!("{name}-{mode}.ll")),&ir);
            assert_eq!(ir,emit(&p).unwrap());let events=mode=="events";
            let actual=ir.lines().filter_map(|s|s.strip_prefix("define i32 @"))
                .map(|s|s.split('(').next().unwrap().to_owned()).collect::<Vec<_>>();
            assert_eq!(actual.len(),names(events).len());assert_eq!(actual.into_iter().collect::<BTreeSet<_>>(),names(events));
            assert_eq!(ir.matches("target triple =").count(),1);assert!(!ir.contains("define float @mq_tick_v1"));
            assert!(!ir.contains("define void @mq_process_v1") && !ir.contains("define void @c035_completion_body"));
            let checked=publication(&ir,&plan,&layout,events);
            save(dir.join(format!("{name}-{mode}.publication.json")),format!("{{\"accepted\":{},\"reason\":{}}}\n",
                checked.is_ok(),checked.err().map_or("null".into(),json)));assert_eq!(checked,Ok(()));
            let body=function(&ir,"define internal void @mq_public_body_v1(");
            let capture=body.find("%completion_bit =").unwrap();let commit=body.find("%commit_dst").unwrap();
            assert!(body.find("%empty =").unwrap()<body.find("stmxcsr").unwrap());
            assert!(capture<body.find("store volatile i32 0, ptr %completion_ptr3").unwrap());
            assert!(body.find("store volatile i32 0, ptr %completion_ptr3").unwrap()<commit);
            assert!(commit<body.find("store volatile float").unwrap_or(body.len()));
            assert!(body.contains("restore:\n") && body.contains("ldmxcsr"));
            if name=="incoming" {
                assert!(matches!(plan.values[plan.completion.unwrap().complete].instruction,Instruction::State(0)));
                assert!(body.contains("icmp ne i32 %state_word0, 0"));
                assert!(body.contains("%completion_bit = zext i1 %v0 to i32"));
            }
            if name=="computed" {
                assert!(matches!(plan.values[plan.completion.unwrap().complete].instruction,Instruction::BoolConstant(true)));
                assert!(body.contains("%completion_bit = zext i1 true to i32"));
            }
            if name=="dyadic" { for op in ["fadd","fmul","fsub","fcmp"] {
                assert!(body.contains(&format!("@llvm.experimental.constrained.{op}.f32("))); } }
            let process=function(&ir,if events {"define i32 @aud_process_events("}else{"define i32 @aud_process("});
            let source_offset=plan.report_offset().unwrap();let public_offset=layout.completion_offset(&plan).unwrap();
            let copy_start=process.find("  %completion_src0 =").unwrap();
            let copy_end=process[copy_start..].find("  br label %done\n").unwrap()+copy_start;
            let copy=&process[copy_start..copy_end];
            let mut early=process.to_owned();early.replace_range(copy_start..copy_end,"");
            let call=early.find("  call void @mq_public_body_v1(").unwrap();early.insert_str(call,copy);
            let mut done=process.to_owned();done.replace_range(copy_start..copy_end,"");
            let done_at=done.find("done:\n").unwrap()+"done:\n".len();done.insert_str(done_at,copy);
            let mut faults=vec![
                ("missing-word",changed_once(process,"  store i32 %completion_word3, ptr %completion_dst3, align 4\n",""),"exact four raw report words"),
                ("wrong-source",changed_once(process,&format!("%completion_src0 = getelementptr i8, ptr %context, i64 {source_offset}"),
                    &format!("%completion_src0 = getelementptr i8, ptr %context, i64 {public_offset}")),"exact four raw report words"),
                ("wrong-base",changed_once(process,"%completion_dst0 = getelementptr i8, ptr %state,","%completion_dst0 = getelementptr i8, ptr %context,"),"exact four raw report words"),
                ("early-publication",early,if events {"publication only at successful finish"}else{"publication after committed state copy"}),
                ("done-publication",done,"publication only at successful finish"),
                ("truncated-state",changed_once(process,&format!("%stateend = add i64 %stateaddr, {}",layout.state_bytes),
                    &format!("%stateend = add i64 %stateaddr, {public_offset}")),"full state extent"),
            ];
            if events { faults.extend([
                ("zero-work",changed_once(process,"br i1 %noevents, label %done, label %badevents","br i1 %noevents, label %buffers, label %badevents"),"event bounds and zero contract"),
                ("late-index",changed_once(process,"%pre_indexok = icmp ult i32 %pre_index, 2","%pre_indexok = icmp ule i32 %pre_index, 2"),"event bounds and zero contract"),
                ("descending-events",changed_once(process,"%pre_orderok = icmp uge i32 %pre_offset, %pre_last","%pre_orderok = icmp ule i32 %pre_offset, %pre_last"),"event bounds and zero contract"),
                ("duplicate-cursor",changed_once(process,"%next_cursor = add i32 %cursor, 1","%next_cursor = add i32 %cursor, 2"),"duplicate event cursor progress"),
            ]); } else { faults.push(("zero-work",changed_once(process,"br i1 %empty, label %done, label %buffers",
                "br i1 %empty, label %buffers, label %done"),"zero bypass")); }
            for (label,damaged,wanted) in faults {
                let file=format!("{name}-{mode}-{label}");let candidate=ir.replacen(process,&damaged,1);
                save(dir.join(format!("{file}.ll")),&candidate);let result=publication(&candidate,&plan,&layout,events);
                let row=format!("{{\"profile\":{},\"mode\":{},\"control\":{},\"refused\":{},\"reason\":{},\"expected_reason\":{}}}",
                    json(name),json(mode),json(label),result.is_err(),result.err().map_or("null".into(),json),json(wanted));
                save(dir.join(format!("{file}.json")),format!("{row}\n"));controls.push(row);assert_eq!(result,Err(wanted));
            }
        }
    }
    save(dir.join("controls.json"),format!("[{}]\n",controls.join(",")));
    assert_eq!(controls.len(),68);
    save(dir.join("scope.json"),b"{\"source_profiles\":4,\"original_ir_checks\":8,\"changed_ir_controls\":68,\"controls_are_structural_only\":true,\"llvm_numerical_correspondence_verified\":false,\"generated_dsp_executions\":0}\n");
}

fn u16_at(raw: &[u8], at: usize) -> u16 { u16::from_le_bytes(raw[at..at+2].try_into().unwrap()) }
fn u32_at(raw: &[u8], at: usize) -> u32 { u32::from_le_bytes(raw[at..at+4].try_into().unwrap()) }
fn coff_external_functions(raw: &[u8]) -> BTreeSet<String> {
    assert!(raw.len()>=20);assert_eq!(u16_at(raw,0),0x8664);assert_eq!(u16_at(raw,16),0);
    let sections=u16_at(raw,2) as usize;assert!((1..=32).contains(&sections));
    let table=u32_at(raw,8) as usize;let count=u32_at(raw,12) as usize;assert!(count<=8192);
    let strings=table.checked_add(count.checked_mul(18).unwrap()).unwrap();
    let string_size=u32_at(raw,strings) as usize;assert!(string_size>=4 && strings+string_size==raw.len());
    let mut names=BTreeSet::new();let mut at=0;
    while at<count {
        let row=table+at*18;let name=if u32_at(raw,row)==0 {
            let offset=u32_at(raw,row+4) as usize;assert!((4..string_size).contains(&offset));
            let tail=&raw[strings+offset..strings+string_size];
            std::str::from_utf8(&tail[..tail.iter().position(|x|*x==0).unwrap()]).unwrap().to_owned()
        } else { let field=&raw[row..row+8];
            std::str::from_utf8(&field[..field.iter().position(|x|*x==0).unwrap_or(8)]).unwrap().to_owned() };
        let section=u16_at(raw,row+12) as i16;let kind=u16_at(raw,row+14);let storage=raw[row+16];
        if storage==2 {
            assert!(section>0,"undefined/nonsection external {name}");assert!((section as usize)<=sections);
            let header=20+(section as usize-1)*40;
            assert!((u32_at(raw,row+8) as usize)<u32_at(raw,header+16) as usize);
            if kind==0x20 {
                assert_ne!(u32_at(raw,header+36)&0x20000000,0);
                assert!(names.insert(name),"duplicate external function");
            } else {
                assert_eq!(kind,0);assert_eq!(u32_at(raw,header+36)&0x20000000,0);
                assert!(name=="_fltused" || ["__xmm@","__real@"].iter().any(|prefix|
                    name.strip_prefix(*prefix).is_some_and(|suffix| !suffix.is_empty() && suffix.bytes().all(|b|b.is_ascii_hexdigit()))),
                    "unexpected defined data external {name}");
            }
        }
        at+=1+raw[row+17] as usize;assert!(at<=count);
    }
    names
}

#[test]
fn c083_sixteen_objects_and_complete_compatibility() {
    let dir=directory("c083-objects");let baseline=required("C083_BASELINES");let mut objects=0;let mut old_objects=0;
    for (name,source) in SOURCES { let p=program(source);let plan=Plan::lower(&p).unwrap();let layout=Layout::new(&p,&plan).unwrap();
        for (mode,emit) in EMITTERS { for opt in [0,3] {
            let work=dir.join(format!("{name}-{opt}-{mode}"));fs::create_dir(&work).unwrap();
            let ir=emit(&p).unwrap();let input=work.join("wrapper.ll");let object=work.join("wrapper.obj");save(&input,&ir);
            let compiled=tool(&work,"compile","clang",&["--target=x86_64-pc-windows-msvc".into(),"-march=x86-64".into(),
                "-ffp-contract=off".into(),"-fomit-frame-pointer".into(),format!("-O{opt}"),
                "-mno-incremental-linker-compatible".into(),"-x".into(),"ir".into(),"-c".into(),
                input.display().to_string(),"-o".into(),object.display().to_string()]);
            assert!(compiled.status.success(),"{}",String::from_utf8_lossy(&compiled.stderr));
            let raw=fs::read(&object).unwrap();
            let detail=tool(&work,"details","llvm-readobj",&["--file-headers".into(),"--sections".into(),
                "--symbols".into(),"--relocations".into(),"--unwind".into(),object.display().to_string()]);
            let listing=tool(&work,"disassembly","llvm-objdump",&["-d".into(),"--x86-asm-syntax=intel".into(),object.display().to_string()]);
            assert!(detail.status.success() && listing.status.success());
            let bookkeeping=if mode=="events" {public::event_frame_bytes(&plan,&layout).unwrap()}else{layout.frame_bytes};
            let diagnostic=public::object_diagnostics(&raw,std::str::from_utf8(&listing.stdout).unwrap(),bookkeeping);
            save(work.join("diagnostics.json"),&diagnostic);
            assert_eq!(coff_external_functions(&raw),names(mode=="events"));
            assert!(diagnostic.contains("\"status\":\"complete\"") && diagnostic.contains("\"diagnostic_error\":null"));
            assert!(diagnostic.contains("\"prelink_call_gate\":\"passed\""));
            let totals=diagnostic.split("\"total_bytes\":").skip(1).map(|s|s.chars().take_while(char::is_ascii_digit)
                .collect::<String>().parse::<usize>().unwrap()).collect::<Vec<_>>();
            assert!(!totals.is_empty() && totals.iter().all(|n|*n<4096));
            if name!="dyadic" && mode=="ordinary" {
                let old=baseline.join(format!("{name}-{opt}"));let old_ir=fs::read(old.join("wrapper.ll")).unwrap();
                let old_object=fs::read(old.join("wrapper.obj")).unwrap();
                save(work.join("compatibility.json"),format!("{{\"ir_equal\":{},\"object_equal\":{}}}\n",ir.as_bytes()==old_ir,raw==old_object));
                assert_eq!(ir.as_bytes(),old_ir);assert_eq!(raw,old_object);old_objects+=1;
            }
            objects+=1;
        }}
    }
    let p=program(NONE_BASELINE_SOURCE);let plan=Plan::lower(&p).unwrap();let layout=Layout::new(&p,&plan).unwrap();
    for opt in [0,3] { for events in [false,true] {
        let mode=if events {"events"}else{"ordinary"};let name=format!("none-{opt}-{mode}");
        let ir=if events {public::emit_llvm_with_events(&plan,&layout)}else{public::emit_llvm(&plan,&layout)}.unwrap();
        save(dir.join(format!("{name}.ll")),&ir);
        let expected=fs::read(baseline.join(&name).join("public-llvm.ll")).unwrap();
        save(dir.join(format!("{name}.comparison.json")),format!("{{\"equal\":{}}}\n",ir.as_bytes()==expected));
        assert_eq!(ir.as_bytes(),expected);
    }}
    let p=program(include_str!("../docs/development/C014/held-out.aud"));
    let plan=Plan::lower(&p).unwrap();let layout=Layout::new_ssa(&p,&plan).unwrap();
    for (literal_name,literal) in [("legacy",llvm::Literals::Legacy),("interned",llvm::Literals::Interned)] {
        for events in [false,true] {
            let mode=if events {"events"}else{"ordinary"};let name=format!("{literal_name}-{mode}.ll");
            let ir=if events {public::emit_llvm_with_events_and_literals(&plan,&layout,literal)}
                else {public::emit_llvm_with_literals(&plan,&layout,literal)}.unwrap();
            save(dir.join(format!("none-ssa-{name}")),&ir);
            let expected=fs::read(baseline.join("none-ssa").join(&name)).unwrap();
            save(dir.join(format!("none-ssa-{name}.comparison.json")),format!("{{\"equal\":{}}}\n",ir.as_bytes()==expected));
            assert_eq!(ir.as_bytes(),expected);
        }
    }
    assert_eq!((objects,old_objects),(16,6));
    save(dir.join("scope.json"),b"{\"objects\":16,\"optimizations\":[0,3],\"old_ordinary_ir_equal\":6,\"old_ordinary_objects_equal\":6,\"old_none_legacy_ir_equal\":4,\"old_none_ssa_ir_equal\":4,\"recomputed_pointer_compatibility_checked\":false,\"linked\":false,\"loaded\":false,\"machine_admission\":false,\"generated_dsp_executions\":0}\n");
}
