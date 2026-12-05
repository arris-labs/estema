#[path = "fixtures/consumer_replay.rs"]
mod replay;

#[test]
fn historical_copy_survives_shared_edit_then_blocks_its_datum_when_removed() {
    replay::replay_through_loss(|_, _, _| {});
}
