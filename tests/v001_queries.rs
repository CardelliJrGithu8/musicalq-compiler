//! C034: query leaves only; all complete Some module factories remain closed.

use musicalqcompiler::{completion_queries as queries, completion_query_audit as audit,

    artifact::Backend, plan::Plan, public::{self,Layout}};

use std::{fs,path::{Path,PathBuf},process::Command};

const SOURCE:&str=include_str!("../docs/development/C034/fixtures/queries.aud");

fn fixture()->(Plan,Layout){let p=musicalqlang::compile(SOURCE,None).unwrap();let plan=Plan::lower(&p).unwrap();let layout=Layout::new(&p,&plan).unwrap();(plan,layout)}

fn expected()->audit::Expected{audit::Expected{state_bytes:44,fingerprint:0x00b86638,report_offset:28,on_parameter:1,off_parameter:0}}

fn root(name:&str)->PathBuf{let p=PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").expect("root-owned artifact directory required")).join(name);fs::create_dir_all(&p).unwrap();p}

fn ranges(n:&queries::NativeQueries)->Vec<(&str,usize,usize)>{n.functions.iter().map(|f|(f.name,f.start,f.end)).collect()}



#[test]

fn query_literal_certificate_and_ordered_info(){let(plan,layout)=fixture();assert_eq!(layout.state_bytes,44);assert_eq!(layout.fingerprint,0x00b86638);assert_eq!(layout.completion_offset(&plan),Some(28));let c=plan.completion.unwrap();assert_eq!((c.on_parameter,c.off_parameter),(1,0));assert_eq!(plan.state_initial,vec![0x3f000000]);assert_eq!(plan.parameter_initial,vec![0x40000000,0x3f800000]);}

#[test]

fn query_certificates_refuse_mutation_and_unqualified_storage(){let(plan,layout)=fixture();let p=musicalqlang::compile(SOURCE,None).unwrap();for l in [Layout::new_compact(&p,&plan).unwrap(),Layout::new_ssa(&p,&plan).unwrap()]{assert!(queries::native(&plan,&l).is_err());assert!(queries::llvm(&plan,&l).is_err());}let mut bad=layout.clone();bad.fingerprint^=1;assert!(queries::native(&plan,&bad).is_err());let mut changed=plan.clone();changed.completion.as_mut().unwrap().on_parameter=0;assert!(queries::llvm(&changed,&layout).is_err());let input=SOURCE.replace("output y: sample;","input x: sample; output y: sample;");let ip=musicalqlang::compile(&input,None).unwrap();let input_plan=Plan::lower(&ip).unwrap();let input_layout=Layout::new(&ip,&input_plan).unwrap();assert!(queries::native(&input_plan,&input_layout).err().unwrap().contains("input-free table-free"));let mut tp=p.clone();tp.tables.push(musicalqlang::ir::TableResource{id:0,name:"unused".into(),elements:vec![0]});let table_plan=Plan::lower(&tp).unwrap();let table_layout=Layout::new(&tp,&table_plan).unwrap();assert!(queries::llvm(&table_plan,&table_layout).err().unwrap().contains("input-free table-free"));let none=SOURCE.replace("completion true, on_id, off_id using on_id, off_id;","");let p=musicalqlang::compile(&none,None).unwrap();let plan=Plan::lower(&p).unwrap();let layout=Layout::new(&p,&plan).unwrap();assert!(queries::native(&plan,&layout).is_err());assert!(queries::llvm(&plan,&layout).is_err());}

#[test]

fn native_query_complete_independent_decoder(){let(plan,layout)=fixture();let n=queries::native(&plan,&layout).unwrap();let a=audit::verify(&n.bytes,&ranges(&n),expected()).unwrap();assert_eq!(a.functions,2);assert!(a.interpreted_cases>=8000);let p=root("decoder");fs::write(p.join("native.bin"),&n.bytes).unwrap();fs::write(p.join("audit.json"),a.json()).unwrap();}

#[test]

fn native_query_meaningful_corruptions_never_execute(){let(plan,layout)=fixture();let n=queries::native(&plan,&layout).unwrap();let r=ranges(&n);let a=audit::verify(&n.bytes,&r,expected()).unwrap();let mut count=0;for offset in a.immediate_offsets.iter().chain(&a.memory_displacement_offsets).chain(&a.branch_condition_offsets){let mut b=n.bytes.clone();b[*offset]^=1;assert!(audit::verify(&b,&r,expected()).is_err(),"mutation admitted at {offset}");count+=1;}for prefix in [vec![0xe8,0,0,0,0],vec![0x0f,0xae,0x11],vec![0xf3,0x0f,0x58,0xc0],vec![0x53]]{let mut b=n.bytes.clone();b[..prefix.len()].copy_from_slice(&prefix);assert!(audit::verify(&b,&r,expected()).is_err());count+=1;}let mut b=n.bytes.clone();b.push(0xc3);assert!(audit::verify(&b,&r,expected()).is_err());count+=1;assert!(audit::verify(&n.bytes[..n.bytes.len()-1],&r,expected()).is_err());count+=1;let mut wrong=r.clone();let first=wrong[0].0;wrong[0].0=wrong[1].0;wrong[1].0=first;assert!(audit::verify(&n.bytes,&wrong,expected()).is_err());count+=1;fs::write(root("mutations").join("rejections.txt"),format!("{count}\n")).unwrap();}

#[test]

fn llvm_query_size_and_header_guards_precede_copy(){let(plan,layout)=fixture();let text=queries::llvm(&plan,&layout).unwrap();assert_eq!(text.matches("define i32 @aud_completion_").count(),2);for forbidden in [" call ","alloca ","mxcsr","fadd ","fmul ","fcmp ","fptrunc ","sitofp "]{assert!(!text.contains(forbidden));}assert!(text.contains("icmp eq i32 %size, 24"));assert!(text.contains("icmp eq i32 %size, 16"));assert!(text.contains("%before_state = icmp ule"));assert!(text.contains("%after_state = icmp uge"));assert!(text.contains("%fingerprint_valid = icmp eq i32 %fingerprint, 12084792"));}

#[test]

fn complete_completion_factories_remain_closed(){let p=musicalqlang::compile(SOURCE,None).unwrap();let base=root("closed");for (backend,opt) in [(Backend::Native,3),(Backend::Llvm,0),(Backend::Llvm,3)]{let dir=base.join(format!("{}-{opt}",backend.name()));assert!(public::build(&p,backend,&dir,opt).err().unwrap().contains("completion machine emission is not qualified"));assert!(!dir.exists());}}



fn run(dir:&Path,stage:&str,name:&str,args:&[String])->Vec<u8>{let out=Command::new(musicalqcompiler::artifact::tool(name)).args(args).env_remove("CCC_OVERRIDE_OPTIONS").env_remove("LINK").env_remove("_LINK_").output().unwrap();fs::write(dir.join(format!("{stage}.stdout")),&out.stdout).unwrap();fs::write(dir.join(format!("{stage}.stderr")),&out.stderr).unwrap();assert!(out.status.success(),"{name}: {}",String::from_utf8_lossy(&out.stderr));out.stdout}

fn text_section(bytes:&[u8])->&[u8]{assert_eq!(&bytes[..2],&[0x64,0x86]);assert_eq!(&bytes[4..8],&[0,0,0,0]);let count=u16::from_le_bytes(bytes[2..4].try_into().unwrap())as usize;for i in 0..count{let at=20+i*40;if &bytes[at..at+8]==b".text\0\0\0"{let n=u32::from_le_bytes(bytes[at+16..at+20].try_into().unwrap())as usize;let p=u32::from_le_bytes(bytes[at+20..at+24].try_into().unwrap())as usize;return &bytes[p..p+n];}}panic!("text missing")}

fn probe(backend:&str,opt:u8){let(plan,layout)=fixture();let dir=root(&format!("probe-{backend}-{opt}"));let source=if backend=="native"{let n=queries::native(&plan,&layout).unwrap();audit::verify(&n.bytes,&ranges(&n),expected()).unwrap();fs::write(dir.join("native.bin"),&n.bytes).unwrap();fs::write(dir.join("query.s"),n.assembly).unwrap();dir.join("query.s")}else{fs::write(dir.join("query.ll"),queries::llvm(&plan,&layout).unwrap()).unwrap();dir.join("query.ll")};let obj=dir.join("query.obj");let lang=if backend=="native"{"assembler"}else{"ir"};run(&dir,"compile-query","clang",&["--target=x86_64-pc-windows-msvc".into(),"-march=x86-64".into(),format!("-O{opt}"),"-fomit-frame-pointer".into(),"-mno-incremental-linker-compatible".into(),"-x".into(),lang.into(),"-c".into(),source.display().to_string(),"-o".into(),obj.display().to_string()]);let bytes=fs::read(&obj).unwrap();let text=text_section(&bytes);if backend=="native"{assert_eq!(text,fs::read(dir.join("native.bin")).unwrap());}let dis=run(&dir,"disassemble","llvm-objdump",&["-d".into(),"--x86-asm-syntax=intel".into(),obj.display().to_string()]);fs::write(dir.join("disassembly.txt"),&dis).unwrap();let dis=String::from_utf8(dis).unwrap();for line in dis.lines().filter(|l|l.split_once(':').is_some_and(|(a,_)|a.trim().chars().all(|c|c.is_ascii_hexdigit()))){let words:Vec<_>=line.split_whitespace().collect();assert!(!words.iter().any(|w|["call","callq","ldmxcsr","stmxcsr","addss","mulss","subss","divss","comiss","ucomiss","cvtsi2ss","cvtss2si","addps","mulps","divps","subps"].contains(w)),"forbidden leaf {line}");}let object_audit=queries::audit_object(&bytes,&dis).unwrap();assert!(object_audit.maximum_stack_bytes<4096);fs::write(dir.join("object-audit.txt"),format!("instructions={} maximum_stack={} runtime_functions={}\n",object_audit.instructions,object_audit.maximum_stack_bytes,object_audit.runtime_functions)).unwrap();let mut corrupt=bytes.clone();let sym= u32::from_le_bytes(bytes[8..12].try_into().unwrap())as usize;let count=u32::from_le_bytes(bytes[12..16].try_into().unwrap())as usize;let mut at=0;let mut rejected=0;
 while at<count{let pos=sym+at*18;if bytes[pos+16]==2{let ty=u16::from_le_bytes(bytes[pos+14..pos+16].try_into().unwrap());if ty==32{let value=u32::from_le_bytes(bytes[pos+8..pos+12].try_into().unwrap());corrupt[pos+8..pos+12].copy_from_slice(&(value+1).to_le_bytes());assert!(queries::audit_object(&corrupt,&dis).is_err());rejected+=1;corrupt=bytes.clone();corrupt[pos+14]=0;assert!(queries::audit_object(&corrupt,&dis).is_err());rejected+=1;corrupt=bytes.clone();}else if ty==0{let section=u16::from_le_bytes(bytes[pos+12..pos+14].try_into().unwrap())as usize;let sec=20+(section-1)*40;corrupt[sec+39]|=0x80;assert!(queries::audit_object(&corrupt,&dis).is_err());rejected+=1;corrupt=bytes.clone();let raw=u32::from_le_bytes(bytes[sec+20..sec+24].try_into().unwrap())as usize;corrupt[raw]^=1;assert!(queries::audit_object(&corrupt,&dis).is_err());rejected+=1;corrupt=bytes.clone();}}at+=1+bytes[pos+17]as usize;}
 let sections=u16::from_le_bytes(bytes[2..4].try_into().unwrap())as usize;for i in 0..sections{let sec=20+i*40;if &bytes[sec..sec+8]==b".xdata\0\0"{let raw=u32::from_le_bytes(bytes[sec+20..sec+24].try_into().unwrap())as usize;corrupt[raw+5]^=1;assert!(queries::audit_object(&corrupt,&dis).is_err());rejected+=1;}}
 for i in 0..sections{let sec=20+i*40;if &bytes[sec..sec+8]==b".text\0\0\0"{let count=u16::from_le_bytes(bytes[sec+32..sec+34].try_into().unwrap())as usize;let rel=u32::from_le_bytes(bytes[sec+24..sec+28].try_into().unwrap())as usize;for at in 0..count{corrupt=bytes.clone();corrupt[rel+at*10+8]^=1;assert!(queries::audit_object(&corrupt,&dis).is_err());rejected+=1;}}}
 fs::write(dir.join("object-rejections.txt"),format!("{rejected}\n")).unwrap();
 let unwind=run(&dir,"unwind-object","llvm-readobj",&["--unwind".into(),obj.display().to_string()]);fs::write(dir.join("unwind.txt"),unwind).unwrap();let host=Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/v001_queries/probe.c");let host_obj=dir.join("host.obj");run(&dir,"compile-host","clang",&["--target=x86_64-pc-windows-msvc".into(),"-march=x86-64".into(),"-O0".into(),"-ffreestanding".into(),"-fno-builtin".into(),"-fno-stack-protector".into(),"-mno-incremental-linker-compatible".into(),"-c".into(),host.display().to_string(),"-o".into(),host_obj.display().to_string()]);let kernel=std::env::var("C034_KERNEL32_LIB").expect("root-pinned host support");let exe=dir.join("probe.exe");run(&dir,"link-probe","lld-link",&["/nodefaultlib".into(),"/machine:x64".into(),"/subsystem:console".into(),"/entry:leaf_probe_entry".into(),"/timestamp:0".into(),format!("/out:{}",exe.display()),host_obj.display().to_string(),obj.display().to_string(),kernel]);let result=Command::new(&exe).output().unwrap();fs::write(dir.join("probe.stdout"),&result.stdout).unwrap();fs::write(dir.join("probe.stderr"),&result.stderr).unwrap();assert!(result.status.success(),"probe exited {:?}: {}",result.status.code(),String::from_utf8_lossy(&result.stderr));let lines=String::from_utf8(result.stdout).unwrap();assert_eq!(lines.lines().count(),280);for line in lines.lines(){let fields:Vec<_>=line.split('|').collect();assert_eq!(fields.len(),15);assert_eq!(fields[0],"C034");assert_eq!(fields[5],"1");assert_eq!(fields[6],"1");assert_eq!(fields[3],fields[7]);assert_eq!(fields[3],fields[8]);}}

#[test]fn native_query_actual_guard_and_raw_transport_probe(){probe("native",3)}

#[test]fn llvm_o0_query_actual_guard_and_raw_transport_probe(){probe("llvm",0)}

#[test]fn llvm_o3_query_actual_guard_and_raw_transport_probe(){probe("llvm",3)}

