//! The stable-order rule of ARCHITECTURE section 6.
//!
//! > Ordering is stable while results arrive: a group keeps its position once
//! > shown; new groups are inserted by rank, and the client marks them as new.
//!
//! [`insert_positions`] is the pure function that decides where each arriving
//! group goes. It is the only ordering decision on the search path: the client
//! applies the positions and never re-sorts (`ACCEPTANCE.md` B-SRCH-09,
//! A-M3-3), and the final order equals the stable sort of the same groups, so
//! nothing jumps at `done`.

use crate::domain::release::ReleaseIdentity;

/// Where each new group goes in the current list.
///
/// `current` is the list as it is shown, `(identity, rank)` best first. Each
/// entry of `new_groups` gets the index it should be inserted at, applied in
/// order: the first position indexes the current list, the second indexes the
/// list with the first insertion made, and so on. The positions are computed
/// against the current list plus the arrivals placed before it, so arrivals
/// do not displace each other either.
///
/// A group already in `current` is `None`: it keeps its position, and the
/// caller merges the new offers into the group it already shows (stability —
/// a late offer of a shown release never reorders the list).
///
/// The result is the directive's `Vec<usize>` with the two meanings split by
/// the type, because "no insert" and "append at the end" are both legal
/// indices otherwise and a group would silently disappear.
pub fn insert_positions(
    current: &[(ReleaseIdentity, f32)],
    new_groups: &[(ReleaseIdentity, f32)],
) -> Vec<Option<usize>> {
    // The list as it will be once the earlier arrivals of this batch are
    // placed: current ranks plus the already-placed new ones.
    let mut ranks: Vec<f32> = current.iter().map(|(_, rank)| *rank).collect();
    let mut positions = Vec::with_capacity(new_groups.len());
    for (identity, rank) in new_groups {
        if current.iter().any(|(shown, _)| shown == identity) {
            positions.push(None);
            continue;
        }
        let position = insert_index(&ranks, *rank);
        ranks.insert(position, *rank);
        positions.push(Some(position));
    }
    positions
}

/// The first index whose rank is strictly lower than `rank`, or the end.
///
/// Inserting there keeps the list sorted by rank descending, and an equal rank
/// stays after the entries already placed (stability).
fn insert_index(ranks: &[f32], rank: f32) -> usize {
    ranks
        .iter()
        .position(|existing| *existing < rank)
        .unwrap_or(ranks.len())
}

#[cfg(test)]
#[path = "order_tests.rs"]
mod tests;
