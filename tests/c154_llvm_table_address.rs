//! Pure offline checks of retained, provenance-bound bytes. No linker or DLL loads.
use musicalqcompiler::llvm_table_audit::{audit_linked, audit_object};
use musicalqlang::{ir::Program, table_resource::{audit_object_bytes, sha256}};
use std::{fs, io::Write, path::PathBuf};
const SOURCE: &str = include_str!("fixtures/c154/clamp.aud");
const OBJECT: &[u8] = include_bytes!("fixtures/c154/clamp.coff");
const IMAGE: &[u8] = include_bytes!("fixtures/c154/clamp.pe");
const MAP: &str = include_str!("fixtures/c154/clamp.map");
fn program() -> Program { musicalqlang::compile(SOURCE, Some("D6Clamp")).unwrap() }
fn u32_at(b:&[u8],at:usize)->u32 {u32::from_le_bytes(b[at..at+4].try_into().unwrap())}
fn put(b:&mut[u8],at:usize,value:u32){b[at..at+4].copy_from_slice(&value.to_le_bytes());}
fn retain(name:&str,object:&[u8],image:&[u8],map:&str,result:&str) {
    // Explicit artifact roots make each campaign fresh; ordinary regression runs stay in memory.
    if let Some(root)=std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT") {
        let dir=PathBuf::from(root).join("c154-controls").join(name);
        fs::create_dir_all(dir.parent().unwrap()).unwrap(); fs::create_dir(&dir).unwrap();
        for (file,data) in [("input.coff",object),("input.pe",image),("input.map",map.as_bytes()),("result.txt",result.as_bytes())] {
            let mut f=fs::OpenOptions::new().write(true).create_new(true).open(dir.join(file)).unwrap();
            f.write_all(data).unwrap();f.sync_all().unwrap();
        }
    }
}
fn rejected(name:&str,object:&[u8],image:&[u8],map:&str,expected:&str) {
    let error=audit_linked(&program(),object,image,map).unwrap_err();
    retain(name,object,image,map,&error);
    assert!(error.contains(expected),"{name}: expected {expected:?}, got {error:?}");
    println!("CONTROL {name}: {error}");
}
#[test]
fn exact_retained_tuple_is_admitted_offline() {
    assert_eq!(sha256(SOURCE.as_bytes()),"d2c980f5b0085cc5fd45da609289cf7b1792269c0d097167df6204165f94b38c");
    assert_eq!(sha256(IMAGE),"70c67596c6e4247d12f2d7868b28bc93afc2af87bd40094b106767d648e13201");
    assert_eq!(sha256(MAP.as_bytes()),"c86ba2537d02bb257e42f59ec1c423c3075d67098988f60c642741cc46ea3729");
    let p=program(); let object=audit_object(&p,OBJECT).unwrap(); let linked=audit_linked(&p,OBJECT,IMAGE,MAP).unwrap();
    assert_eq!((linked.image_base(),linked.text_rva(),linked.text_bytes()),(0x180000000,0x1000,1759));
    assert_eq!((linked.table_rva(),linked.table_bytes(),linked.displacement_rva(),linked.rip_end_rva()),(0x2004,12,0x1698,0x169c));
    assert_eq!((linked.function_count(),linked.runtime_function_count()),(6,6));
    let facts=format!("{object:#?}\n{linked:#?}\n");retain("accepted",OBJECT,IMAGE,MAP,&facts);println!("{facts}");
}
#[test]
fn altered_object_address_chains_fail_at_their_checks() {
    let raw=0x154;
    // The existing language COFF resource audit still accepts these code-only
    // changes: retained storage words alone cannot establish an effective address.
    for (name,at,value) in [("scale-two",0x6a1,0x51),("scale-eight",0x6a1,0xd1),
        ("wider-read",0x69c,0xf2),("table-store",0x69f,0x11),
        ("unsupported-self-move-width",0x68f,0x4d),("wrong-index-spill",0x672,0x74),
        ("signed-lower-changed",0x67f,0x4f),("increment-clamped-index",0x6a4,0xc2)] {
        let mut object=OBJECT.to_vec();assert_ne!(object[raw+at],value);object[raw+at]=value;
        audit_object_bytes(&object,&program().tables).unwrap();
        rejected(name,&object,IMAGE,MAP,"kernel");
    }
    let mut object=OBJECT.to_vec();object[raw+0x683]=3;object[raw+0x68a]=3;
    rejected("upper-three",&object,IMAGE,MAP,"upper");
    let mut object=OBJECT.to_vec();object[raw+0x683]=1;object[raw+0x68a]=1;
    rejected("upper-one",&object,IMAGE,MAP,"upper");
    let mut object=OBJECT.to_vec();put(&mut object,raw+0x698,4);
    rejected("object-addend-four",&object,IMAGE,MAP,"addend");
    let mut object=OBJECT.to_vec();put(&mut object,0x833+4,0); // defined .text symbol, not resource
    rejected("wrong-relocation-symbol",&object,IMAGE,MAP,"relocation");
    let mut object=OBJECT.to_vec();put(&mut object,0x97a+23*18+8,4);
    rejected("wrong-symbol-offset",&object,IMAGE,MAP,"symbol");
}
#[test]
fn object_resource_extent_and_permissions_are_required() {
    let table_header=20+5*40;
    let mut object=OBJECT.to_vec();put(&mut object,table_header+16,8);
    rejected("short-object-resource",&object,IMAGE,MAP,"resource");
    for (name,flag) in [("writable-object-resource",0x8000_0000),("executable-object-resource",0x2000_0000)] {
        let mut object=OBJECT.to_vec();let flags=u32_at(&object,table_header+36);put(&mut object,table_header+36,flags|flag);
        rejected(name,&object,IMAGE,MAP,"resource");
    }
}
#[test]
fn linked_displacement_and_map_identity_are_required() {
    for (name,delta) in [("linked-target-plus-four",4i32),("linked-target-adjacent-fltused",-4)] {
        let mut image=IMAGE.to_vec();let old=u32_at(&image,0x400+0x698) as i32;put(&mut image,0x400+0x698,old.wrapping_add(delta) as u32);
        assert_eq!(&image[0xc04..0xc10],&IMAGE[0xc04..0xc10]);
        rejected(name,OBJECT,&image,MAP,"displacement");
    }
    let map=MAP.replace("0002:00000004       aud_table_0                0000000180002004", "0002:00000008       aud_table_0                0000000180002008");assert_ne!(map,MAP);
    rejected("wrong-map-static-location",OBJECT,IMAGE,&map,"map");
    let map=MAP.replace("public-llvm.obj","other.obj");
    rejected("wrong-map-input",OBJECT,IMAGE,&map,"map");
    let map=format!("{MAP}\n 0002:00000004       aud_table_0                0000000180002004     public-llvm.obj\n");
    rejected("duplicate-map-static",OBJECT,IMAGE,&map,"map");
}
#[test]
fn linked_resource_extent_and_permissions_are_required() {
    let pe=u32_at(IMAGE,0x3c) as usize;
    let table=pe+24+u16::from_le_bytes(IMAGE[pe+20..pe+22].try_into().unwrap()) as usize;
    let rdata=table+40;
    let mut image=IMAGE.to_vec();put(&mut image,rdata+8,12); // backed bytes remain; virtual resource ends too early
    rejected("short-virtual-resource",OBJECT,&image,MAP,"extent");
    for (name,flag) in [("writable-image-resource",0x8000_0000),("executable-image-resource",0x2000_0000)] {
        let mut image=IMAGE.to_vec();let flags=u32_at(&image,rdata+36);put(&mut image,rdata+36,flags|flag);
        rejected(name,OBJECT,&image,MAP,if flag==0x2000_0000 {"executable"} else {"writ"});
    }
}
#[test]
fn unsupported_source_profiles_and_extra_code_are_refused() {
    for source in [SOURCE.replace("-2.0","-3.0"),SOURCE.replace("D6Clamp","Different"),SOURCE.replace("n + 1","n + 2")] {
        let p=musicalqlang::compile(&source,None).unwrap(); assert!(audit_object(&p,OBJECT).is_err());
    }
    let mut object=OBJECT.to_vec();object[0x154+0x65b]=0x90;
    rejected("unknown-wrapper-instruction",&object,IMAGE,MAP,"profile");
    let mut image=IMAGE.to_vec();image[0x400+0x65b]=0x90;
    rejected("unjoined-image-code",OBJECT,&image,MAP,"code");
}
