//! Certified private-body preparation. No historical factory calls this module.
use crate::{plan::Plan,public::{Layout,Storage},Result};
#[derive(Clone,Copy,Debug)]
pub(crate) struct Spec {
    pub(crate) report_offset: u32,
    pub(crate) context_bytes: u32,
    pub(crate) normalize_tap_heads: bool,
}

#[derive(Clone, Copy)]
pub(crate) enum Profile {
    Generator,
    GeneratorTables,
    GeneratorRings,
    NativeGeneratorRings,
    GeneratorTableRings,
    NativeGeneratorTableRings,
    Mono,
    MonoTables,
    MonoRings,
    MonoTableRings,
    NativeMonoRings,
    NativeMonoTableRings,
    Planar,
    NativePlanar,
    PlanarTables,
    NativePlanarTables,
    PlanarTableRings,
    NativePlanarTableRings,
}

impl Profile {
    pub(crate) fn accepts(self, plan: &Plan) -> bool {
        match self {
            Self::Generator => !plan.has_input && plan.channels.is_none() && plan.tables.is_empty() && plan.delays.is_empty(),
            Self::GeneratorTables => !plan.has_input && plan.channels.is_none() && !plan.tables.is_empty() && plan.delays.is_empty(),
            Self::GeneratorRings | Self::NativeGeneratorRings => {
                !plan.has_input && plan.channels.is_none() && plan.tables.is_empty() && !plan.delays.is_empty()
            }
            Self::GeneratorTableRings | Self::NativeGeneratorTableRings => {
                !plan.has_input && plan.channels.is_none() && !plan.tables.is_empty() && !plan.delays.is_empty()
            }
            Self::Mono => plan.channels.is_none() && plan.tables.is_empty() && plan.delays.is_empty(),
            Self::MonoTables => plan.has_input && plan.channels.is_none() && !plan.tables.is_empty() && plan.delays.is_empty(),
            Self::MonoRings | Self::NativeMonoRings => {
                plan.has_input && plan.channels.is_none() && plan.tables.is_empty() && !plan.delays.is_empty()
            }
            Self::MonoTableRings | Self::NativeMonoTableRings => {
                plan.has_input && plan.channels.is_none() && !plan.tables.is_empty() && !plan.delays.is_empty()
            }
            Self::Planar | Self::NativePlanar => plan.channels.is_some() && plan.tables.is_empty(),
            Self::PlanarTables | Self::NativePlanarTables => {
                plan.channels.is_some() && !plan.tables.is_empty() && plan.delays.is_empty()
            }
            Self::PlanarTableRings | Self::NativePlanarTableRings => {
                plan.channels.is_some() && !plan.tables.is_empty() && !plan.delays.is_empty()
            }
        }
    }

    pub(crate) fn description(self) -> &'static str {
        match self {
            Self::Generator => "input-free table-free",
            Self::GeneratorTables => "input-free mono with immutable tables",
            Self::GeneratorRings | Self::NativeGeneratorRings => "input-free mono with ring delays",
            Self::GeneratorTableRings | Self::NativeGeneratorTableRings => "input-free mono with immutable tables and ring delays",
            Self::Mono => "table-free",
            Self::MonoTables => "mono input/output with immutable tables",
            Self::MonoRings | Self::NativeMonoRings => "mono input/output with ring delays",
            Self::MonoTableRings | Self::NativeMonoTableRings => "mono input/output with immutable tables and ring delays",
            Self::Planar | Self::NativePlanar => "table-free planar",
            Self::PlanarTables | Self::NativePlanarTables => "planar with immutable tables",
            Self::PlanarTableRings | Self::NativePlanarTableRings => "planar with immutable tables and ring delays",
        }
    }

    pub(crate) fn storage(self) -> Storage {
        match self {
            Self::GeneratorRings | Self::GeneratorTableRings | Self::MonoRings | Self::MonoTableRings | Self::Planar
                | Self::PlanarTables | Self::PlanarTableRings => Storage::Ssa,
            _ => Storage::Legacy,
        }
    }
}

pub(crate) fn admit(plan:&Plan,layout:&Layout)->Result<Spec>{
    admit_profile(plan, layout, Profile::Generator)
}

pub(crate) fn admit_public_mono(plan:&Plan,layout:&Layout)->Result<Spec>{
    admit_profile(plan, layout, Profile::Mono)
}

pub(crate) fn admit_profile(plan: &Plan, layout: &Layout, profile: Profile) -> Result<Spec> {
    layout.verify(plan)?;
    if plan.completion.is_none() || layout.storage != profile.storage() || !profile.accepts(plan) {
        let scope = profile.description();
        return Err(format!("completion body requires a certified {scope} Some {:?} layout; no fallback", profile.storage()));
    }
    let context_bytes=u32::try_from(layout.context_words(plan).checked_mul(4).ok_or("completion context overflow")?).map_err(|_|"completion context width")?;
    let report_offset=layout.report_offset(plan).ok_or("private completion tail absent")?;
    let saved_mode = if profile.storage() == Storage::Ssa { (plan.state_initial.len() * 4) as u32 }
        else { plan.saved_mode_offset() };
    if context_bytes>=4096||report_offset.checked_add(16)!=Some(context_bytes)
        ||layout.saved_mode_offset(plan)!=saved_mode||layout.mode_offset(plan)!=saved_mode+4||report_offset!=saved_mode+8{
        return Err("completion private report/MXCSR/context bounds differ".into());
    }
    Ok(Spec { report_offset, context_bytes, normalize_tap_heads: matches!(profile, Profile::GeneratorRings) })
}
#[cfg(test)]
#[path="../tests/support/c035_body.rs"]
mod tests;
