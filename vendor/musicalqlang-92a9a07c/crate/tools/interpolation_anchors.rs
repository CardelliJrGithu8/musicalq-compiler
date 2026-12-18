use crate::preset_store::{parameter_ids, Preset};
use musicalqlang::ir::Program;
use std::collections::BTreeSet;

pub fn resolve(program: &Program, preset: Option<&Preset>) -> Result<Vec<u32>, String> {
    let mut words: Vec<_> = program
        .params
        .iter()
        .map(|slot| slot.initial.bits())
        .collect();
    if let Some(preset) = preset {
        for (index, value) in preset.resolve(program)? {
            words[index as usize] = value.to_bits();
        }
    }
    Ok(words)
}

pub fn unselected_seeds(
    program: &Program,
    words: &[u32],
    selected: impl Iterator<Item = u32>,
) -> Result<Vec<(u32, u32, u32)>, String> {
    if words.len() != program.params.len() {
        return Err("initial parameter snapshot length differs from Program".into());
    }
    let selected: BTreeSet<_> = selected.collect();
    Ok(parameter_ids(program)?
        .into_iter()
        .filter(|(id, _)| !selected.contains(id))
        .map(|(id, index)| (0, id, words[index as usize]))
        .collect())
}
