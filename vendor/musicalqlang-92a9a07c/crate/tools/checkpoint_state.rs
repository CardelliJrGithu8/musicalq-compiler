use crate::{session_replay::SessionReplay, session_store::Session, voice_router::Handle};
use musicalqlang::{backend::{module_identity, EVENT_CAPACITY, MAGIC, MAX_FRAMES}, ir::{Program, Type}};

pub struct ValidatedState {
    pub program: Program,
    pub replay: SessionReplay,
}

pub fn validate(
    session: &Session,
    frame: u32,
    maximum: u32,
    words: &[u32],
    assignments: &[(u32, Handle)],
    completions: &[(u32, Handle)],
) -> Result<ValidatedState, String> {
    let (program, score) = session.resolve()?;
    let config = session.config();
    if frame > config.total || maximum == 0 || maximum > MAX_FRAMES {
        return Err("checkpoint frame/capacity is outside the recipe/native domain".into());
    }
    if program.completion.is_some() || words.len() != program.state_bytes() / 4 {
        return Err("checkpoint state size or native completion family is unsupported".into());
    }
    if words[0] != MAGIC || words[1] != maximum || words[2] != (config.rate as f32).to_bits()
        || words[3] != module_identity(&program)?
    {
        return Err("checkpoint native header differs from the typed recipe/rate/capacity".into());
    }
    if !program.delays.is_empty() && words[4] != program.state_bytes() as u32 {
        return Err("checkpoint exact delay state size differs".into());
    }
    for (index, state) in program.states.iter().enumerate() {
        if state.initial.ty() == Type::Bool && words[program.header_words() + index] > 1 {
            return Err(format!("checkpoint bool state '{}' is noncanonical", state.name));
        }
    }
    for (index, delay) in program.delays.iter().enumerate() {
        if words[program.write_index_word(index)] >= delay.capacity {
            return Err(format!("checkpoint delay cursor '{}' is out of range", delay.name));
        }
    }
    let initial: Vec<_> = program.params.iter().map(|parameter| parameter.initial.bits()).collect();
    let template = SessionReplay::prepare(session, &program, &score, maximum as usize, EVENT_CAPACITY as usize)?;
    let (replay, expected) = template.reconstruct_checkpoint(frame, assignments, completions, &initial, words)?;
    let start = program.header_words() + program.states.len();
    if words[start..start + program.params.len()] != expected {
        return Err("checkpoint raw parameters differ from canonical note/preset/automation ownership".into());
    }
    Ok(ValidatedState { program, replay })
}
