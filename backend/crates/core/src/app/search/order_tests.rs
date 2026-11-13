#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Tests of the stable-order rule (B-SRCH-09, A-M3-3): the same groups in any
//! arrival order end in the same list, a shown group never moves, and equal
//! ranks keep a fixed tie-break with no hash-map order.

use super::*;
use crate::domain::release::ReleaseIdentity;

fn identity(name: &str) -> ReleaseIdentity {
    ReleaseIdentity::HostedFile(name.to_owned())
}

/// Applies a batch of arrivals to a shown list, the way the client would.
fn arrive(
    mut list: Vec<(ReleaseIdentity, f32)>,
    batch: &[(ReleaseIdentity, f32)],
) -> Vec<(ReleaseIdentity, f32)> {
    let positions = insert_positions(&list, batch);
    for ((identity, rank), position) in batch.iter().zip(positions) {
        if let Some(position) = position {
            list.insert(position, (identity.clone(), *rank));
        }
    }
    list
}

fn names(list: &[(ReleaseIdentity, f32)]) -> Vec<String> {
    list.iter()
        .map(|(identity, _)| match identity {
            ReleaseIdentity::HostedFile(name) => name.clone(),
            ReleaseIdentity::InfoHash(hash) => hash.clone(),
            ReleaseIdentity::NameAndSize(name, _) => name.clone(),
        })
        .collect()
}

#[test]
fn three_arrival_orders_end_in_the_same_list() {
    let c1 = (identity("c1"), 0.9);
    let c2 = (identity("c2"), 0.5);
    let c3 = (identity("c3"), 0.7);
    let orders = [
        vec![c1.clone(), c2.clone(), c3.clone()],
        vec![c3.clone(), c2.clone(), c1.clone()],
        vec![c2.clone(), c1.clone(), c3.clone()],
    ];
    let mut lists = Vec::new();
    for order in orders {
        let mut list = Vec::new();
        for group in order {
            list = arrive(list, &[group]);
        }
        lists.push(names(&list));
    }
    assert_eq!(lists[0], lists[1]);
    assert_eq!(lists[1], lists[2]);
    assert_eq!(lists[0], vec!["c1", "c3", "c2"]);
}

#[test]
fn a_batch_keeps_the_same_order_as_one_by_one_arrivals() {
    let groups = vec![
        (identity("b"), 0.2),
        (identity("a"), 0.9),
        (identity("c"), 0.5),
    ];
    let batch = arrive(Vec::new(), &groups);
    let mut one_by_one = Vec::new();
    for group in groups {
        one_by_one = arrive(one_by_one, &[group]);
    }
    assert_eq!(names(&batch), names(&one_by_one));
    assert_eq!(names(&batch), vec!["a", "c", "b"]);
}

#[test]
fn a_shown_group_never_moves_when_more_arrive() {
    let mut shown = arrive(Vec::new(), &[(identity("a"), 0.5), (identity("b"), 0.4)]);
    // A better group arrives: it goes to the top, and a and b keep their
    // relative order.
    shown = arrive(shown, &[(identity("z"), 1.0)]);
    assert_eq!(names(&shown), vec!["z", "a", "b"]);
    // A worse group arrives: it goes to the end.
    shown = arrive(shown, &[(identity("y"), 0.1)]);
    assert_eq!(names(&shown), vec!["z", "a", "b", "y"]);
}

#[test]
fn an_already_shown_group_is_not_inserted_again() {
    let shown = vec![(identity("a"), 0.5)];
    let positions = insert_positions(&shown, &[(identity("a"), 0.5)]);
    assert_eq!(positions, vec![None]);
}

#[test]
fn equal_ranks_keep_arrival_order_and_do_not_interleave() {
    let mut shown = arrive(Vec::new(), &[(identity("first"), 0.5)]);
    shown = arrive(shown, &[(identity("second"), 0.5)]);
    shown = arrive(shown, &[(identity("third"), 0.5)]);
    assert_eq!(names(&shown), vec!["first", "second", "third"]);
}

#[test]
fn a_batch_of_equal_ranks_keeps_the_batch_order() {
    let batch = [
        (identity("x"), 0.3),
        (identity("y"), 0.3),
        (identity("z"), 0.3),
    ];
    let list = arrive(Vec::new(), &batch);
    assert_eq!(names(&list), vec!["x", "y", "z"]);
}

#[test]
fn the_positions_are_indices_into_the_growing_list() {
    // The second position must index the list after the first insertion.
    let shown = vec![(identity("a"), 0.5), (identity("b"), 0.1)];
    let batch = [(identity("x"), 0.3), (identity("y"), 0.9)];
    let positions = insert_positions(&shown, &batch);
    assert_eq!(positions, vec![Some(1), Some(0)]);
    let list = arrive(shown, &batch);
    assert_eq!(names(&list), vec!["y", "a", "x", "b"]);
}
