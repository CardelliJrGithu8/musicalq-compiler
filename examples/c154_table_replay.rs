//! Explicit offline admission, then separately released canonical-language-host replay.
//! Neither command constructs, links, patches or loads changed control copies.
use musicalqcompiler::{llvm_table_audit, public::{self, Storage}, Result, LANGUAGE_REVISION};
use musicalqlang::{host::Module, table_resource::sha256};
use std::{collections::BTreeSet, env, fs::{self, File, OpenOptions}, io::{Read, Write}, path::{Component, Path, PathBuf}};
const SOURCE:&str=include_str!("../tests/fixtures/c154/clamp.aud");
const MANIFEST:&str="construction-manifest.tsv";
const SELF_SOURCE:&[u8]=include_bytes!("c154_table_replay.rs");
const EXPECTED:[u32;5]=[0x8000_0000,0x8000_0000,0x3f00_0000,0xc000_0000,0xc000_0000];
fn save(path:&Path,data:&[u8])->Result<()> {
    let mut f=OpenOptions::new().write(true).create_new(true).open(path).map_err(|e|e.to_string())?;
    f.write_all(data).and_then(|_|f.sync_all()).map_err(|e|e.to_string())
}
fn read(path:&Path)->Result<Vec<u8>> {fs::read(path).map_err(|e|e.to_string())}
fn need(ok:bool,message:&str)->Result<()> {if ok {Ok(())} else {Err(message.into())}}
fn digest(value:&str)->Result<()> {need(value.len()==64&&value.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)),"expected full lowercase SHA-256")}
fn visit(root:&Path,dir:&Path,names:&mut BTreeSet<String>)->Result<()> {
    let meta=fs::symlink_metadata(dir).map_err(|e|e.to_string())?;
    need(!meta.file_type().is_symlink(),"packet indirection refused")?;
    #[cfg(windows)] {use std::os::windows::fs::MetadataExt;need(meta.file_attributes()&0x400==0,"packet reparse point refused")?;}
    if meta.is_dir() {for entry in fs::read_dir(dir).map_err(|e|e.to_string())? {visit(root,&entry.map_err(|e|e.to_string())?.path(),names)?;}}
    else {need(meta.is_file(),"unsupported packet entry")?;let rel=dir.strip_prefix(root).map_err(|e|e.to_string())?.to_str().ok_or("nonUTF8 packet path")?.replace('\\',"/");need(names.insert(rel),"duplicate packet path")?;}
    Ok(())
}
fn verify_packet(root:&Path,expected:&str)->Result<Vec<u8>> {
    digest(expected)?;let raw=read(&root.join(MANIFEST))?;need(sha256(&raw)==expected,"construction manifest digest differs")?;
    let text=std::str::from_utf8(&raw).map_err(|e|e.to_string())?;let mut lines=text.lines();
    need(lines.next()==Some("c154-table-construction-files-v1"),"construction manifest schema")?;
    need(lines.next()==Some(format!("root\t{}",root.display()).as_str()),"construction manifest root")?;
    need(lines.next()==Some(format!("frontend\t{LANGUAGE_REVISION}").as_str()),"construction manifest frontend")?;
    let mut listed=BTreeSet::new();
    for line in lines {
        let fields:Vec<_>=line.split('\t').collect();need(fields.len()==4&&fields[0]=="file","manifest row syntax")?;
        let path=Path::new(fields[1]);need(!fields[1].contains(['\\','\r','\n'])&&path.components().all(|v|matches!(v,Component::Normal(_))),"manifest relative path")?;
        need(fields[1]!=MANIFEST&&listed.insert(fields[1].to_string()),"manifest duplicate/self path")?;digest(fields[3])?;
        let size=fields[2].parse::<usize>().map_err(|e|e.to_string())?;let bytes=read(&root.join(path))?;
        need(bytes.len()==size&&sha256(&bytes)==fields[3],"packet file size/digest differs")?;
    }
    let mut actual=BTreeSet::new();visit(root,root,&mut actual)?;need(actual.remove(MANIFEST)&&actual==listed,"packet file inventory differs")?;
    Ok(raw)
}
fn lock_image(path:&Path)->Result<File> {
    #[cfg(windows)] {use std::os::windows::fs::OpenOptionsExt;OpenOptions::new().read(true).share_mode(1).open(path).map_err(|e|e.to_string())}
    #[cfg(not(windows))] {let _=path;Err("C154 replay requires Windows file-share locking".into())}
}
fn mxcsr()->u32 {let mut value=0;unsafe {std::arch::asm!("stmxcsr [{p}]",p=in(reg)&mut value,options(nostack,preserves_flags));}value}
fn set_mxcsr(value:u32) {unsafe {std::arch::asm!("ldmxcsr [{p}]",p=in(reg)&value,options(nostack));}}
struct Restore(u32);impl Drop for Restore {fn drop(&mut self){set_mxcsr(self.0);}}
fn run(args:&[String],out:&Path)->Result<()> {
    let mode=&args[1];need((mode=="admit"&&args.len()==5)||(mode=="replay"&&args.len()==7),"use admit OUT PACKET MANIFEST_SHA or replay OUT PACKET MANIFEST_SHA ADMISSION RECEIPT_SHA")?;
    let root=fs::canonicalize(&args[3]).map_err(|e|e.to_string())?;
    need(!out.starts_with(&root)&&!root.starts_with(out),"output and retained packet must not overlap")?;
    let image_path=root.join("map-link/public-llvm.dll");let mut image_file=lock_image(&image_path)?;
    // The held handle denies all later write/delete opens through admission/load/run.
    let mut image=Vec::new();image_file.read_to_end(&mut image).map_err(|e|e.to_string())?;
    let manifest=verify_packet(&root,&args[4])?;
    need(read(&root.join("source.aud"))?==SOURCE.as_bytes(),"source bytes differ from D6 profile")?;
    let program=musicalqlang::compile(SOURCE,Some("D6Clamp")).map_err(|e|e.to_string())?;
    let plan=public::lower_with_storage(&program,Storage::Ssa)?;let layout=public::Layout::new_ssa(&program,&plan)?;
    let object=read(&root.join("factory/public-llvm.obj"))?;
    let map=String::from_utf8(read(&root.join("map-link/public-llvm.map"))?).map_err(|e|e.to_string())?;
    need(image==read(&image_path)?&&image==read(&root.join("factory/public-llvm.dll"))?,"locked mapped image/factory bytes differ")?;
    let facts=llvm_table_audit::audit_linked(&program,&object,&image,&map)?;
    let receipt=format!("c154-exact-llvm-table-address-admission-v1\nfrontend\t{LANGUAGE_REVISION}\nmanifest\t{}\nsource\t{}\nobject\t{}\nimage\t{}\nmap\t{}\nstate_bytes\t{}\nfingerprint\t{}\nfacts\t{facts:?}\n",args[4],sha256(SOURCE.as_bytes()),sha256(&object),sha256(&image),sha256(map.as_bytes()),layout.state_bytes,layout.fingerprint);
    save(&out.join("admission.tsv"),receipt.as_bytes())?;save(&out.join("source-manifest.tsv"),&manifest)?;
    save(&out.join("helper-source.rs"),SELF_SOURCE)?;
    let exe=fs::canonicalize(env::current_exe().map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    save(&out.join("helper-binding.tsv"),format!("path\t{}\nsha256\t{}\nsource_sha256\t{}\nmode\t{mode}\n",exe.display(),sha256(&read(&exe)?),sha256(SELF_SOURCE)).as_bytes())?;
    if mode=="admit" {println!("offline-address-admission {}",sha256(receipt.as_bytes()));return Ok(());}
    digest(&args[6])?;let approved=read(Path::new(&args[5]))?;
    need(sha256(&approved)==args[6]&&approved==receipt.as_bytes(),"externally bound admission receipt differs")?;
    save(&out.join("approved-admission.tsv"),&approved)?;
    // No load/query/prepare/process is reachable before both the offline audit
    // and externally bound admission receipt checks have completed.
    let mut runtime=OpenOptions::new().write(true).create_new(true).open(out.join("runtime.tsv")).map_err(|e|e.to_string())?;
    runtime.write_all(b"c154-canonical-language-host-replay-v1\n").and_then(|_|runtime.sync_all()).map_err(|e|e.to_string())?;
    let module=unsafe {Module::load(&image_path)?};let requirements=module.requirements();
    need(requirements.state_bytes==20&&requirements.input_count==0&&requirements.output_count==1&&requirements.parameter_count==0&&module.event_requirements().is_none(),"canonical host requirements differ")?;
    let restore=Restore(mxcsr());let mut timelines=0;
    for mode in [0x1f80u32,0x9fc0,0x9fe5] {set_mxcsr(mode);
        for chunks in [&[5usize][..],&[1,1,1,1,1],&[2,3],&[0,1,0,2,2]] {
            let prepared=module.instance(48000.0,5);
            writeln!(runtime,"lifecycle\t{mode:08x}\t{chunks:?}\tinitial\tok={}\terror={:?}",prepared.is_ok(),prepared.as_ref().err()).map_err(|e|e.to_string())?;runtime.sync_all().map_err(|e|e.to_string())?;
            let mut instance=prepared?;need(mxcsr()==mode,"prepare caller MXCSR")?;
            instance.check_identity(&program,&image_path)?;
            for pass in ["initial","reset","reprepare"] {
                let lifecycle=if pass=="reset" {instance.reset()} else if pass=="reprepare" {instance.prepare(48000.0,5)} else {0};
                writeln!(runtime,"lifecycle\t{mode:08x}\t{chunks:?}\t{pass}\tstatus={lifecycle}\tmxcsr={:08x}\tstate={:08x?}",mxcsr(),instance.state_bits()).map_err(|e|e.to_string())?;runtime.sync_all().map_err(|e|e.to_string())?;
                need(lifecycle==0,"reset/reprepare status")?;
                let initial=[public::MAGIC,5,48000.0f32.to_bits(),layout.fingerprint,u32::MAX];
                need(instance.state_bits()==initial,"initial/reset/reprepare complete state")?;need(mxcsr()==mode,"reset/reprepare caller MXCSR")?;
                let mut output=[f32::from_bits(0x7fc0_1545);5];let mut at=0usize;
                for count in chunks {
                    let before=instance.state_bits().to_vec();let before_output=output.map(f32::to_bits);let status=instance.process(None,&mut output[at..at+count]);
                    writeln!(runtime,"block\t{mode:08x}\t{chunks:?}\t{pass}\t{at}\t{count}\tstatus={status}\tmxcsr={:08x}\toutput={:08x?}\tstate={:08x?}",mxcsr(),output.map(f32::to_bits),instance.state_bits()).map_err(|e|e.to_string())?;
                    runtime.sync_all().map_err(|e|e.to_string())?;need(status==0,"process status")?;
                    need(mxcsr()==mode,"process caller MXCSR")?;
                    if *count==0 {need(instance.state_bits()==before&&output.map(f32::to_bits)==before_output,"zero-frame state/output mutation")?;}
                    at+=count;
                    let mut expected=initial;expected[4]=(at as u32).wrapping_sub(1);
                    need(instance.state_bits()==expected,"block complete state differs")?;
                }
                need(at==5&&output.map(f32::to_bits)==EXPECTED,"literal source-derived output differs")?;
                writeln!(runtime,"timeline\t{mode:08x}\t{chunks:?}\t{pass}\t{:08x?}\t{:08x?}",output.map(f32::to_bits),instance.state_bits()).map_err(|e|e.to_string())?;runtime.sync_all().map_err(|e|e.to_string())?;
                timelines+=1;
            }
            drop(instance);writeln!(runtime,"lifecycle\t{mode:08x}\t{chunks:?}\trelease\tmxcsr={:08x}",mxcsr()).map_err(|e|e.to_string())?;runtime.sync_all().map_err(|e|e.to_string())?;need(mxcsr()==mode,"release caller MXCSR")?;
        }
    }
    drop(restore);drop(module);
    need(verify_packet(&root,&args[4])?==manifest&&read(&image_path)?==image,"post-run retained packet changed")?;
    drop(image_file);
    println!("canonical-host-replay timelines={timelines} samples={} literal-word-matches",timelines*5);Ok(())
}
fn main() {
    let args:Vec<String>=env::args().collect();
    if args.len()<3 {eprintln!("use admit/replay FRESH_OUT PACKET MANIFEST_SHA [ADMISSION RECEIPT_SHA]");std::process::exit(1);}
    let output=PathBuf::from(&args[2]);
    // Resolve the existing parent before creating anything: a fresh child of
    // the retained packet must fail before it can add unmanifested evidence.
    let resolved=(||->Result<PathBuf>{
        need(args.len()>=5,"missing packet/manifest arguments")?;
        let packet=fs::canonicalize(&args[3]).map_err(|e|e.to_string())?;
        let parent=output.parent().filter(|p|!p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let candidate=fs::canonicalize(parent).map_err(|e|e.to_string())?.join(output.file_name().ok_or("output needs a final normal name")?);
        need(!candidate.starts_with(&packet)&&!packet.starts_with(&candidate),"output and retained packet must not overlap")?;Ok(candidate)
    })();
    let out=match resolved {Ok(path)=>path,Err(error)=>{eprintln!("{error}");std::process::exit(1);}};
    if let Err(error)=fs::create_dir(&out) {eprintln!("fresh output required: {error}");std::process::exit(1);}
    let result=run(&args,&out);let terminal=match &result {Ok(())=>"success\n".to_string(),Err(e)=>format!("FAILED: {e}\n")};
    let saved=save(&out.join("terminal.txt"),terminal.as_bytes());
    if let Err(error)=result.and(saved) {eprintln!("{error}");std::process::exit(1);}
}
