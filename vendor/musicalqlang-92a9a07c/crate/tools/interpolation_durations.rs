use crate::{automation_store::Timeline, preset_store::parameter_ids};
use musicalqlang::ir::Program;
use std::collections::BTreeSet;

pub fn resolve(
    program: &Program,
    timeline: &Timeline,
    selected: impl Iterator<Item = u32>,
    frames: u32,
) -> Result<Vec<(usize, u32, f32)>, String> {
    let ids = parameter_ids(program)?;
    let selected: BTreeSet<_> = selected.collect();
    if selected.is_empty() || selected.iter().any(|id| !ids.contains_key(id)) {
        return Err("duration automation requires valid selected interpolation controls".into());
    }
    let records = timeline.resolve(program)?;
    if timeline
        .records()
        .iter()
        .any(|(frame, id, _)| *frame >= frames || !selected.contains(id))
    {
        return Err(
            "duration event must address a selected control within the render horizon".into(),
        );
    }
    Ok(records)
}
