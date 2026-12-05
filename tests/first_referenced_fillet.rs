use estema::regeneration_order;

#[path = "fixtures/first_referenced_fillet.rs"]
mod fixture;

#[test]
fn fixture_schedule() {
    // The existing planner takes explicit edges. Include the named input's producer
    // when projecting the authored graph onto that API.
    let mut graph: Vec<_> = fixture::GRAPH
        .iter()
        .map(|feature| {
            let mut dependencies = feature.dependencies.to_vec();
            dependencies.extend(feature.reference.iter().map(|reference| reference.producer));
            (feature.id, dependencies)
        })
        .collect();
    let sketch = fixture::GRAPH[0].id;

    assert_eq!(
        regeneration_order(graph.clone(), [sketch]).unwrap(),
        fixture::expected::DIAMETER_CALLS
    );

    graph.rotate_left(2);
    for (_, dependencies) in &mut graph {
        dependencies.extend_from_within(..);
    }
    assert_eq!(
        regeneration_order(graph, [sketch, sketch]).unwrap(),
        fixture::expected::DIAMETER_CALLS
    );
}
