use super::*;

pub const RETIREMENT_ORDINARY_EXPORTS: [&str; 9] = [
    "aud_query",
    "aud_prepare",
    "aud_reset",
    "aud_release",
    "aud_set_param",
    "aud_process",
    "aud_completion_info_v1",
    "aud_completion_read_v1",
    "aud_process_until_completion_v1",
];
pub const RETIREMENT_EVENT_EXPORTS: [&str; 12] = [
    "aud_query",
    "aud_prepare",
    "aud_reset",
    "aud_release",
    "aud_set_param",
    "aud_process",
    "aud_query_events",
    "aud_process_events",
    "aud_completion_info_v1",
    "aud_completion_read_v1",
    "aud_process_until_completion_v1",
    "aud_process_events_until_completion_v1",
];
pub const STEREO_RETIREMENT_ORDINARY_EXPORTS: [&str; 9] = [
    "aud_query",
    "aud_prepare",
    "aud_reset",
    "aud_release",
    "aud_set_param",
    "aud_process_channels",
    "aud_completion_info_v1",
    "aud_completion_read_v1",
    "aud_process_channels_until_completion_v1",
];
pub const STEREO_RETIREMENT_EVENT_EXPORTS: [&str; 12] = [
    "aud_query",
    "aud_prepare",
    "aud_reset",
    "aud_release",
    "aud_set_param",
    "aud_process_channels",
    "aud_query_events",
    "aud_process_channels_events",
    "aud_completion_info_v1",
    "aud_completion_read_v1",
    "aud_process_channels_until_completion_v1",
    "aud_process_channels_events_until_completion_v1",
];

pub(crate) fn exports(mono: bool, events: bool) -> &'static [&'static str] {
    match (mono, events) {
        (true, false) => &RETIREMENT_ORDINARY_EXPORTS,
        (true, true) => &RETIREMENT_EVENT_EXPORTS,
        (false, false) => &STEREO_RETIREMENT_ORDINARY_EXPORTS,
        (false, true) => &STEREO_RETIREMENT_EVENT_EXPORTS,
    }
}

pub(crate) fn admit(program: &Program) -> std::result::Result<(), String> {
    if program.mono() {
        return admit_completion(program);
    }
    program.verify().map_err(|e| e.to_string())?;
    if program.host_time.bits() != 0 || program.sample_bank.is_some() || !program.scratch.is_empty() {
        return Err("stereo retirement cannot share the host-time, sample-bank or scratch process family".into());
    }
    if !program.inputs.is_empty() || program.outputs.len() != 2 {
        return Err("stereo retirement requires zero inputs and exactly two f32 outputs".into());
    }
    verify_completion_domain(program)?;
    layout_identity(program)?;
    Ok(())
}

pub(crate) fn binding(program: &Program) -> String {
    let mut binding = completion_binding(program);
    if !program.mono() {
        binding.push('\n');
        binding.push_str(&program.dump());
    }
    binding
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RetirementBackend {
    pub hoisted: bool,
    pub events: bool,
}

#[derive(Debug)]
pub struct RetirementAdmission {
    pub(crate) backend: RetirementBackend,
    pub(crate) scheduled: bool,
    pub(crate) ir: String,
    pub(crate) binding: String,
    pub(crate) image: Vec<u8>,
    pub(crate) metadata: Vec<u8>,
}

#[derive(Debug)]
pub struct RetirementBuild {
    pub artifacts: Artifacts,
    pub admission: RetirementAdmission,
}

impl CompletionBackend {
    pub fn with_retirement(self) -> RetirementBackend {
        RetirementBackend {
            hoisted: self.hoisted,
            events: self.events,
        }
    }
}

impl RetirementBackend {
    pub fn lower(&self, program: &Program) -> std::result::Result<String, String> {
        self.lower_binding(program, false)
    }
    pub(crate) fn lower_binding(&self, program: &Program, schedule: bool) -> std::result::Result<String, String> {
        admit(program)?;
        lower_admitted(program, Lowering { hoist: self.hoisted, events: self.events, skip: true, schedule })
    }
    pub fn build(
        &self,
        program: &Program,
        directory: &Path,
        name: &str,
        opt: u8,
    ) -> std::result::Result<RetirementBuild, String> {
        admit(program)?;
        check_artifact_name(name)?;
        if directory.exists() {
            return Err("retirement build requires a fresh output namespace".into());
        }
        let lowering = Lowering {
            hoist: self.hoisted,
            events: self.events,
            skip: true,
            schedule: false,
        };
        let (artifacts, scheduled) = state_schedule::build(lowering, program, directory, name, opt, NativeFamily::Retirement)?;
        let admission = RetirementAdmission {
            backend: *self,
            scheduled,
            ir: fs::read_to_string(&artifacts.ir).map_err(|e| e.to_string())?,
            binding: binding(program),
            image: fs::read(artifacts.library.as_ref().unwrap()).map_err(|e| e.to_string())?,
            metadata: fs::read(directory.join(format!("{name}.metadata.json")))
                .map_err(|e| e.to_string())?,
        };
        Ok(RetirementBuild {
            artifacts,
            admission,
        })
    }
}

pub(super) fn lower_admitted(
    program: &Program,
    lowering: Lowering,
) -> std::result::Result<String, String> {
    let mut text = lowering.lower_base(program, NativeRateProfile::NativeV1, NativeFamily::Retirement)?;
    let mut folded = program.clone();
    folded.fold_constants().map_err(|e| e.to_string())?;
    let identity = layout_identity(&folded)?;
    emit(&mut text, &folded, identity, false, None, lowering.schedule);
    if lowering.events {
        emit(&mut text, &folded, identity, true, None, lowering.schedule);
    }
    if (text.contains(OPAQUE_ASM) || text.contains("\"=r,0\"")) && !text.contains(OPAQUE_ATTRIBUTES)
    {
        writeln!(text, "\n{OPAQUE_ATTRIBUTES}").unwrap();
    }
    let text = share_opaque_constants(&text);
    let violations = fp_island_violations(&text);
    if !violations.is_empty() {
        return Err(format!(
            "retirement floating-point island check failed: {}",
            violations.join("; ")
        ));
    }
    Ok(text)
}

fn apart(text: &mut String, name: &str, left: &str, right: &str) {
    writeln!(text, "  %{name}_before = icmp ule i64 %{left}end, %{right}addr\n  %{name}_after = icmp ule i64 %{right}end, %{left}addr\n  %{name} = or i1 %{name}_before, %{name}_after").unwrap();
}

fn result(text: &mut String, values: [&str; 4], prefix: &str) {
    for (i, value) in values.iter().enumerate() {
        writeln!(text, "  %{prefix}{i} = getelementptr i32, ptr %result, i64 {i}\n  store i32 {value}, ptr %{prefix}{i}, align 4").unwrap();
    }
}

fn stereo_audio_checks(text: &mut String, protect_targets: bool) {
    range_check(text, "outputs", "outputs", 7, "16");
    text.push_str("  br i1 %outputsok, label %fetchplanes, label %badpointer\nfetchplanes:\n");
    let mut terms = Vec::new();
    for channel in 0..2 {
        writeln!(text, "  %outslot{channel} = getelementptr ptr, ptr %outputs, i64 {channel}\n  %outch{channel} = load volatile ptr, ptr %outslot{channel}, align 8").unwrap();
        let name = format!("o{channel}");
        range_check(text, &name, &format!("outch{channel}"), 3, "%audiobytes");
        apart(text, &format!("{name}_state_apart"), &name, "s");
        apart(text, &format!("{name}_result_apart"), &name, "r");
        terms.extend([
            format!("%{name}ok"),
            format!("%{name}_state_apart"),
            format!("%{name}_result_apart"),
        ]);
        if protect_targets {
            apart(text, &format!("{name}_targets_apart"), &name, "t");
            terms.push(format!("%{name}_targets_apart"));
        }
    }
    apart(text, "planes_apart", "o0", "o1");
    terms.push("%planes_apart".into());
    conjunction(text, "placement", &terms, "audio_ok");
}

pub(super) fn lower_group(
    mut text: String,
    program: &Program,
    reports: &[VoiceReportLayout],
    profile: NativeRateProfile,
) -> std::result::Result<String, String> {
    if reports.is_empty()
        || reports
            .windows(2)
            .any(|pair| pair[1].word_offset != pair[0].word_offset + 4)
    {
        return Err("voice retirement requires a contiguous admitted report layout".into());
    }
    let mut folded = program.clone();
    folded.fold_constants().map_err(|error| error.to_string())?;
    let identity = module_identity_for_rate_profile(&folded, profile)?;
    emit(&mut text, &folded, identity, true, Some(reports), false);
    if (text.contains(OPAQUE_ASM) || text.contains("\"=r,0\"")) && !text.contains(OPAQUE_ATTRIBUTES)
    {
        writeln!(text, "\n{OPAQUE_ATTRIBUTES}").unwrap();
    }
    let text = share_opaque_constants(&text);
    let violations = fp_island_violations(&text);
    if !violations.is_empty() {
        return Err(format!(
            "group retirement floating-point island check failed: {}",
            violations.join("; ")
        ));
    }
    Ok(text)
}

fn target_words(text: &mut String, name: &str) {
    writeln!(text, "  %{name}base = mul i64 %{name}row, 3").unwrap();
    for (index, field) in ["enable", "on", "off"].iter().enumerate() {
        writeln!(text, "  %{name}{field}word = add i64 %{name}base, {index}\n  %{name}{field}ptr = getelementptr i32, ptr %targets, i64 %{name}{field}word\n  %{name}{field} = load volatile i32, ptr %{name}{field}ptr, align 4").unwrap();
    }
}

fn group_target_scan(text: &mut String, rows: usize) {
    writeln!(text, "targetcount:\n  %targetcountok = icmp eq i32 %ntargets, {rows}\n  br i1 %targetcountok, label %targetplacement, label %badtargets\nbadtargets:\n  ret i32 5\ntargetplacement:").unwrap();
    range_check(text, "t", "targets", 3, &(12 * rows).to_string());
    apart(text, "targets_state_apart", "t", "s");
    apart(text, "targets_result_apart", "t", "r");
    text.push_str("  %targets_apart = and i1 %targets_state_apart, %targets_result_apart\n  %target_pointer_ok = and i1 %tok, %targets_apart\n  br i1 %target_pointer_ok, label %targetscan, label %badpointer\ntargetscan:\n  %scan_targetrow = phi i64 [ 0, %targetplacement ], [ %targetnext, %targetadvance ]\n");
    target_words(text, "scan_target");
    writeln!(text, "  %targetdisabled = icmp eq i32 %scan_targetenable, 0\n  %targetenabled = icmp eq i32 %scan_targetenable, 1\n  %targetwords = or i32 %scan_targeton, %scan_targetoff\n  %targetzero = icmp eq i32 %targetwords, 0\n  %targetempty = and i1 %targetdisabled, %targetzero\n  %targetrowok = or i1 %targetenabled, %targetempty\n  br i1 %targetrowok, label %targetadvance, label %badtargets\ntargetadvance:\n  %targetnext = add i64 %scan_targetrow, 1\n  %targetmore = icmp ult i64 %targetnext, {rows}\n  br i1 %targetmore, label %targetscan, label %eventcount").unwrap();
}

fn group_match(text: &mut String, first: usize, rows: usize) {
    text.push_str("  br label %matching\nmatching:\n  %match_targetrow = phi i64 [ 0, %applied ], [ %matchnext, %matchadvance ]\n");
    target_words(text, "match_target");
    writeln!(text, "  %matchoffset = shl i64 %match_targetrow, 2\n  %matchrecord = add i64 %matchoffset, {first}").unwrap();
    for (index, field) in ["valid", "complete", "on", "off"].iter().enumerate() {
        writeln!(text, "  %record{field}word = add i64 %matchrecord, {index}\n  %record{field}ptr = getelementptr i32, ptr %state, i64 %record{field}word\n  %record{field} = load i32, ptr %record{field}ptr, align 4").unwrap();
    }
    writeln!(text, "  %member_valid = icmp eq i32 %recordvalid, 1\n  %member_complete = icmp eq i32 %recordcomplete, 1\n  %report_complete = and i1 %member_valid, %member_complete\n  %enabled = icmp eq i32 %match_targetenable, 1\n  %member_eligible = and i1 %enabled, %report_complete\n  %on_match = icmp eq i32 %recordon, %match_targeton\n  %off_match = icmp eq i32 %recordoff, %match_targetoff\n  %tokens_match = and i1 %on_match, %off_match\n  %matchhit = and i1 %member_eligible, %tokens_match\n  %matchindex = trunc i64 %match_targetrow to i32\n  %matchordinal = add i32 %matchindex, 1\n  br i1 %matchhit, label %matchdone, label %matchadvance\nmatchadvance:\n  %matchnext = add i64 %match_targetrow, 1\n  %matchmore = icmp ult i64 %matchnext, {rows}\n  br i1 %matchmore, label %matching, label %matchdone\nmatchdone:\n  %retired_word = phi i32 [ %matchordinal, %matching ], [ 0, %matchadvance ]").unwrap();
}

fn emit(
    text: &mut String,
    program: &Program,
    identity: u32,
    events: bool,
    reports: Option<&[VoiceReportLayout]>,
    schedule: bool,
) {
    let mono = program.mono();
    let standard_function = match (mono, events) {
        (true, false) => "aud_process_until_completion_v1",
        (true, true) => "aud_process_events_until_completion_v1",
        (false, false) => "aud_process_channels_until_completion_v1",
        (false, true) => "aud_process_channels_events_until_completion_v1",
    };
    let audio_arguments = if mono {
        "ptr %input, ptr %output"
    } else {
        "ptr %inputs, ptr %outputs"
    };
    let event_arguments = if events {
        "ptr %events, i32 %nevents, "
    } else {
        ""
    };
    let function = if reports.is_some() {
        group_completion::UNTIL
    } else {
        standard_function
    };
    let matching_args = if reports.is_some() {
        "ptr %targets, i32 %ntargets"
    } else {
        "i32 %expected_on, i32 %expected_off"
    };
    let private = if reports.is_some() {
        ""
    } else {
        "  %completion_private = alloca [4 x i32], align 4\n"
    };
    let event_pointer = if events { "%events" } else { "%noevents" };
    let event_count = if events { "%nevents" } else { "0" };
    writeln!(text, "\ndefine dllexport i32 @{function}(ptr %state, {audio_arguments}, i32 %frames, {event_arguments}{matching_args}, ptr %result, i32 %result_size) nounwind uwtable \"no-builtins\" \"target-cpu\"=\"{TARGET_CPU}\" \"target-features\"=\"{TARGET_FEATURES}\" \"denormal-fp-math\"=\"preserve-sign,preserve-sign\" {{\nentry:\n{private}  %fpsaved = alloca i32, align 4\n  %fpmode = alloca i32, align 4\n  %sized = icmp eq i32 %result_size, 16\n  br i1 %sized, label %statecheck, label %badstate\nbadstate:\n  ret i32 1\nbadframes:\n  ret i32 2\nbadpointer:\n  ret i32 3\nbadevents:\n  ret i32 4\nstatecheck:").unwrap();
    if !events {
        text.push_str("  %noevents = inttoptr i64 0 to ptr\n");
    }
    range_check(text, "s", "state", 3, &program.state_bytes().to_string());
    text.push_str("  br i1 %sok, label %header, label %badpointer\nheader:\n");
    writeln!(text, "  %magic = load i32, ptr %state, align 4\n  %layoutp = getelementptr i32, ptr %state, i64 3\n  %layout = load i32, ptr %layoutp, align 4\n  %magicok = icmp eq i32 %magic, {MAGIC}\n  %layoutok = icmp eq i32 %layout, {identity}\n  %prepared = and i1 %magicok, %layoutok\n  br i1 %prepared, label %capacity, label %badstate\ncapacity:\n  %capptr = getelementptr i32, ptr %state, i64 1\n  %cap = load i32, ptr %capptr, align 4\n  %requested_ok = icmp ule i32 %frames, {MAX_FRAMES}\n  %cap_ok = icmp ule i32 %frames, %cap\n  %frames_ok = and i1 %requested_ok, %cap_ok\n  br i1 %frames_ok, label %resultcheck, label %badframes\nresultcheck:").unwrap();
    range_check(text, "r", "result", 3, "16");
    apart(text, "result_state_apart", "r", "s");
    let after_result = if reports.is_some() {
        "targetcount"
    } else {
        "eventcount"
    };
    writeln!(text, "  %result_ok = and i1 %rok, %result_state_apart\n  br i1 %result_ok, label %{after_result}, label %badpointer").unwrap();
    if let Some(reports) = reports {
        group_target_scan(text, reports.len());
    }
    text.push_str("eventcount:\n");
    writeln!(text, "  %eventcount_ok = icmp ule i32 {event_count}, {EVENT_CAPACITY}\n  br i1 %eventcount_ok, label %eventnonzero, label %badevents\neventnonzero:\n  %eventnone = icmp eq i32 {event_count}, 0\n  br i1 %eventnone, label %audio, label %eventcheck\neventcheck:\n  %eventcount64 = zext i32 {event_count} to i64\n  %eventbytes = mul i64 %eventcount64, 12").unwrap();
    range_check(
        text,
        "ep",
        event_pointer.trim_start_matches('%'),
        3,
        "%eventbytes",
    );
    apart(text, "events_state_apart", "ep", "s");
    apart(text, "events_result_apart", "ep", "r");
    let event_ok = if reports.is_some() {
        apart(text, "events_targets_apart", "ep", "t");
        text.push_str("  %event_group_apart = and i1 %epok, %events_targets_apart\n");
        "%event_group_apart"
    } else {
        "%epok"
    };
    writeln!(text, "  %event_placements = and i1 %events_state_apart, %events_result_apart\n  %event_placement_ok = and i1 {event_ok}, %event_placements").unwrap();
    text.push_str("  br i1 %event_placement_ok, label %audio, label %badpointer\naudio:\n  %eaddr = phi i64 [ 0, %eventnonzero ], [ %epaddr, %eventcheck ]\n  %eend = phi i64 [ 0, %eventnonzero ], [ %epend, %eventcheck ]\n  %zero = icmp eq i32 %frames, 0\n  br i1 %zero, label %zeroevents, label %audiocheck\nzeroevents:\n  br i1 %eventnone, label %zerodone, label %badevents\naudiocheck:\n  %count = zext i32 %frames to i64\n  %audiobytes = mul i64 %count, 4\n");
    if mono {
        range_check(text, "o", "output", 3, "%audiobytes");
        apart(text, "audio_state_apart", "o", "s");
        apart(text, "audio_result_apart", "o", "r");
        text.push_str("  %audio_apart = and i1 %audio_state_apart, %audio_result_apart\n  %audio_ok = and i1 %ook, %audio_apart\n");
    } else {
        stereo_audio_checks(text, reports.is_some());
    }
    text.push_str("  br i1 %audio_ok, label %audioevents, label %badpointer\naudioevents:\n  br i1 %eventnone, label %checked, label %audioeventcheck\naudioeventcheck:\n");
    if mono {
        apart(text, "audio_events_apart", "o", "e");
    } else {
        apart(text, "left_events_apart", "o0", "e");
        apart(text, "right_events_apart", "o1", "e");
        text.push_str("  %audio_events_apart = and i1 %left_events_apart, %right_events_apart\n");
    }
    text.push_str("  br i1 %audio_events_apart, label %eventscan, label %badpointer\neventscan:\n  %scan = phi i32 [ 0, %audioeventcheck ], [ %scannext, %scanok ]\n  %previous = phi i32 [ 0, %audioeventcheck ], [ %scanoffset, %scanok ]\n  %scan64 = zext i32 %scan to i64\n  %scanword = mul i64 %scan64, 3\n");
    writeln!(text, "  %scanoffsetp = getelementptr i32, ptr {event_pointer}, i64 %scanword\n  %scanoffset = load volatile i32, ptr %scanoffsetp, align 4\n  %scanindexword = add i64 %scanword, 1\n  %scanindexp = getelementptr i32, ptr {event_pointer}, i64 %scanindexword\n  %scanindex = load volatile i32, ptr %scanindexp, align 4\n  %scanordered = icmp uge i32 %scanoffset, %previous\n  %scanbounded = icmp ult i32 %scanoffset, %frames\n  %scanparameter = icmp ult i32 %scanindex, {}\n  %scanfirst = and i1 %scanordered, %scanbounded\n  %scanvalid = and i1 %scanfirst, %scanparameter\n  br i1 %scanvalid, label %scanok, label %badevents\nscanok:\n  %scannext = add i32 %scan, 1\n  %scanmore = icmp ult i32 %scannext, {event_count}\n  br i1 %scanmore, label %eventscan, label %checked\nchecked:\n  br label %fpenter\nzerodone:", program.params.len()).unwrap();
    result(text, ["0", "0", "0", "0"], "zeroresult");
    text.push_str("  ret i32 0\nfpenter:\n");
    fp_enter(text);
    text.push_str("  br label %loop\nloop:\n  %frame = phi i64 [ 0, %fpready ], [ %next, %continue ]\n  %eventat = phi i32 [ 0, %fpready ], [ %applied_count, %continue ]\n  br label %apply\napply:\n  %applyi = phi i32 [ %eventat, %loop ], [ %applynext, %applyskip ]\n");
    writeln!(text, "  %applyhave = icmp ult i32 %applyi, {event_count}\n  br i1 %applyhave, label %applypeek, label %applied\napplypeek:\n  %apply64 = zext i32 %applyi to i64\n  %applyword = mul i64 %apply64, 3\n  %applyoffsetp = getelementptr i32, ptr {event_pointer}, i64 %applyword\n  %applyoffset = load volatile i32, ptr %applyoffsetp, align 4\n  %applyoffset64 = zext i32 %applyoffset to i64\n  %applynow = icmp eq i64 %applyoffset64, %frame\n  br i1 %applynow, label %applyindex, label %applied\napplyindex:\n  %applyindexword = add i64 %applyword, 1\n  %applyindexp = getelementptr i32, ptr {event_pointer}, i64 %applyindexword\n  %applyindexvalue = load volatile i32, ptr %applyindexp, align 4\n  %applyindexok = icmp ult i32 %applyindexvalue, {}\n  br i1 %applyindexok, label %applybody, label %applyskip\napplybody:\n  %applyvalueword = add i64 %applyword, 2\n  %applyvaluep = getelementptr i32, ptr {event_pointer}, i64 %applyvalueword\n  %applyvalue = load volatile i32, ptr %applyvaluep, align 4\n  %applyindex64 = zext i32 %applyindexvalue to i64\n  %applyslot = add i64 %applyindex64, {}\n  %applyparam = getelementptr i32, ptr %state, i64 %applyslot\n  store i32 %applyvalue, ptr %applyparam, align 4\n  br label %applyskip\napplyskip:\n  %applynext = add i32 %applyi, 1\n  br label %apply\napplied:\n  %applied_count = phi i32 [ %applyi, %apply ], [ %applyi, %applypeek ]", program.params.len(), program.header_words() + program.states.len()).unwrap();
    Lowering {
        hoist: false,
        events: false,
        skip: false,
        schedule,
    }
    .per_frame_body(text, program, None);
    if let Some(reports) = reports {
        group_match(text, reports[0].word_offset, reports.len());
        text.push_str(
            "  %next = add i64 %frame, 1\n  %notretired = icmp eq i32 %retired_word, 0\n",
        );
    } else {
        text.push_str("  %next = add i64 %frame, 1\n  %complete = icmp eq i32 %completion_flags, 3\n  %on_match = icmp eq i32 %completion_on, %expected_on\n  %off_match = icmp eq i32 %completion_off, %expected_off\n  %tokens_match = and i1 %on_match, %off_match\n  %retired = and i1 %complete, %tokens_match\n  %notretired = xor i1 %retired, true\n");
    }
    text.push_str("  %more = icmp ult i64 %next, %count\n  %keep = and i1 %more, %notretired\n  br i1 %keep, label %continue, label %fpleave\ncontinue:\n  br label %loop\nfpleave:\n");
    completion_publish(text, program);
    fp_leave(text);
    text.push_str("  %processed = trunc i64 %next to i32\n");
    if reports.is_none() {
        text.push_str("  %retired_word = zext i1 %retired to i32\n");
    }
    result(
        text,
        ["%processed", "%applied_count", "%retired_word", "0"],
        "finalresult",
    );
    text.push_str("  ret i32 0\n}\n");
}
