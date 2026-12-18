use super::{check_canaries, counted, guarded_context, mxcsr, set_mxcsr, BlockV1, Loaded, Plan, Restore, CANARY};
use musicalqcompiler::module;
use musicalqlang::table_resource::sha256;
use std::{fs::{self, File}, io::{BufWriter, Write}, path::{Path, PathBuf}, ptr, slice};

const LEFT: [i32; 16] = [
    i32::MIN, -2147483520, -16777216, -65536, -255, -33, -3, -1, 0, 1, 3, 127, 255, 65535, 16777216, 2147483520,
];
const RIGHT: [i32; 23] = [
    i32::MIN, -2147483520, -129, -65, -64, -63, -33, -32, -31, -1, 0, 1,
    7, 15, 30, 31, 32, 33, 63, 64, 65, 127, 2147483520,
];

fn state_words(left: i32, right: i32) -> [u32; 10] {
    let shift = right as u32 & 31;
    [left.wrapping_abs(), !left, left.min(right), left.max(right), left & right,
        left | right, left ^ right, left.wrapping_shl(shift), left.wrapping_shr(shift),
        ((left as u32) >> shift) as i32].map(|value| value as u32)
}

#[test]
#[ignore = "requires exact C423 integer images and a bounded native launch"]
fn c424_integer_native_paths_match_counts_and_full_context() {
    let manifest = PathBuf::from(std::env::var_os("MUSICALQ_C424_MANIFEST").unwrap());
    let out = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap());
    verify_integer_images(&manifest, &out, 2);
}

pub(super) fn verify_integer_images(manifest: &Path, out: &Path, image_count: usize) {
    let program = musicalqlang::compile(include_str!("../../docs/development/C422/scalar-integer.aud"), None).unwrap();
    let plan = Plan::lower(&program).unwrap();
    let mut report = BufWriter::new(File::create_new(out.join("observations.csv")).unwrap());
    writeln!(report, "opt,caller,entry,a,b,output,abs,not,min,max,and,or,xor,shl,sar,shr").unwrap();
    let mut rows = 0;
    for line in fs::read_to_string(manifest).unwrap().lines() {
        let [opt,image,hash]: [&str; 3] = line.split('\t').collect::<Vec<_>>().try_into().unwrap();
        assert!(opt == "0" || opt == "3");
        let image = PathBuf::from(image);
        assert_eq!(sha256(&fs::read(&image).unwrap()), hash);
        assert_eq!(fs::read(image.with_extension("plan")).unwrap(), plan.dump().as_bytes());
        let loaded = unsafe { Loaded::open(&image) };
        let descriptor = module::descriptor(&plan).unwrap();
        assert_eq!(unsafe { slice::from_raw_parts((loaded.query)(),descriptor.len()) }, descriptor);
        for caller in [0x1f80,0x7fe5] {
            let _restore = Restore(mxcsr());
            unsafe { set_mxcsr(caller) };
            for a in LEFT {
                for b in RIGHT {
                    let input = a as f32;
                    let parameter = [b as f32];
                    assert_eq!((input as i32,parameter[0] as i32),(a,b));
                    let expected = state_words(a,b);
                    for entry in ["tick","block"] {
                        let mut context = guarded_context(&plan);
                        let data = unsafe { context.as_mut_ptr().add(2) };
                        let output = if entry == "tick" {
                            let (value,ops) = counted(|| unsafe {
                                (loaded.tick)(data,parameter.as_ptr(),input,48000.0)
                            });
                            assert_eq!(ops,[0;3]);
                            value.to_bits()
                        } else {
                            let mut output = [f32::from_bits(CANARY);3];
                            let block = BlockV1 { input:&input,output:unsafe { output.as_mut_ptr().add(1) },
                                frames:1,sample_rate:48000.0 };
                            let (_,ops) = counted(|| unsafe { (loaded.process)(data,parameter.as_ptr(),&block) });
                            assert_eq!(ops,[0;3]);
                            assert_eq!([output[0].to_bits(),output[2].to_bits()],[CANARY;2]);
                            output[1].to_bits()
                        };
                        assert_eq!(mxcsr(),caller);
                        assert_eq!(&context[2..12],&expected);
                        check_canaries(&context,&plan);
                        write!(report,"{opt},{caller},{entry},{a},{b},{output}").unwrap();
                        for word in &context[2..12] {
                            write!(report,",{word}").unwrap();
                        }
                        writeln!(report).unwrap();
                        rows += 1;
                    }
                }
            }
            let mut context = guarded_context(&plan);
            let initial = context.clone();
            let context_ptr = unsafe { context.as_mut_ptr().add(2) };
            let parameter = [-33.0f32];
            let empty = BlockV1 { input:ptr::null(),output:ptr::null_mut(),frames:0,sample_rate:48000.0 };
            let (_,ops) = counted(|| unsafe { (loaded.process)(context_ptr,parameter.as_ptr(),&empty) });
            assert_eq!(ops,[0;3]);
            assert_eq!(mxcsr(),caller);
            assert_eq!(context,initial);
            let mut samples = vec![f32::from_bits(CANARY);4098];
            for (frame,sample) in samples[1..4097].iter_mut().enumerate() {
                *sample = LEFT[frame%LEFT.len()] as f32;
            }
            let data = unsafe { samples.as_mut_ptr().add(1) };
            let block = BlockV1 { input:data,output:data,frames:4096,sample_rate:48000.0 };
            let (_,ops) = counted(|| unsafe { (loaded.process)(context_ptr,parameter.as_ptr(),&block) });
            assert_eq!(ops,[0;3]);
            assert_eq!(mxcsr(),caller);
            check_canaries(&context,&plan);
            assert_eq!([samples[0].to_bits(),samples[4097].to_bits()],[CANARY;2]);
            assert_eq!(&context[2..12], &state_words(LEFT[4095%LEFT.len()],-33));
            let mut pcm = BufWriter::new(File::create_new(out.join(format!("wide-{opt}-{caller}.pcm"))).unwrap());
            for sample in &samples[1..4097] {
                pcm.write_all(&sample.to_bits().to_le_bytes()).unwrap();
            }
            pcm.flush().unwrap();
        }
    }
    assert_eq!(rows, 4 * LEFT.len() * RIGHT.len() * image_count);
    report.flush().unwrap();
    let blocks = if image_count == 2 { "four" } else { "two" };
    println!("{rows} raw integer traces and {blocks} full in-place blocks");
}
