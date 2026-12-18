use super::*;
use crate::ir::{Node, Slot, Write};
use std::collections::HashSet;

pub(crate) const PROCESSING: [&str; 2] = [
    "aud_process_voice_group_v1",
    "aud_process_voice_group_events_v1",
];
pub(crate) const EXPORTS: [&str; 8] = [
    "aud_query",
    "aud_prepare",
    "aud_reset",
    "aud_release",
    "aud_set_param",
    PROCESSING[0],
    "aud_query_events",
    PROCESSING[1],
];
pub(crate) const UNTIL: &str = "aud_process_voice_group_until_v1";
pub(crate) const RETIREMENT_EXPORTS: [&str; 9] = [
    EXPORTS[0], EXPORTS[1], EXPORTS[2], EXPORTS[3], EXPORTS[4], EXPORTS[5], EXPORTS[6], EXPORTS[7],
    UNTIL,
];

#[derive(Clone, Copy)]
pub(super) struct ReportMode<'a> {
    pub reports: &'a [VoiceReportLayout],
    pub retirement: bool,
}

impl ReportMode<'_> {
    pub fn exports(self) -> &'static [&'static str] {
        if self.retirement {
            &RETIREMENT_EXPORTS
        } else {
            &EXPORTS
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceReportLayout {
    pub group: String,
    pub member: usize,
    pub owner: String,
    pub note_controls: [usize; 2],
    pub word_offset: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct GroupCompletionBackend {
    pub hoisted: bool,
}

#[derive(Debug)]
pub struct GroupCompletionAdmission {
    pub(crate) backend: GroupCompletionBackend,
    pub(crate) binding: String,
    pub(crate) ir: String,
    pub(crate) image: Vec<u8>,
    pub(crate) metadata: Vec<u8>,
    pub(crate) reports: Vec<VoiceReportLayout>,
    pub(crate) state_bytes: usize,
    pub(crate) retirement: bool,
    pub(crate) profile: NativeRateProfile,
}

#[derive(Debug)]
pub struct GroupCompletionBuild {
    pub artifacts: Artifacts,
    pub admission: GroupCompletionAdmission,
}

struct Prepared {
    program: Program,
    reports: Vec<VoiceReportLayout>,
}

impl GroupCompletionBackend {
    fn lowering(self) -> Lowering {
        Lowering {
            hoist: self.hoisted,
            events: true,
            skip: true,
            schedule: false,
        }
    }

    pub fn lower(self, program: &Program) -> std::result::Result<String, String> {
        self.lower_internal(program, false, NativeRateProfile::NativeV1)
    }

    pub fn lower_retirement(self, program: &Program) -> std::result::Result<String, String> {
        self.lower_internal(program, true, NativeRateProfile::NativeV1)
    }

    pub(crate) fn lower_internal(
        self,
        program: &Program,
        retirement: bool,
        profile: NativeRateProfile,
    ) -> std::result::Result<String, String> {
        let prepared = prepare(program)?;
        let family = NativeFamily::VoiceGroup(ReportMode {
            reports: &prepared.reports,
            retirement,
        });
        self.lowering().lower_selected_family(&prepared.program, profile, family)
    }

    pub fn build(
        self,
        program: &Program,
        directory: &Path,
        name: &str,
        opt: u8,
    ) -> std::result::Result<GroupCompletionBuild, String> {
        self.build_internal(program, directory, name, opt, false, NativeRateProfile::NativeV1)
    }

    pub fn build_retirement(
        self,
        program: &Program,
        directory: &Path,
        name: &str,
        opt: u8,
    ) -> std::result::Result<GroupCompletionBuild, String> {
        self.build_retirement_for_rate_profile(program, directory, name, opt, NativeRateProfile::NativeV1)
    }

    pub fn build_retirement_for_rate_profile(
        self,
        program: &Program,
        directory: &Path,
        name: &str,
        opt: u8,
        profile: NativeRateProfile,
    ) -> std::result::Result<GroupCompletionBuild, String> {
        self.build_internal(program, directory, name, opt, true, profile)
    }

    fn build_internal(
        self,
        program: &Program,
        directory: &Path,
        name: &str,
        opt: u8,
        retirement: bool,
        profile: NativeRateProfile,
    ) -> std::result::Result<GroupCompletionBuild, String> {
        check_artifact_name(name)?;
        if directory.exists() {
            return Err("voice completion build requires a fresh output namespace".into());
        }
        let prepared = prepare(program)?;
        let artifacts = self
            .lowering()
            .build_selected_family(
                &prepared.program,
                directory,
                name,
                opt,
                true,
                &[],
                profile,
                NativeFamily::VoiceGroup(ReportMode {
                    reports: &prepared.reports,
                    retirement,
                }),
            )
            .map_err(|error| error.to_string())?;
        let admission = GroupCompletionAdmission {
            backend: self,
            binding: binding(program),
            ir: fs::read_to_string(&artifacts.ir).map_err(|error| error.to_string())?,
            image: fs::read(artifacts.library.as_ref().expect("linked build"))
                .map_err(|error| error.to_string())?,
            metadata: fs::read(directory.join(format!("{name}.metadata.json")))
                .map_err(|error| error.to_string())?,
            reports: prepared.reports,
            state_bytes: prepared.program.state_bytes(),
            retirement,
            profile,
        };
        Ok(GroupCompletionBuild {
            artifacts,
            admission,
        })
    }
}

pub(crate) fn binding(program: &Program) -> String {
    format!("{}\n{}", completion_binding(program), program.dump())
}

fn process_family(ir: String) -> String {
    ir.replace("@aud_process_channels(", &format!("@{}(", PROCESSING[0]))
        .replace(
            "@aud_process_channels_events(",
            &format!("@{}(", PROCESSING[1]),
        )
}

impl ReportMode<'_> {
    pub fn lower(self, ir: String, program: &Program, profile: NativeRateProfile) -> std::result::Result<String, String> {
        let ir = process_family(ir);
        if self.retirement {
            super::retirement::lower_group(ir, program, self.reports, profile)
        } else {
            Ok(ir)
        }
    }
}

pub(super) fn metadata(reports: &[VoiceReportLayout]) -> String {
    let members: Vec<_> = reports.iter().map(|report| format!(
        "{{\"group\":{},\"member\":{},\"owner\":{},\"note_controls\":[{},{}],\"state_word_offset\":{}}}",
        json_string(&report.group), report.member, json_string(&report.owner),
        report.note_controls[0], report.note_controls[1], report.word_offset
    )).collect();
    format!(",\"voice_completion\":{{\"version\":1,\"record_words\":4,\"clock\":\"last-processed-sample\",\"members\":[{}]}}", members.join(","))
}

fn append(program: &mut Program, op: Op, ty: Type, rate: Rate, span: crate::Span) -> usize {
    let index = program.nodes.len();
    program.nodes.push(Node {
        op,
        ty,
        rate,
        span,
        owner: None,
    });
    index
}

fn prepare(original: &Program) -> std::result::Result<Prepared, String> {
    original.verify().map_err(|error| error.to_string())?;
    if original.host_time.bits() != 0 || original.sample_bank.is_some() || !original.scratch.is_empty() {
        return Err("voice completion cannot share the host-time, sample-bank or scratch process family".into());
    }
    if !original.has_voice_completion()
        || original.completion.is_some()
        || !original.inputs.is_empty()
        || original.outputs.len() != 2
        || !original.delays.is_empty()
        || !original.tables.is_empty()
    {
        return Err("voice completion native family requires a zero-input stereo generator with observations and no delays or tables".into());
    }
    let mut program = original.clone();
    let mut reports = Vec::new();
    let mut groups = HashSet::new();
    let span = crate::Span::default();
    let yes = append(
        &mut program,
        Op::Constant(Value::Bool(true)),
        Type::Bool,
        Rate::Constant,
        span,
    );
    let no = append(
        &mut program,
        Op::Constant(Value::Bool(false)),
        Type::Bool,
        Rate::Constant,
        span,
    );
    let zero = append(
        &mut program,
        Op::Constant(Value::F32(0.0)),
        Type::F32,
        Rate::Constant,
        span,
    );
    for (group_index, group) in original.voices.iter().enumerate() {
        if !groups.insert(&group.name) {
            return Err("duplicate voice group name in native report layout".into());
        }
        for (member, voice) in group.voices.iter().enumerate() {
            let Some(completion) = &voice.completion else {
                continue;
            };
            program.voices[group_index].voices[member].completion = None;
            let values = match voice.rest {
                Some(rest) => {
                    let rate = program.nodes[rest].rate;
                    let valid = append(
                        &mut program,
                        Op::Select(rest, no, yes),
                        Type::Bool,
                        rate,
                        completion.span,
                    );
                    let roots = completion.roots().map(|root| {
                        let ty = program.nodes[root].ty;
                        let empty = if ty == Type::Bool { no } else { zero };
                        let rate = rate.max(program.nodes[root].rate);
                        append(
                            &mut program,
                            Op::Select(rest, empty, root),
                            ty,
                            rate,
                            completion.span,
                        )
                    });
                    [valid, roots[0], roots[1], roots[2]]
                }
                None => [
                    yes,
                    completion.complete,
                    completion.on_token,
                    completion.off_token,
                ],
            };
            reports.push(VoiceReportLayout {
                group: group.name.clone(),
                member,
                owner: voice.owner.clone(),
                note_controls: [completion.on_parameter, completion.off_parameter],
                word_offset: program.header_words() + program.states.len(),
            });
            for (word, value) in values.into_iter().enumerate() {
                let slot = program.states.len();
                let initial = if word < 2 {
                    Value::Bool(false)
                } else {
                    Value::F32(0.0)
                };
                let owner = program.name.clone();
                program.states.push(Slot {
                    name: format!("{owner}.@voice_report.{group_index}.{member}.{word}"),
                    owner: owner.clone(),
                    initial,
                    span: completion.span,
                });
                program.writes.push(Write {
                    slot,
                    value,
                    span: completion.span,
                    owner,
                });
            }
        }
    }
    program.verify().map_err(|error| error.to_string())?;
    Ok(Prepared { program, reports })
}
