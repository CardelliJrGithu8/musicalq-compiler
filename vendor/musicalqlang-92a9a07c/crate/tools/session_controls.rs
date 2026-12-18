use crate::{
    automation_store::Timeline, preset_store::Preset, score_store::Score, voice_router::Action,
};
use musicalqlang::{backend::EVENT_CAPACITY, ir::Program};
use std::collections::{BTreeMap, BTreeSet};

pub struct ControlPlan {
    pub preset: Vec<(u32, u32)>,
    pub records: Vec<(u32, u32, u32)>,
    pub slots: usize,
}
pub fn control_ids(program: &Program) -> Result<BTreeMap<u32, u32>, String> {
    program.verify().map_err(|e| e.to_string())?;
    let notes: BTreeSet<_> = program
        .voices
        .iter()
        .flat_map(|g| g.notes.iter().flatten().copied())
        .collect();
    let mut ids = BTreeMap::new();
    for (index, parameter) in program.params.iter().enumerate() {
        if notes.contains(&index) {
            continue;
        }
        let id = program
            .param_info
            .get(&index)
            .and_then(|p| p.id)
            .ok_or_else(|| {
                format!(
                    "ordinary control '{}' needs an explicit stable id",
                    parameter.name
                )
            })?;
        if id > i32::MAX as u32 || ids.insert(id, index as u32).is_some() {
            return Err("ordinary controls require unique stable IDs in 0..2147483647".into());
        }
    }
    if ids.is_empty() {
        return Err("composed sessions require at least one ordinary control".into());
    }
    Ok(ids)
}
impl ControlPlan {
    pub fn prepare(
        program: &Program,
        score: &Score,
        preset_text: &str,
        timeline_text: &str,
        total: u32,
        capacity: usize,
    ) -> Result<Self, String> {
        if !(1..=1_000_000).contains(&total) || !(1..=EVENT_CAPACITY as usize).contains(&capacity) {
            return Err("composition total/capacity bounds".into());
        }
        let ids = control_ids(program)?;
        let required: BTreeSet<_> = ids.keys().copied().collect();
        let preset = Preset::parse(preset_text)?;
        let words: BTreeMap<_, _> = preset
            .encode()
            .lines()
            .skip(1)
            .map(|line| {
                let fields: Vec<_> = line.split_ascii_whitespace().collect();
                (
                    fields[1].parse::<u32>().unwrap(),
                    u32::from_str_radix(fields[2], 16).unwrap(),
                )
            })
            .collect();
        if words.keys().copied().collect::<BTreeSet<_>>() != required {
            return Err("preset must match the complete ordinary-control ID set; note/unknown/missing IDs are refused".into());
        }
        let timeline = Timeline::parse(timeline_text)?;
        let declared: BTreeSet<_> = timeline
            .encode()
            .lines()
            .filter_map(|line| {
                line.strip_prefix("param ")
                    .map(|id| id.parse::<u32>().unwrap())
            })
            .collect();
        if declared != required {
            return Err("automation must match the complete ordinary-control ID set; note/unknown/missing IDs are refused".into());
        }
        let mut density = BTreeMap::<u32, usize>::new();
        for &(frame, action) in score.actions() {
            if frame >= total {
                return Err("score action is outside composed timeline".into());
            }
            *density.entry(frame).or_default() += match action {
                Action::On { .. } => 4,
                Action::Off { .. } => 1,
                Action::Finished(_) => {
                    return Err("composed sessions refuse explicit finish actions".into())
                }
            };
        }
        for &(frame, _, _) in timeline.records() {
            if frame >= total {
                return Err("automation event is outside composed timeline".into());
            }
            *density.entry(frame).or_default() += 1;
        }
        let slots = density.values().copied().max().unwrap_or(0);
        if slots > capacity {
            return Err(format!(
                "combined per-frame density {slots} exceeds capacity {capacity}"
            ));
        }
        Ok(Self {
            preset: words
                .into_iter()
                .map(|(id, bits)| (ids[&id], bits))
                .collect(),
            records: timeline
                .records()
                .iter()
                .map(|&(frame, id, bits)| (frame, ids[&id], bits))
                .collect(),
            slots,
        })
    }
}
