use br_agentic_harness_contract::Instructions;

/// The heading under which the custom instruction follows the base instruction.
pub(crate) const CUSTOM_HEADING: &str = "## Additional instructions";

/// The instruction of a summary call: the base instruction, then the custom instruction, when
/// there is one, under a heading. The custom instruction never replaces the base.
pub(crate) fn instruction_text(instructions: &Instructions) -> String {
    match instructions.custom() {
        Some(custom) => format!("{}\n\n{CUSTOM_HEADING}\n\n{custom}", instructions.base()),
        None => instructions.base().to_owned(),
    }
}
