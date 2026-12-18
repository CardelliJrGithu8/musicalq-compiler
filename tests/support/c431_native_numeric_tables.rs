use super::{counted, mxcsr, set_mxcsr, ExecutionMode, Instance, Loaded, ParameterEvent, Plan, ProcessError, Restore, CANARY};
use musicalqcompiler::{reference::Evaluator, table_audit};
use musicalqlang::table_resource::sha256;
use std::{fs::{self, File}, io::{BufWriter, Write}, path::PathBuf};

const FRAMES: usize = 5128;
const INPUTS: [u32; 26] = [
    0, 0x80000000, 1, 0x80000001, 0x00800000, 0x80800000, 0x3f000000, 0xbf000000,
    0x3f800000, 0xbf800000, 0x3fc00000, 0xbfc00000, 0x40100000, 0x41000000,
    0x417fffff, 0x41800000, 0x427fffff, 0x42800000, 0x4effffff, 0x4f000000,
    0xcf000000, 0xcf000001, 0x7f800000, 0xff800000, 0x7fc00021, 0xff800001,
];

#[test]
#[ignore = "requires exact C430 numeric table image and bounded native launch"]
fn c431_numeric_table_factory_matches_all_four_reads() {
    let source = include_str!("../../docs/development/C430/numeric-tables.aud");
    let program = musicalqlang::compile(source, None).unwrap();
    let plan = Plan::lower(&program).unwrap();
    let manifest = PathBuf::from(std::env::var_os("MUSICALQ_C431_MANIFEST").unwrap());
    let output = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap());
    let manifest = fs::read_to_string(manifest).unwrap();
    let [path, expected_hash]: [&str; 2] = manifest.trim_end().split('\t').collect::<Vec<_>>().try_into().unwrap();
    let image = PathBuf::from(path);
    let bytes = fs::read(&image).unwrap();
    assert_eq!(sha256(&bytes), expected_hash);
    assert_eq!(fs::read(image.with_extension("plan")).unwrap(), plan.dump().as_bytes());
    let object = fs::read(image.with_extension("obj")).unwrap();
    let map = fs::read_to_string(image.with_extension("map")).unwrap();
    let linked = table_audit::audit_linked(&plan,&object,&bytes,&map).unwrap();
    assert_eq!(linked.resources.len(),2);
    assert_eq!(linked.sites.len(),8);
    let raw = unsafe { Loaded::open(&image) };
    for (region, expected) in linked.resources.iter().zip(&plan.tables) {
        assert_eq!(unsafe { raw.words(region.rva,expected.len()) },*expected);
    }
    let input: Vec<_> = (0..FRAMES).map(|frame| f32::from_bits(INPUTS[frame%INPUTS.len()])).collect();
    let mut reference = Evaluator::new(&plan);
    let expected: Vec<_> = input.iter().map(|sample| reference.tick(&plan,*sample,48000.0).to_bits()).collect();
    let final_state = (FRAMES as i32-7) as u32;
    assert_eq!(reference.state()[0].to_bits(),final_state);
    let mut report = BufWriter::new(File::create_new(output.join("observations.csv")).unwrap());
    writeln!(report,"mode,partition,alias,frames,calls,step").unwrap();
    let canary = f32::from_bits(CANARY);
    for (mode_name,mode) in [("tick",ExecutionMode::Tick),("block",ExecutionMode::Block)] {
        for (name,partition,caller) in [("wide",&[4096usize][..],0x1f80),("split",&[1,63,257,4096,17][..],0x7fe5)] {
            for alias in [false,true] {
                let mut instance = unsafe { Instance::load(&image,&plan,48000.0) }.unwrap();
                instance.set_execution_mode(mode);
                let _restore = Restore(mxcsr());
                unsafe { set_mxcsr(caller) };
                let mut pcm = vec![canary;FRAMES+2];
                if alias {
                    pcm[1..FRAMES+1].copy_from_slice(&input);
                }
                let mut frame = 0;
                let mut calls = 0;
                while frame < FRAMES {
                    let end = (frame+partition[calls%partition.len()]).min(FRAMES);
                    let out = &mut pcm[frame+1..end+1];
                    let (value, ops) = counted(|| {
                        if alias { instance.process_in_place(out,&[]) }
                        else { instance.process(&input[frame..end],out) }
                    });
                    assert_eq!(value,Ok(()));
                    assert_eq!(ops,[0;3]);
                    assert_eq!(mxcsr(),caller);
                    frame = end;
                    calls += 1;
                }
                assert_eq!(pcm[0].to_bits(),CANARY);
                assert_eq!(pcm[FRAMES+1].to_bits(),CANARY);
                assert_eq!(instance.state(),&[final_state]);
                for (result, expected) in pcm[1..FRAMES+1].iter().zip(&expected) {
                    assert_eq!(result.to_bits(),*expected);
                }
                let mut refused = input[..4096].to_vec();
                let late = [ParameterEvent { offset:4095,parameter:u32::MAX,value:0.0 }];
                let (value,ops) = counted(|| instance.process_in_place(&mut refused,&late));
                assert_eq!(value,Err(ProcessError::InvalidEvents));
                assert_eq!(ops,[0;3]);
                assert_eq!(instance.state(),&[final_state]);
                assert!(refused.iter().zip(&input).all(|(after,before)| after.to_bits()==before.to_bits()));
                assert_eq!(mxcsr(),caller);
                let (empty,ops) = counted(|| instance.process(&[],&mut []));
                assert_eq!(empty,Ok(()));
                assert_eq!(ops,[0;3]);
                assert_eq!(instance.state(),&[final_state]);
                assert_eq!(mxcsr(),caller);
                let mut out = BufWriter::new(File::create_new(output.join(format!("{mode_name}-{name}-{alias}.pcm"))).unwrap());
                for result in &pcm[1..FRAMES+1] { out.write_all(&result.to_bits().to_le_bytes()).unwrap(); }
                out.flush().unwrap();
                writeln!(report,"{mode_name},{name},{alias},{FRAMES},{calls},{final_state}").unwrap();
                instance.reset();
                assert_eq!(instance.state(),&[(-7i32) as u32]);
                let mut first = [canary];
                assert_eq!(instance.process(&input[..1],&mut first),Ok(()));
                assert_eq!(first[0].to_bits(),expected[0]);
                assert_eq!(mxcsr(),caller);
            }
        }
    }
    for (region, expected) in linked.resources.iter().zip(&plan.tables) {
        assert_eq!(unsafe { raw.words(region.rva,expected.len()) },*expected);
    }
    report.flush().unwrap();
    println!("8 numeric table captures and both read-only resources");
}
