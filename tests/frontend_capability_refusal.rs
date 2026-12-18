use musicalqcompiler::plan::Plan;
use musicalqlang::{compile, ir::{HostTimeFields, SampleBankShape}};

#[test]
fn declared_host_time_without_a_read_requires_its_own_family() {
    let mut program = compile("processor Main { output y: sample; process { y = 0.25; } }", None).unwrap();
    let ordinary = Plan::lower(&program).unwrap().dump();
    program.host_time = HostTimeFields::from_bits(1);
    program.verify().unwrap();
    let error = Plan::lower_diagnostic(&program, "fixture.aud").unwrap_err();
    assert_eq!(error.code, "MQC-L0002");
    assert_eq!(error.message, "unsupported compiler feature: host time; no backend fallback");
    assert!(error.primary.is_none());
    program.host_time = HostTimeFields::default();
    assert_eq!(Plan::lower(&program).unwrap().dump(), ordinary);
}

#[test]
fn provisioned_sample_bank_without_names_or_reads_requires_its_own_family() {
    let mut program = compile("processor Main { output y: sample; process { y = 0.25; } }", None).unwrap();
    assert!(program.sample_lanes.is_empty());
    program.sample_bank = Some(SampleBankShape::new(1, 3).unwrap());
    program.verify().unwrap();
    let error = Plan::lower_diagnostic(&program, "fixture.aud").unwrap_err();
    assert_eq!(error.code, "MQC-L0002");
    assert_eq!(error.message, "unsupported compiler feature: sample banks; no backend fallback");
    assert!(error.primary.is_none());
}
