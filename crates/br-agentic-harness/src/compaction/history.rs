use br_llm_messages::{AITurn, Error, ProjectedThread, Turn};

use crate::compaction::kept::{Kept, Written};

/// The thread of the kept request followed by the entries written since: the thread of the
/// request that the agent would send next.
pub(crate) fn next_history(kept: &Kept) -> Result<ProjectedThread, Error> {
    let mut history = kept.request.history().clone();
    for written in &kept.since {
        match written {
            Written::Input(turn) => history.push_turn(Turn::InputTurn(turn.clone()))?,
            Written::Entry {
                turn,
                agent,
                author,
                entry,
            } => {
                if history.turns().iter().any(|held| held.id() == *turn) {
                    history.push_entry(turn, (**entry).clone())?;
                } else {
                    let mut opened = AITurn::open(*turn, *agent, author.clone());
                    opened.push_entry((**entry).clone())?;
                    history.push_turn(Turn::AITurn(opened))?;
                }
            }
        }
    }
    Ok(history)
}
