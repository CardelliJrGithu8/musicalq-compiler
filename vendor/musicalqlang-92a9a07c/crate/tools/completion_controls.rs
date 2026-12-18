use crate::{automation_store::Timeline, preset_store::Preset};
use musicalqlang::ir::Program;
use std::collections::{BTreeMap, BTreeSet};

pub struct Sound {
    pub preset: Vec<(u32, u32)>,
    pub records: Vec<(u32, u32, u32)>,
}
impl Sound {
    pub fn prepare(program: &Program, preset: &str, automation: &str) -> Result<Self, String> {
        program.verify().map_err(|e| e.to_string())?;
        let completion = program
            .completion
            .as_ref()
            .ok_or("sound composition needs completion")?;
        let mut protected = BTreeSet::from([completion.on_parameter, completion.off_parameter]);
        for field in ["pitch", "velocity"] {
            let name = format!("{}.{}", program.name, field);
            protected.insert(
                program
                    .params
                    .iter()
                    .position(|p| p.name == name)
                    .ok_or_else(|| format!("missing score control {name}"))?,
            );
        }
        if protected.len() != 4 {
            return Err("four distinct score-owned controls required".into());
        }
        let mut ids = BTreeMap::new();
        for (index, parameter) in program.params.iter().enumerate() {
            if protected.contains(&index) {
                continue;
            }
            let id = program
                .param_info
                .get(&index)
                .and_then(|p| p.id)
                .ok_or_else(|| {
                    format!("ordinary control {} requires a stable ID", parameter.name)
                })?;
            if id > i32::MAX as u32 || ids.insert(id, index as u32).is_some() {
                return Err("ordinary IDs must be unique and bounded".into());
            }
        }
        if ids.is_empty() {
            return Err("composition requires ordinary sound controls".into());
        }
        let required: BTreeSet<_> = ids.keys().copied().collect();
        let preset = Preset::parse(preset)?;
        let mut words = BTreeMap::new();
        for line in preset.encode().lines().skip(1) {
            let fields: Vec<_> = line.split_ascii_whitespace().collect();
            words.insert(
                fields[1].parse::<u32>().unwrap(),
                u32::from_str_radix(fields[2], 16).unwrap(),
            );
        }
        if words.keys().copied().collect::<BTreeSet<_>>() != required {
            return Err("preset must contain exactly all ordinary IDs; score-owned, unknown and missing IDs refuse".into());
        }
        let timeline = Timeline::parse(automation)?;
        let declared: BTreeSet<_> = timeline
            .encode()
            .lines()
            .filter_map(|line| {
                line.strip_prefix("param ")
                    .map(|s| s.parse::<u32>().unwrap())
            })
            .collect();
        if declared != required {
            return Err("automation must declare exactly all ordinary IDs; score-owned, unknown and missing IDs refuse".into());
        }
        Ok(Self {
            preset: words
                .into_iter()
                .map(|(id, word)| (ids[&id], word))
                .collect(),
            records: timeline
                .records()
                .iter()
                .map(|&(frame, id, word)| (frame, ids[&id], word))
                .collect(),
        })
    }
}
