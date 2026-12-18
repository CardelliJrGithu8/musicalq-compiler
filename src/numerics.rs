use crate::{diagnostics::quoted, plan::FP_MODE, LANGUAGE_REVISION};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NumericalPolicy(());

pub fn policy() -> NumericalPolicy { NumericalPolicy(()) }

impl NumericalPolicy {
    pub const fn policy_id(&self) -> &'static str { "musicalq.scalar.windows-x64-sse2" }
    pub const fn policy_version(&self) -> u32 { 1 }
    pub const fn schema_version(&self) -> u32 { 1 }
    pub const fn fp_mode(&self) -> u32 { FP_MODE }

    pub fn json(&self) -> String {
        format!(concat!(
            "{{\"schema\":\"musicalqcompiler.numerical-policy\",\"version\":{schema_version},",
            "\"policy_id\":{policy_id},\"policy_version\":{policy_version},\"language_revision\":{language_revision},",
            "\"target\":{{\"triple\":\"x86_64-pc-windows-msvc\",\"baseline_isa\":\"sse2\",",
            "\"description_only\":true,\"host_capability_probe\":false}},",
            "\"scope\":[\"verified-scalar-plan\",\"internal-generated-kernels\",\"guarded-reference-evaluator\"],",
            "\"floating_point\":{{\"format\":\"binary32\",\"mxcsr\":{mxcsr},\"rounding\":\"nearest-ties-even\",",
            "\"exceptions\":\"masked\",\"ftz\":{ftz},\"daz\":{daz},",
            "\"caller_restore\":\"entire-mxcsr-on-normal-return\",",
            "\"arithmetic_equivalence\":\"exact-non-nan-bits-or-both-nan\",",
            "\"reassociation\":false,\"fma_contraction\":false,\"reciprocal_approximation\":false}},",
            "\"transport\":{{\"f32_negation\":\"sign-bit-xor\",",
            "\"selection\":\"eager-operands-exact-selected-word\",",
            "\"state_defaults_and_commits\":\"raw-u32\",\"bool\":\"canonical-0-or-1\"}},",
            "\"integers\":{{\"width\":32,\"neg_add_sub_mul\":\"wrapping-modulo-2^32\",",
            "\"ordering\":\"signed\",\"to_f32\":\"signed-nearest-ties-even-inside-policy-fp-window\"}},",
            "\"comparisons\":{{\"f32_eq_lt_le_gt_ge\":\"ordered\",\"f32_ne\":\"unordered-or-not-equal\",",
            "\"daz_operands\":\"subnormals-compared-as-signed-zero\"}},",
            "\"compiler_boundaries\":{{\"program_to_plan_initializers\":\"raw-u32-transport\",",
            "\"direct_frontend_fold_apis_in_policy\":false,\"explicit_frontend_fold_pass_adopted\":false,",
            "\"frontend_worker_mxcsr_inheritance\":\"not-established\"}},",
            "\"identity\":{{\"artifact_certificate\":false,\"full_cache_key\":false,",
            "\"changes_plan_or_layout_identity_bytes\":false}},",
            "\"evidence_limits\":{{\"report_only\":true,\"all_program_numerical_equivalence_proven\":false,",
            "\"runtime_qualification_added\":false,\"generated_dsp_execution_required\":false}}}}"
        ), schema_version=self.schema_version(), policy_id=quoted(self.policy_id()),
           policy_version=self.policy_version(), language_revision=quoted(LANGUAGE_REVISION),
           mxcsr=self.fp_mode(), ftz=self.fp_mode() & 0x8000 != 0, daz=self.fp_mode() & 0x40 != 0)
    }
}
