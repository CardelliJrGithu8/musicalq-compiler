use super::{check_canaries, counted, guarded_context, mxcsr, set_mxcsr, BlockV1, Loaded, Plan, Restore, CANARY};
use musicalqcompiler::module;
use musicalqlang::{ir::{module_f32, module_sqrt, module_to_i32}, table_resource::sha256};
use std::{fs::{self, File}, io::{BufWriter, Write}, path::{Path, PathBuf}, ptr, slice};

const INPUTS: [u32; 34] = [
    0, 0x80000000, 1, 0x80000001, 0x007fffff, 0x807fffff, 0x00800000, 0x80800000,
    0x3effffff, 0x3f000000, 0x3f000001, 0x3f7fffff, 0x3f800000, 0x3f800001,
    0x3fbfffff, 0x3fc00000, 0x3fc00001, 0xbfc00000, 0x40000000, 0x407fffff,
    0x40800000, 0x40800001, 0xbf800000, 0x4effffff, 0x4f000000, 0xceffffff,
    0xcf000000, 0xcf000001, 0x7f7fffff, 0x7f800000, 0xff800000,
    0x7fc00021, 0xffc00045, 0x7f800001,
];
const BOUNDS: [u32; 10] = [
    0, 0x80000000, 1, 0x80000001, 0x3f000000, 0xbf800000, 0x7f800000,
    0xff800000, 0xffc00011, 0x7f800401,
];

fn expected(input: f32, bound: f32) -> (u32, [u32; 4]) {
    let _restore = Restore(mxcsr());
    (module_sqrt(input).to_bits(), [
        input.to_bits() & 0x7fff_ffff,
        module_f32("min", input, bound).to_bits(),
        module_f32("max", input, bound).to_bits(),
        module_to_i32(input) as u32,
    ])
}

#[test]
#[ignore = "requires exact C419 numeric images and a bounded native launch"]
fn c420_numeric_images_match_raw_words_and_wide_in_place() {
    let manifest = PathBuf::from(std::env::var_os("MUSICALQ_C420_MANIFEST").unwrap());
    let out = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap());
    verify_numeric_images(&manifest, &out, 2);
}

pub(super) fn verify_numeric_images(manifest: &Path, out: &Path, image_count: usize) {
    let program = musicalqlang::compile(include_str!("../../docs/development/C418/scalar-numeric.aud"), None).unwrap();
    let plan = Plan::lower(&program).unwrap();
    let mut report = BufWriter::new(File::create_new(out.join("observations.csv")).unwrap());
    writeln!(report, "opt,caller,entry,input,bound,output,abs,min,max,i32").unwrap();
    let mut rows = 0;
    for line in fs::read_to_string(manifest).unwrap().lines() {
        let [opt,image,digest]: [&str; 3] = line.split('\t').collect::<Vec<_>>().try_into().unwrap();
        assert!(opt == "0" || opt == "3");
        let image = PathBuf::from(image);
        assert_eq!(sha256(&fs::read(&image).unwrap()), digest);
        assert_eq!(fs::read(image.with_extension("plan")).unwrap(), plan.dump().as_bytes());
        let loaded = unsafe { Loaded::open(&image) };
        let descriptor = module::descriptor(&plan).unwrap();
        assert_eq!(unsafe { slice::from_raw_parts((loaded.query)(),descriptor.len()) }, descriptor);
        for caller in [0x1f80,0x7fe5] {
            let _restore = Restore(mxcsr());
            unsafe { set_mxcsr(caller) };
            for input_bits in INPUTS {
                for bound_bits in BOUNDS {
                    let input = f32::from_bits(input_bits);
                    let parameter = [f32::from_bits(bound_bits)];
                    let (sample,state) = expected(input,parameter[0]);
                    for entry in ["tick","block"] {
                        let mut context = guarded_context(&plan);
                        let context_ptr = unsafe { context.as_mut_ptr().add(2) };
                        let output = if entry == "tick" {
                            let (result, ops) = counted(|| unsafe {
                                (loaded.tick)(context_ptr,parameter.as_ptr(),input,48000.0)
                            });
                            assert_eq!(ops,[0;3]);
                            result.to_bits()
                        } else {
                            let mut output = [f32::from_bits(CANARY);3];
                            let block = BlockV1 { input: &input, output: unsafe { output.as_mut_ptr().add(1) },
                                frames:1, sample_rate:48000.0 };
                            let (_, ops) = counted(|| unsafe {
                                (loaded.process)(context_ptr,parameter.as_ptr(),&block)
                            });
                            assert_eq!(ops,[0;3]);
                            assert_eq!([output[0].to_bits(),output[2].to_bits()],[CANARY;2]);
                            output[1].to_bits()
                        };
                        assert_eq!(mxcsr(),caller);
                        assert_eq!(output,sample);
                        assert_eq!(&context[2..6],&state);
                        check_canaries(&context,&plan);
                        writeln!(report,"{opt},{caller},{entry},{input_bits},{bound_bits},{output},{},{},{},{}",
                            context[2],context[3],context[4],context[5]).unwrap();
                        rows += 1;
                    }
                }
            }
            let mut context = guarded_context(&plan);
            let initial = context.clone();
            let context_ptr = unsafe { context.as_mut_ptr().add(2) };
            let params = [0.5f32];
            let empty = BlockV1 { input:ptr::null(),output:ptr::null_mut(),frames:0,sample_rate:48000.0 };
            let (_, ops) = counted(|| unsafe { (loaded.process)(context_ptr,params.as_ptr(),&empty) });
            assert_eq!(ops,[0;3]);
            assert_eq!(mxcsr(),caller);
            assert_eq!(context,initial);
            let mut aliased = vec![f32::from_bits(CANARY);4098];
            for (i, slot) in aliased[1..4097].iter_mut().enumerate() {
                *slot = f32::from_bits(INPUTS[i % INPUTS.len()]);
            }
            let data = unsafe { aliased.as_mut_ptr().add(1) };
            let block = BlockV1 { input:data,output:data,frames:4096,sample_rate:48000.0 };
            let (_, ops) = counted(|| unsafe { (loaded.process)(context_ptr,params.as_ptr(),&block) });
            assert_eq!(ops,[0;3]);
            assert_eq!(mxcsr(),caller);
            assert_eq!([aliased[0].to_bits(),aliased[4097].to_bits()],[CANARY;2]);
            check_canaries(&context,&plan);
            assert_eq!(&context[2..6],&expected(f32::from_bits(INPUTS[4095 % INPUTS.len()]),params[0]).1);
            let path = out.join(format!("wide-{opt}-{caller}.pcm"));
            let mut words = BufWriter::new(File::create_new(path).unwrap());
            for (i, result) in aliased[1..4097].iter().enumerate() {
                let expected = module_sqrt(f32::from_bits(INPUTS[i % INPUTS.len()]));
                assert_eq!(result.to_bits(),expected.to_bits());
                words.write_all(&result.to_bits().to_le_bytes()).unwrap();
            }
            words.flush().unwrap();
        }
    }
    assert_eq!(rows, 4 * INPUTS.len() * BOUNDS.len() * image_count);
    report.flush().unwrap();
    let blocks = if image_count == 2 { "four" } else { "two" };
    println!("{rows} raw numeric traces and {blocks} 4096-frame in-place blocks");
}
