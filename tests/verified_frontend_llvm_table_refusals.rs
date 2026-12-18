use musicalqlang::ir::HostTimeFields;
use musicalqcompiler::{llvm_table_audit, LANGUAGE_REVISION};

const REFUSAL: &str = "unsupported compiler feature: host time; no backend fallback";

#[test]
fn c154_llvm_table_address_refuses_declared_host_time_with_the_exact_artifact() {
    assert_eq!(LANGUAGE_REVISION, "92a9a07c04f36af034839e90415157a72ad70714");
    let mut program = musicalqlang::compile(include_str!("fixtures/c154/clamp.aud"), Some("D6Clamp")).unwrap();
    program.host_time = HostTimeFields::from_bits(1);
    program.verify().unwrap();
    let object = include_bytes!("fixtures/c154/clamp.coff");
    let image = include_bytes!("fixtures/c154/clamp.pe");
    let map = include_str!("fixtures/c154/clamp.map");
    let object_result = llvm_table_audit::audit_object(&program, object);
    let linked_result = llvm_table_audit::audit_linked(&program, object, image, map);
    assert_eq!((object_result.unwrap_err().as_str(), linked_result.unwrap_err().as_str()), (REFUSAL, REFUSAL));
}

#[test]
fn c175_llvm_table_o3_refuses_declared_host_time_with_the_exact_artifact() {
    assert_eq!(LANGUAGE_REVISION, "92a9a07c04f36af034839e90415157a72ad70714");
    let mut program = musicalqlang::compile(include_str!("fixtures/c154/clamp.aud"), Some("D6Clamp")).unwrap();
    program.host_time = HostTimeFields::from_bits(1);
    program.verify().unwrap();
    let object = include_bytes!("../src/profiles/c175_llvm_table_o3_coff.bin");
    let image = include_bytes!("fixtures/c175/public-llvm.dll.bin");
    let map = include_str!("fixtures/c175/public-llvm.map");
    let object_result = llvm_table_audit::audit_object_o3(&program, object);
    let linked_result = llvm_table_audit::audit_linked_o3(&program, object, image, map);
    assert_eq!((object_result.unwrap_err().as_str(), linked_result.unwrap_err().as_str()), (REFUSAL, REFUSAL));
}

#[test]
fn c176_llvm_table_wrap_o3_refuses_declared_host_time_with_the_exact_artifact() {
    assert_eq!(LANGUAGE_REVISION, "92a9a07c04f36af034839e90415157a72ad70714");
    let mut program = musicalqlang::compile(include_str!("../docs/development/C176/wrap.aud"), Some("D6Wrap")).unwrap();
    program.host_time = HostTimeFields::from_bits(1);
    program.verify().unwrap();
    let object = include_bytes!("../src/profiles/c176_llvm_table_wrap_o3_coff.bin");
    let image = include_bytes!("fixtures/c176/wrap.pe");
    let map = include_str!("fixtures/c176/wrap.map");
    let object_result = llvm_table_audit::audit_wrapped_object_o3(&program, object);
    let linked_result = llvm_table_audit::audit_wrapped_linked_o3(&program, object, image, map);
    assert_eq!((object_result.unwrap_err().as_str(), linked_result.unwrap_err().as_str()), (REFUSAL, REFUSAL));
}

#[test]
fn c177_llvm_table_lerp_o3_refuses_declared_host_time_with_the_exact_artifact() {
    assert_eq!(LANGUAGE_REVISION, "92a9a07c04f36af034839e90415157a72ad70714");
    let mut program = musicalqlang::compile(include_str!("../docs/development/C177/lerp.aud"), Some("D6Lerp")).unwrap();
    program.host_time = HostTimeFields::from_bits(1);
    program.verify().unwrap();
    let object = include_bytes!("../src/profiles/c177_llvm_table_lerp_o3_coff.bin");
    let image = include_bytes!("fixtures/c177/lerp.pe");
    let map = include_str!("fixtures/c177/lerp.map");
    let object_result = llvm_table_audit::audit_lerp_object_o3(&program, object);
    let linked_result = llvm_table_audit::audit_lerp_linked_o3(&program, object, image, map);
    assert_eq!((object_result.unwrap_err().as_str(), linked_result.unwrap_err().as_str()), (REFUSAL, REFUSAL));
}

#[test]
fn c178_llvm_table_cycle_o3_refuses_declared_host_time_with_the_exact_artifact() {
    assert_eq!(LANGUAGE_REVISION, "92a9a07c04f36af034839e90415157a72ad70714");
    let mut program = musicalqlang::compile(include_str!("../docs/development/C178/cycle.aud"), Some("D6Cycle")).unwrap();
    program.host_time = HostTimeFields::from_bits(1);
    program.verify().unwrap();
    let object = include_bytes!("../src/profiles/c178_llvm_table_cycle_o3_coff.bin");
    let image = include_bytes!("fixtures/c178/cycle.pe");
    let map = include_str!("fixtures/c178/cycle.map");
    let object_result = llvm_table_audit::audit_cycle_object_o3(&program, object);
    let linked_result = llvm_table_audit::audit_cycle_linked_o3(&program, object, image, map);
    assert_eq!((object_result.unwrap_err().as_str(), linked_result.unwrap_err().as_str()), (REFUSAL, REFUSAL));
}

#[test]
fn c179_llvm_table_lanes_o3_refuses_declared_host_time_with_the_exact_artifact() {
    assert_eq!(LANGUAGE_REVISION, "92a9a07c04f36af034839e90415157a72ad70714");
    let mut program = musicalqlang::compile(include_str!("../docs/development/C179/lane_wrap.aud"), Some("D6LaneWrap")).unwrap();
    program.host_time = HostTimeFields::from_bits(1);
    program.verify().unwrap();
    let object = include_bytes!("../src/profiles/c179_llvm_table_lanes_o3_coff.bin");
    let image = include_bytes!("fixtures/c179/lane_wrap.pe");
    let map = include_str!("fixtures/c179/lane_wrap.map");
    let object_result = llvm_table_audit::audit_lanes_object_o3(&program, object);
    let linked_result = llvm_table_audit::audit_lanes_linked_o3(&program, object, image, map);
    let expected = "LLVM table object rejected: lane source/voice profile";
    assert_eq!((object_result.unwrap_err().as_str(), linked_result.unwrap_err().as_str()), (expected, expected));
}

#[test]
fn c180_llvm_table_event_o3_refuses_declared_host_time_with_the_exact_artifact() {
    assert_eq!(LANGUAGE_REVISION, "92a9a07c04f36af034839e90415157a72ad70714");
    let mut program = musicalqlang::compile(include_str!("../docs/development/C180/event_cycle.aud"), Some("D6EventCycle")).unwrap();
    program.host_time = HostTimeFields::from_bits(1);
    program.verify().unwrap();
    let object = include_bytes!("../src/profiles/c180_llvm_table_event_o3_coff.bin");
    let image = include_bytes!("fixtures/c180/event_cycle.pe");
    let map = include_str!("fixtures/c180/event_cycle.map");
    let object_result = llvm_table_audit::audit_event_cycle_object_o3(&program, object);
    let linked_result = llvm_table_audit::audit_event_cycle_linked_o3(&program, object, image, map);
    assert_eq!((object_result.unwrap_err().as_str(), linked_result.unwrap_err().as_str()), (REFUSAL, REFUSAL));
}

