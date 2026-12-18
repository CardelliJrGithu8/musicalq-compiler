use crate::{
    agent_check::{object, Writer},
    ir::{HostTimeField, Program, Type, MAX_CHANNELS, MAX_PARAMS},
    source_modules::DependencyReport,
};

fn array(values: impl Iterator<Item = String>) -> String {
    format!("[{}]", values.collect::<Vec<_>>().join(","))
}

#[cfg(test)]
#[path = "../tools/json.rs"]
mod test_json;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{Node, Op, Rate, SampleAddress, SampleBankShape, ScratchSlot, Value};
    use test_json::Json;

    fn plain() -> Program {
        crate::compile("processor Main { output y: sample; process { y=0.0; } }", None).unwrap()
    }

    fn scratch(name: &str, capacity: u32) -> ScratchSlot {
        ScratchSlot { name: format!("Main.{name}"), owner: "Main".into(), capacity, span: Default::default() }
    }

    fn inspect(case: &str, program: &Program) -> Json {
        let (text, truncated) = describe_version(program, None, 3);
        assert!(!truncated);
        println!("J011_V3 {case} {text}");
        Json::parse(&text).unwrap()
    }

    fn member<'a>(json: &'a Json, name: &str) -> &'a Json {
        json.get(name).unwrap_or_else(|| panic!("missing {name}"))
    }

    fn selected(json: &Json) -> &Json {
        member(member(json, "capabilities"), "selected_native_shape_supported")
    }

    #[test]
    fn shared_v3_describes_both_requirements_and_refuses_mixed_native_families() {
        use crate::backend::{Backend, HostTimeBackend, Llvm, LlvmPerFrame, SampleBankBackend, ScratchBackend};
        use crate::ir::HostTimeFields;
        use crate::rate_profile::NativeRateProfile;

        for (resources, sample, owned) in [("mixed_sample", true, false), ("mixed_scratch", false, true), ("mixed_all", true, true)] {
            let mut program = plain();
            program.host_time = HostTimeFields::from_bits(1);
            let tempo = program.nodes.len();
            program.nodes.push(Node { op: Op::HostTime(HostTimeField::Tempo), ty: Type::F32,
                rate: Rate::Sample, span: Default::default(), owner: None });
            program.outputs[0].node = tempo;
            if sample {
                program.sample_bank = SampleBankShape::new(1, 1);
            }
            if owned {
                program.scratch.push(scratch("hold", 12));
            }
            program.verify().unwrap();
            program.eliminate_dead().unwrap();
            let json = inspect(resources, &program);
            assert_eq!(selected(&json), &Json::Bool(false));
            assert_eq!(member(member(&json, "host_time"), "field_mask").number(), Some(1.0));
            let requirement = member(&json, "resources");
            assert_eq!(member(requirement, "sample_bank") != &Json::Null, sample);
            assert_eq!(member(requirement, "scratch") != &Json::Null, owned);

            let dir = std::env::temp_dir().join(format!("mq-joint-v3-{}-{resources}", std::process::id()));
            let narrow = HostTimeBackend { hoisted: true };
            assert!(Llvm.build(&program, &dir, "mixed", 3, true).is_err());
            assert!(LlvmPerFrame.build(&program, &dir, "mixed", 3, true).is_err());
            assert!(Llvm.with_rate_profile(NativeRateProfile::Vst3WideV1).build(&program, &dir, "mixed", 3, true).is_err());
            assert!(narrow.build_admitted(&program, &dir, "mixed", 3).is_err());
            assert!(narrow.build_admitted_for_rate_profile(&program, &dir, "mixed", 3, NativeRateProfile::Vst3WideV1).is_err());
            assert!(SampleBankBackend { hoisted: true }.build_admitted(&program, &dir, "mixed", 3).is_err());
            assert!(ScratchBackend { hoisted: true }.build_admitted(&program, &dir, "mixed", 3).is_err());
            assert!(!dir.exists());
        }
    }

    #[test]
    fn overlong_semantic_names_are_null_with_explicit_truncation() {
        let mut program=crate::compile("processor Main{input x:sample;output y:sample;process{y=x;}}",None).unwrap();
        program.inputs[0]="a".repeat(4097);
        let (json,truncated)=describe(&program,None);
        assert!(truncated);
        assert!(json.contains("\"inputs\":[{\"index\":0,\"name\":null,\"type\":\"f32\"}]"));
        assert!(!json.contains(&"a".repeat(4096)));
    }

    #[test]
    fn j011_v3_preserves_the_declared_bank_after_dead_read_removal() {
        let mut program = plain();
        program.sample_bank = SampleBankShape::new(2, 3);
        let index = program.nodes.len();
        program.nodes.push(Node { op: Op::Constant(Value::I32(-3)), ty: Type::I32, rate: Rate::Constant, span: Default::default(), owner: None });
        program.nodes.push(Node { op: Op::SampleRead { lane: 1, index, address: SampleAddress::Wrap }, ty: Type::F32,
            rate: Rate::Sample, span: Default::default(), owner: None });
        program.verify().unwrap();
        assert_eq!(program.eliminate_dead().unwrap(), 2);
        let json = inspect("sample", &program);
        assert_eq!(selected(&json), &Json::Bool(true));
        let resources = member(&json, "resources");
        let bank = member(resources, "sample_bank");
        assert_eq!(member(resources, "native_route").text(), Some("sample_bank_events_v1"));
        assert_eq!(member(resources, "scratch"), &Json::Null);
        assert_eq!(member(bank, "query_export").text(), Some("aud_query_sample_bank_v1"));
        assert_eq!(member(bank, "process_export").text(), Some("aud_process_sample_bank_events_v1"));
        assert_eq!(member(bank, "index_domain").text(), Some("recorded_source_frames"));
        assert_eq!(member(bank, "address_modes").array().iter().map(Json::text).collect::<Vec<_>>(), [Some("clamp"), Some("wrap")]);
        let query = member(bank, "shape_query");
        let keys = ["version", "bytes", "lane_count", "format_code", "sample_stride_bytes", "index_domain_code", "address_mask", "reserved"];
        for (key, word) in keys.into_iter().zip(program.sample_bank.unwrap().query_words()) {
            assert_eq!(member(query, key).number(), Some(f64::from(word)));
        }
        for version in [1, 2] {
            let older = Json::parse(&describe_version(&program, None, version).0).unwrap();
            assert!(older.get("resources").is_none());
            assert!(older.get("host_time").is_none());
        }
    }

    #[test]
    fn j011_v3_orders_owned_scratch_and_distinguishes_the_combined_route() {
        let mut program = plain();
        program.scratch = vec![scratch("first", 5), scratch("second", 11)];
        let alone = inspect("scratch", &program);
        assert_eq!(selected(&alone), &Json::Bool(true));
        let scratch_only = member(&alone, "resources");
        assert_eq!(member(scratch_only, "native_route").text(), Some("owned_scratch"));
        assert_eq!(member(scratch_only, "sample_bank"), &Json::Null);
        program.sample_bank = SampleBankShape::new(1, 2);
        let combined = inspect("combined", &program);
        assert_eq!(selected(&combined), &Json::Bool(true));
        let combined = member(&combined, "resources");
        assert_eq!(member(combined, "native_route").text(), Some("sample_bank_events_v1"));
        assert_eq!(member(member(combined, "sample_bank"), "address_modes").array(), [Json::Text("wrap".into())]);
        let scratch = member(combined, "scratch");
        assert_eq!(member(scratch_only, "scratch"), scratch);
        assert_eq!(member(scratch, "read_phase").text(), Some("tick_entry"));
        assert_eq!(member(scratch, "write_phase").text(), Some("tick_end"));
        let slots = member(scratch, "slots").array();
        assert_eq!(slots.len(), 2);
        for (index, (slot, name, capacity)) in [( &slots[0], "Main.first", 5.), (&slots[1], "Main.second", 11.)].into_iter().enumerate() {
            assert_eq!(member(slot, "index").number(), Some(index as f64));
            assert_eq!(member(slot, "name").text(), Some(name));
            assert_eq!(member(slot, "owner").text(), Some("Main"));
            assert_eq!(member(slot, "capacity_words").number(), Some(capacity));
        }
    }

    #[test]
    fn j011_v3_source_view_remains_unverified_and_refuses_an_invalid_native_shape() {
        let mut program = plain();
        let ordinary = inspect("ordinary", &program);
        assert_eq!(member(&ordinary, "resources"), &Json::Null);
        assert_eq!(member(&ordinary, "host_time"), &Json::Null);
        program.scratch.push(scratch("invalid", 0));
        let invalid = inspect("invalid_shape", &program);
        assert_eq!(selected(&invalid), &Json::Bool(false));
        let flags = member(&invalid, "capabilities");
        for flag in ["actual_native_build_verified", "realtime_verified", "device_or_daw_verified", "cross_platform_verified"] {
            assert_eq!(member(flags, flag), &Json::Bool(false));
        }
    }

    #[test]
    fn j011_v3_preserves_the_old_truncation_envelope_for_long_resource_names() {
        let mut program = plain();
        program.scratch.push(scratch(&"a".repeat(4097), 8));
        let (text, truncated) = describe_version(&program, None, 3);
        assert!(truncated);
        assert!(!text.contains(&"a".repeat(4096)));
        let json = Json::parse(&text).unwrap();
        let slot = &member(member(member(&json, "resources"), "scratch"), "slots").array()[0];
        assert_eq!(member(slot, "name"), &Json::Null);
        assert_eq!(member(slot, "owner").text(), Some("Main"));
    }

    #[test]
    fn j002_v3_declares_host_time_fields_types_and_the_exact_wire_query() {
        use crate::ir::{HostTimeFields, Node, Op, Rate};
        let mut program = crate::compile("processor Main { output y: sample; process { y=0.0; } }", None).unwrap();
        program.host_time = HostTimeFields::from_bits(0xb4);
        program.nodes.push(Node { op: Op::HostTime(HostTimeField::Generation), ty: Type::I32, rate: Rate::Sample,
            span: Default::default(), owner: None });
        assert_eq!(program.eliminate_dead().unwrap(), 1);
        let (text, truncated) = describe_version(&program, None, 3);
        assert!(!truncated);
        let json = test_json::Json::parse(&text).unwrap();
        let context = json.get("host_time").unwrap();
        assert_eq!(context.get("query_export").unwrap().text(), Some("aud_query_host_time_v1"));
        assert_eq!(context.get("process_export").unwrap().text(), Some("aud_process_host_time_events_v1"));
        let mut fields = context.get("fields").unwrap().array().iter();
        for (name, kind, bit) in [("playing", "bool", "2"), ("beat", "i32", "4"), ("beat_phase", "f32", "5"), ("generation", "i32", "7")] {
            let field = fields.next().unwrap();
            assert_eq!(field.get("name").unwrap().text(), Some(name));
            assert_eq!(field.get("type").unwrap().text(), Some(kind));
            assert_eq!(field.get("rate").unwrap().text(), Some("sample"));
            assert_eq!(field.get("mask_bit"), Some(&test_json::Json::parse(bit).unwrap()));
        }
        assert!(fields.next().is_none());
        let wire = context.get("wire").unwrap();
        let keys = ["query_version", "query_bytes", "row_bytes", "row_alignment", "field_mask", "allowed_row_flags", "projection_revision", "maximum_frames"];
        for (key, expected) in keys.into_iter().zip([1, 32, 20, 4, 180, 15, 1, 4096]) {
            let subject = if key == "field_mask" { context } else { wire };
            assert_eq!(subject.get(key), Some(&test_json::Json::parse(&expected.to_string()).unwrap()));
        }
        let caps = json.get("capabilities").unwrap();
        assert_eq!(caps.get("selected_native_shape_supported"), Some(&test_json::Json::Bool(true)));
        for key in ["actual_native_build_verified", "realtime_verified", "device_or_daw_verified", "cross_platform_verified"] {
            assert_eq!(caps.get(key), Some(&test_json::Json::Bool(false)));
        }
        assert!(test_json::Json::parse(&describe_version(&program, None, 2).0).unwrap().get("host_time").is_none());
        program.nodes.push(Node { op: Op::HostTime(HostTimeField::Tempo), ty: Type::F32, rate: Rate::Sample,
            span: Default::default(), owner: None });
        let invalid = test_json::Json::parse(&describe_version(&program, None, 3).0).unwrap();
        assert_eq!(invalid.get("capabilities").unwrap().get("selected_native_shape_supported"), Some(&test_json::Json::Bool(false)));
    }
}

fn kind(ty: Type) -> String {
    format!("\"{}\"", match ty { Type::F32 => "f32", Type::I32 => "i32", Type::Bool => "bool" })
}

fn resources(program: &Program, writer: &mut Writer) -> String {
    if program.sample_bank.is_none() && program.scratch.is_empty() {
        return "null".into();
    }

    let (route, sample_bank) = if let Some(shape) = program.sample_bank {
        let [revision, bytes, lanes, format, stride, domain, addresses, reserved] = shape.query_words();
        let query = object(vec![
            ("version", revision.to_string()), ("bytes", bytes.to_string()), ("lane_count", lanes.to_string()),
            ("format_code", format.to_string()), ("sample_stride_bytes", stride.to_string()),
            ("index_domain_code", domain.to_string()), ("address_mask", addresses.to_string()), ("reserved", reserved.to_string()),
        ]);
        let modes = array([(1, "clamp"), (2, "wrap")].into_iter()
            .filter(|(bit, _)| addresses & bit != 0).map(|(_, name)| writer.string(name)));
        let mut fields = vec![
            ("ownership", writer.string("prepared_host_lease")), ("word_type", kind(Type::F32)),
            ("index_type", kind(Type::I32)), ("format", writer.string("planar_f32")),
            ("index_domain", writer.string("recorded_source_frames")),
            ("maximum_frame_count", i32::MAX.to_string()), ("address_modes", modes),
            ("query_export", writer.string("aud_query_sample_bank_v1")),
            ("process_export", writer.string("aud_process_sample_bank_events_v1")), ("shape_query", query),
        ];
        if !program.sample_lanes.is_empty() {
            fields.push(("source_lanes", array(program.sample_lanes.iter().map(|lane| writer.exact_optional(Some(lane))))));
        }
        ("sample_bank_events_v1", object(fields))
    } else {
        ("owned_scratch", "null".into())
    };

    let scratch = if program.scratch.is_empty() {
        "null".into()
    } else {
        let slots = array(program.scratch.iter().enumerate().map(|(index, slot)| object(vec![
            ("index", index.to_string()), ("name", writer.exact_optional(Some(&slot.name))),
            ("owner", writer.exact_optional(Some(&slot.owner))), ("capacity_words", slot.capacity.to_string()),
        ])));
        object(vec![
            ("ownership", writer.string("native_instance")), ("word_type", kind(Type::F32)), ("index_type", kind(Type::I32)),
            ("rate", writer.string("sample")), ("address_mode", writer.string("clamp")),
            ("read_phase", writer.string("tick_entry")), ("write_phase", writer.string("tick_end")),
            ("maximum_writes_per_slot_per_tick", "1".into()), ("prepare_and_reset_word_bits", "0".into()),
            ("slots", slots),
        ])
    };
    object(vec![("native_route", writer.string(route)), ("sample_bank", sample_bank), ("scratch", scratch)])
}

fn host_time(program: &Program, writer: &mut Writer) -> String {
    let declared = program.host_time;
    if declared.bits() == 0 {
        return "null".into();
    }
    let [version, query_bytes, row_bytes, row_alignment, mask, allowed_flags, projection_revision, max_frames] =
        crate::backend::host_time_query_words(declared.bits());
    let fields = array(HostTimeField::ALL.into_iter().filter(|&field| declared.contains(field)).map(|field| object(vec![
        ("name", writer.string(field.name())), ("type", kind(field.ty())),
        ("mask_bit", (field as u8).to_string()), ("rate", "\"sample\"".into()),
    ])));
    object(vec![
        ("query_export", writer.string(crate::backend::HOST_TIME_EXPORTS[5])),
        ("process_export", writer.string(crate::backend::HOST_TIME_EXPORTS[6])),
        ("field_mask", mask.to_string()), ("fields", fields),
        ("wire", object(vec![
            ("query_version", version.to_string()), ("query_bytes", query_bytes.to_string()),
            ("row_bytes", row_bytes.to_string()), ("row_alignment", row_alignment.to_string()),
            ("allowed_row_flags", allowed_flags.to_string()), ("projection_revision", projection_revision.to_string()),
            ("maximum_frames", max_frames.to_string()),
        ])),
    ])
}

pub(crate) fn describe(program: &Program, dependencies: Option<&DependencyReport>) -> (String, bool) {
    describe_version(program, dependencies, 1)
}

pub(crate) fn describe_version(program: &Program, dependencies: Option<&DependencyReport>, version: u8) -> (String, bool) {
    let mut writer = Writer::default();
    let inputs = array(program.inputs.iter().enumerate().map(|(index, name)| object(vec![
        ("index", index.to_string()), ("name", writer.exact_optional(Some(name))), ("type", kind(Type::F32)),
    ])));
    let outputs = array(program.outputs.iter().enumerate().map(|(index, output)| object(vec![
        ("index", index.to_string()), ("name", writer.exact_optional(Some(&output.name))), ("type", kind(program.nodes[output.node].ty)),
    ])));
    let parameters = array(program.params.iter().enumerate().map(|(index, parameter)| {
        let info = program.param_info.get(&index);
        let range = info.and_then(|info| info.range).map(|(low, high)| object(vec![
            ("low_f32_bits", low.to_bits().to_string()), ("high_f32_bits", high.to_bits().to_string()),
        ])).unwrap_or_else(|| "null".into());
        let labels = array(info.into_iter().flat_map(|info| &info.labels).map(|label| writer.exact_optional(Some(label))));
        object(vec![
            ("index", index.to_string()),
            ("name", writer.exact_optional(Some(&parameter.name))),
            ("owner", writer.exact_optional(Some(&parameter.owner))),
            ("type", kind(parameter.initial.ty())),
            ("default_bits", parameter.initial.bits().to_string()),
            ("id", info.and_then(|info| info.id).map(|id| id.to_string()).unwrap_or_else(|| "null".into())),
            ("range", range),
            ("taper", format!("\"{}\"", if info.is_some_and(|info| info.log) { "log" } else { "linear" })),
            ("steps", info.and_then(|info| info.steps).map(|steps| steps.to_string()).unwrap_or_else(|| "null".into())),
            ("labels", labels),
            ("unit", writer.exact_optional(info.and_then(|info| info.unit.as_deref()))),
            ("title", writer.exact_optional(info.and_then(|info| info.title.as_deref()))),
        ])
    }));
    let dependencies = dependencies.map(|report| {
        let units = array(report.units.iter().map(|unit| {
            let imports = array(unit.imports.iter().map(|import| object(vec![
                ("alias", writer.exact_optional(Some(&import.alias))),
                ("target_id", writer.exact_optional(Some(&import.target_id))),
            ])));
            object(vec![
                ("module_id", writer.exact_optional(Some(&unit.id))),
                ("compile_ordinal", unit.compile_ordinal.to_string()),
                ("byte_length", unit.raw_bytes.to_string()),
                ("sha256", writer.string(&unit.raw_sha256)),
                ("imports", imports),
            ])
        }));
        object(vec![
            ("version", writer.exact_optional(Some(&report.version))),
            ("root_id", writer.exact_optional(Some(&report.root_id))),
            ("entry_module_id", writer.exact_optional(Some(&report.entry_module_id))),
            ("entry_local_processor_name", writer.exact_optional(Some(&report.entry_local_processor_name))),
            ("normalized_graph_sha256", writer.string(&report.normalized_graph_sha256)),
            ("raw_graph_sha256", writer.string(&report.raw_graph_sha256)),
            ("units", units),
        ])
    }).unwrap_or_else(|| "null".into());
    let voice_completion = program.has_voice_completion();
    let selected_shape_supported = !voice_completion && match version {
        1 => program.mono(),
        3 => crate::backend::selected_source_shape_supported(program),
        _ => crate::backend::native_shape_supported(program),
    };
    let capabilities = object(vec![
        ("view", "\"selected_source_interface\"".into()),
        ("ordered_channel_ir", "true".into()),
        ("native_mono_only", (version == 1).to_string()),
        ("native_multichannel", (version >= 2).to_string()),
        ("selected_native_shape_supported", selected_shape_supported.to_string()),
        ("actual_native_build_verified", "false".into()),
        ("completion_present", program.completion.is_some().to_string()),
        ("target", "\"x86_64-pc-windows-msvc\"".into()),
        ("maximum_source_channels", MAX_CHANNELS.to_string()),
        ("maximum_parameters", MAX_PARAMS.to_string()),
        ("realtime_verified", "false".into()),
        ("device_or_daw_verified", "false".into()),
        ("cross_platform_verified", "false".into()),
    ]);
    let mut fields = vec![("inputs", inputs), ("outputs", outputs), ("parameters", parameters),
        ("dependencies", dependencies), ("capabilities", capabilities)];
    if version == 3 {
        fields.push(("host_time", host_time(program, &mut writer)));
        fields.push(("resources", resources(program, &mut writer)));
    }
    if voice_completion {
        let members = array(program.voices.iter().flat_map(|group| {
            group.voices.iter().enumerate().filter_map(move |(member, voice)| {
                voice.completion.as_ref().map(|completion| (group, member, voice, completion))
            })
        }).map(|(group, member, voice, completion)| object(vec![
            ("group", writer.exact_optional(Some(&group.name))),
            ("member", member.to_string()),
            ("owner", writer.exact_optional(Some(&voice.owner))),
            ("on_parameter", completion.on_parameter.to_string()),
            ("off_parameter", completion.off_parameter.to_string()),
            ("rest_gates_report", voice.rest.is_some().to_string()),
        ])));
        fields.push(("voice_completion", object(vec![
            ("view", "\"selected_source_observations\"".into()),
            ("members", members),
        ])));
    }
    (object(fields), writer.truncated)
}
