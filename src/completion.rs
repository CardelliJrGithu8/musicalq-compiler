//! Data-only completion admission and captured reference transport.
//! No machine/public Info/read/retirement capability is qualified here.
use crate::{module,plan::Plan,public::Storage,Result};
use musicalqlang::ir::{Program,Type};

pub const EMISSION_UNSUPPORTED: &str = "completion machine emission is not qualified; data/reference only; no fallback";
pub(crate) fn require_none(plan: &Plan) -> Result<()> {
    if plan.completion.is_some() { Err(EMISSION_UNSUPPORTED.into()) } else { Ok(()) }
}
pub(crate) fn require_program_none(program: &Program) -> Result<()> {
    if program.completion.is_some() { Err(EMISSION_UNSUPPORTED.into()) } else { Ok(()) }
}

/// Independently check source facts that five Plan indices cannot establish.
pub(crate) fn verify_program(program: &Program) -> Result<()> {
    let Some(c)=&program.completion else { return Ok(()); };
    program.verify().map_err(|e|e.to_string())?;
    for (root,ty) in [(c.complete,Type::Bool),(c.on_token,Type::F32),(c.off_token,Type::F32)] {
        if program.nodes.get(root).is_none_or(|node|node.ty!=ty) { return Err("compiler completion root type/bound".into()); }
    }
    if !program.voices.is_empty() || c.on_parameter==c.off_parameter { return Err("compiler completion root/control eligibility".into()); }
    for index in [c.on_parameter,c.off_parameter] {
        let slot=program.params.get(index).ok_or("compiler completion control bound")?;
        if slot.owner!=program.name || slot.initial.ty()!=Type::F32
            || program.param_info.get(&index).is_some_and(|info|info.range.is_some() || info.steps.is_some()) {
            return Err("compiler completion control must be root-owned unbounded/unstepped f32".into());
        }
    }
    Ok(())
}

#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub struct Report { pub flags:u32,pub on_token_bits:u32,pub off_token_bits:u32,pub reserved:u32 }
impl Report { pub fn words(self)->[u32;4] { [self.flags,self.on_token_bits,self.off_token_bits,self.reserved] } }

/// Privately constructed proof binds freshly verified Program eligibility to
/// exact semantic descriptor, selected root name and private storage policy.
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Binding { descriptor:Vec<u8>,name:String,storage:Storage,fingerprint:u32 }
impl Binding {
    pub(crate) fn admit(program:&Program,plan:&Plan,storage:Storage,fingerprint:u32)->Result<Self> {
        verify_program(program)?;
        if program.completion.is_none() { return Err("completion eligibility certificate requires an observation".into()); }
        let admitted=if plan.channels.is_some() && !plan.tables.is_empty() && !plan.delays.is_empty()
            && matches!(storage, Storage::Legacy | Storage::Ssa) {
                Plan::lower_planar_table_ring_completion(program)?
            }
            else if plan.channels.is_some() && !plan.tables.is_empty() && matches!(storage, Storage::Legacy | Storage::Ssa) { Plan::lower_planar_table_completion(program)? }
            else if plan.channels.is_some() && matches!(storage, Storage::Legacy | Storage::Ssa) { Plan::lower_planar_completion(program)? }
            else if !plan.has_input && !plan.tables.is_empty() && !plan.delays.is_empty() && matches!(storage, Storage::Legacy | Storage::Ssa) {
                Plan::lower_table_ring_completion_generator(program)?
            }
            else if !plan.tables.is_empty() && !plan.delays.is_empty() && matches!(storage, Storage::Legacy | Storage::Ssa) {
                Plan::lower_table_ring_completion_effect(program)?
            }
            else if !plan.delays.is_empty() && matches!(storage, Storage::Legacy | Storage::Ssa) {
                if plan.has_input { Plan::lower_ring_delay_completion(program)? }
                else { Plan::lower_generator_ring_delay_completion(program)? }
            }
            else if program.delays.is_empty() { Plan::lower(program)? }
            else if storage==Storage::Legacy { Plan::lower_fixed_delay_completion(program)? }
            else { return Err("fixed-delay completion requires Legacy storage".into()); };
        let descriptor=module::descriptor(plan)?;
        if module::descriptor(&admitted)?!=descriptor || admitted.name!=plan.name { return Err("completion Program/Plan binding differs".into()); }
        Ok(Self {descriptor,name:plan.name.clone(),storage,fingerprint})
    }
    pub(crate) fn verify(&self,plan:&Plan,storage:Storage,fingerprint:u32)->Result<()> {
        if plan.completion.is_none() || self.name!=plan.name || self.descriptor!=module::descriptor(plan)?
            || self.storage!=storage || self.fingerprint!=fingerprint { return Err("completion eligibility/policy certificate differs".into()); }
        Ok(())
    }
}
