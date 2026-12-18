use crate::preset_store::parameter_ids;
use musicalqlang::ir::{module_f32, step_constants, ParamInfo, Program};
use std::collections::BTreeMap;

#[derive(Debug, PartialEq)]
pub struct MappedValue {
    pub normalized: f64,
    pub plain: f32,
}

pub struct ParameterMap<'a> {
    program: &'a Program,
    ids: BTreeMap<u32, u32>,
}

fn point(low: f32, high: f32, steps: u32, index: u32) -> f32 {
    if index == 0 {
        return low;
    }
    if index == steps {
        return high;
    }
    let (_, step) = step_constants(low, high, steps);
    module_f32("+", low, module_f32("*", index as f32, step)).min(high)
}

impl<'a> ParameterMap<'a> {
    pub fn new(program: &'a Program) -> Result<Self, String> {
        Ok(Self {
            program,
            ids: parameter_ids(program)?,
        })
    }

    fn range(&self, id: u32) -> Result<(&ParamInfo, f32, f32), String> {
        let index = *self
            .ids
            .get(&id)
            .ok_or_else(|| format!("unknown stable id {id}"))?;
        let info = &self.program.param_info[&(index as usize)];
        let (low, high) = info
            .range
            .ok_or_else(|| format!("stable id {id} has no declared range"))?;
        Ok((info, low, high))
    }

    pub fn from_normalized(&self, id: u32, normalized: f64) -> Result<MappedValue, String> {
        let (info, low, high) = self.range(id)?;
        if !normalized.is_finite() || !(0.0..=1.0).contains(&normalized) {
            return Err("normalized position must be finite in [0, 1]".into());
        }
        if let Some(steps) = info.steps {
            let index = (normalized * f64::from(steps)).round_ties_even() as u32;
            return Ok(MappedValue {
                normalized: f64::from(index) / f64::from(steps),
                plain: point(low, high, steps, index),
            });
        }
        let plain = if normalized == 0.0 {
            low
        } else if normalized == 1.0 {
            high
        } else {
            let a = f64::from(low);
            let width = f64::from(high) - a;
            let value = if info.log {
                a * (normalized * (width / a).ln_1p()).exp()
            } else {
                a + normalized * width
            };
            (value as f32).clamp(low, high)
        };
        Ok(MappedValue { normalized, plain })
    }

    pub fn from_plain(&self, id: u32, plain: f32) -> Result<MappedValue, String> {
        let (info, low, high) = self.range(id)?;
        if !plain.is_finite() || !(low..=high).contains(&plain) {
            return Err(format!("plain value must be finite in [{low}, {high}]"));
        }
        if let Some(steps) = info.steps {
            let mut below = 0;
            let mut above = steps;
            while above - below > 1 {
                let middle = below + (above - below) / 2;
                if point(low, high, steps, middle) <= plain {
                    below = middle;
                } else {
                    above = middle;
                }
            }
            let a = point(low, high, steps, below);
            let b = point(low, high, steps, above);
            let da = (f64::from(plain) - f64::from(a)).abs();
            let db = (f64::from(b) - f64::from(plain)).abs();
            let index = if da < db || (da == db && below % 2 == 0) {
                below
            } else {
                above
            };
            return Ok(MappedValue {
                normalized: f64::from(index) / f64::from(steps),
                plain: if index == below { a } else { b },
            });
        }
        let normalized = if plain == low {
            0.0
        } else if plain == high {
            1.0
        } else {
            let a = f64::from(low);
            let width = f64::from(high) - a;
            let offset = f64::from(plain) - a;
            if info.log {
                (offset / a).ln_1p() / (width / a).ln_1p()
            } else {
                offset / width
            }
            .clamp(0.0, 1.0)
        };
        Ok(MappedValue { normalized, plain })
    }
}
