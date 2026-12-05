use estema::reference::{EntityRef, ReferenceOutcome, ReferenceReport, ResultScope};
use estema::runtime::{BlockReason, FeatureFailure, FeatureStatus, RebuildReport};
use serde_json::{Value, json};

#[allow(dead_code)]
#[path = "../tests/fixtures/consumer_replay.rs"]
mod consumer_replay;
#[allow(dead_code)]
#[path = "../tests/fixtures/first_referenced_fillet.rs"]
mod fixture;
#[path = "../tests/fixtures/fillet_replay.rs"]
mod replay;

use fixture::{Failure, Mock, Runtime, set_parameter};

type Report = RebuildReport<u64, &'static str, Failure>;
type Evaluators<'a> =
    estema::runtime::Evaluators<'a, u64, fixture::Parameters, fixture::Output, Failure>;

fn main() {
    let variants = replay::variants();
    let mut report = sweep(&variants, false);
    assert_eq!(
        report,
        sweep(&variants, true),
        "shuffled feature storage changed the reports"
    );
    report.sort_all_objects();
    println!("{report}");
}

fn sweep(variants: &[replay::ReplayVariant], shuffled: bool) -> Value {
    let mut cases = Vec::new();
    for variant in variants {
        let mock = Mock::default();
        let (runtime, incremental) = replay::incremental(&mock, variant, graph(shuffled));
        cases.push(compare_replays(
            variant,
            &runtime,
            &incremental,
            shuffled,
            |_| {},
        ));
    }
    let edited = variants
        .iter()
        .find(|variant| variant.name == "edited")
        .unwrap();
    let tied_split = variants
        .iter()
        .find(|variant| variant.name == "tied_split")
        .unwrap();
    cases.push(reversed_split(edited, tied_split, shuffled));
    cases.push(failed_pad(shuffled));
    cases.push(consumer_replay::parity_reports(shuffled));
    json!(cases)
}

fn graph(shuffled: bool) -> Vec<fixture::AuthoredFeature> {
    let mut graph = fixture::authored_graph();
    if shuffled {
        graph.rotate_left(2);
    }
    graph
}

fn compare_replays(
    variant: &replay::ReplayVariant,
    runtime: &Runtime,
    incremental: &Report,
    shuffled: bool,
    configure_evaluators: impl FnOnce(&mut Evaluators<'_>),
) -> Value {
    let incremental_outputs = replay::assert_report(runtime, incremental, variant);
    let mut features = runtime.authored_graph().features;
    if shuffled {
        features.rotate_left(2);
    }
    let mut fresh_runtime = Runtime::new(features).unwrap();
    let mock = Mock::default();
    let mut evaluators = mock.evaluators();
    configure_evaluators(&mut evaluators);
    let fresh = fresh_runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(fresh.order, variant.fresh_calls, "{}", variant.name);
    assert_eq!(mock.take_calls(), variant.fresh_calls, "{}", variant.name);
    let fresh_outputs = replay::assert_report(&fresh_runtime, &fresh, variant);
    assert_eq!(incremental_outputs, fresh_outputs, "{}", variant.name);
    assert!(fresh_runtime.stale_result(30).is_none());
    if !matches!(variant.outcome, replay::ReplayOutcome::Resolved { .. }) {
        assert!(runtime.stale_result(30).is_some());
    }
    json!({
        "name": variant.name,
        "incremental": report_json(incremental),
        "fresh": report_json(&fresh),
    })
}

fn reversed_split(
    edited: &replay::ReplayVariant,
    tied_split: &replay::ReplayVariant,
    shuffled: bool,
) -> Value {
    let mut variant = tied_split.clone();
    variant.name = "reversed_split".into();
    variant.candidates.reverse();

    let mock = Mock::default();
    let (mut runtime, _) = replay::incremental(&mock, edited, graph(shuffled));
    let mut evaluators = mock.evaluators();
    reverse_pad_provenance(&mut evaluators);
    set_parameter(&mut runtime, 20, "height_mm", variant.height_mm);
    let incremental = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(incremental.order, variant.incremental_calls);
    assert_eq!(mock.take_calls(), variant.incremental_calls);
    compare_replays(
        &variant,
        &runtime,
        &incremental,
        shuffled,
        reverse_pad_provenance,
    )
}

fn reverse_pad_provenance(evaluators: &mut Evaluators<'_>) {
    let mut evaluate_pad = evaluators.remove("pad").unwrap();
    evaluators.insert(
        "pad".into(),
        Box::new(move |input| {
            let mut evaluated = evaluate_pad(input)?;
            evaluated.generated.reverse();
            Ok(evaluated)
        }),
    );
}

fn failed_pad(shuffled: bool) -> Value {
    let mut runtime = Runtime::new(graph(shuffled)).unwrap();
    let mock = Mock::default();
    let mut evaluators = mock.evaluators();
    runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(mock.take_calls(), fixture::expected::FIRST_BUILD_CALLS);
    let [pad_revision, fillet_revision] =
        [20, 30].map(|id| runtime.current_result(id).unwrap().record.scope.revision);

    set_parameter(&mut runtime, 20, "height_mm", fixture::HISTORICAL.height_mm);
    set_parameter(&mut runtime, 40, "size_mm", 6);
    mock.fail_next_pad();
    let report = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(report.order, fixture::expected::FAILED_PAD_CALLS);
    assert_eq!(mock.take_calls(), fixture::expected::FAILED_PAD_CALLS);
    assert_eq!(
        report.statuses[&20],
        FeatureStatus::Failed {
            stale_revision: Some(pad_revision),
            failure: FeatureFailure::Evaluation(Failure::PadRejected),
        }
    );
    assert_eq!(
        report.statuses[&30],
        FeatureStatus::Blocked {
            stale_revision: Some(fillet_revision),
            reason: BlockReason::Upstream { features: vec![20] },
        }
    );
    assert!(report.references.is_empty());
    assert_eq!(
        runtime.current_result(40).unwrap().output,
        fixture::Output::Independent { size_mm: 6 }
    );
    json!({"name": "failed_pad", "incremental": report_json(&report)})
}

fn report_json(report: &Report) -> Value {
    let mut references = serde_json::Map::new();
    for (feature, claims) in &report.references {
        let claims = claims
            .iter()
            .map(|(name, claim)| (name.clone(), reference_json(claim)))
            .collect();
        references.insert(feature.to_string(), Value::Object(claims));
    }
    let statuses: serde_json::Map<_, _> = report
        .statuses
        .iter()
        .map(|(feature, status)| (feature.to_string(), status_json(status)))
        .collect();
    json!({
        "dirty": report.dirty,
        "order": report.order,
        "references": references,
        "statuses": statuses,
    })
}

fn reference_json(claim: &ReferenceReport<u64, &str>) -> Value {
    let outcome = match claim.outcome {
        ReferenceOutcome::Resolved { entity } => {
            json!({"kind": "resolved", "entity": entity_json(entity)})
        }
        ReferenceOutcome::Ambiguous { at } => json!({"kind": "ambiguous", "at": at}),
        ReferenceOutcome::Lost { at, last_matched } => {
            json!({"kind": "lost", "at": at, "last_matched": last_matched.map(entity_json)})
        }
    };
    json!({
        "reference": claim.reference,
        "producer": scope_json(claim.producer),
        "source": claim.source,
        "candidates": claim.candidates,
        "outcome": outcome,
    })
}

fn scope_json(scope: ResultScope<u64>) -> Value {
    json!({"producer": scope.producer, "revision": scope.revision})
}

fn entity_json(entity: EntityRef<u64>) -> Value {
    json!({"result": scope_json(entity.result), "entity": entity.entity})
}

fn status_json(status: &FeatureStatus<u64, &str, Failure>) -> Value {
    match status {
        FeatureStatus::Current { revision } => json!({"kind": "current", "revision": revision}),
        FeatureStatus::Failed {
            stale_revision,
            failure: FeatureFailure::Evaluation(Failure::PadRejected),
        } => json!({
            "kind": "failed",
            "stale_revision": stale_revision,
            "failure": {"kind": "evaluation", "error": "pad_rejected"},
        }),
        FeatureStatus::Blocked {
            stale_revision,
            reason,
        } => {
            let reason = match reason {
                BlockReason::Upstream { features } => {
                    json!({"kind": "upstream", "features": features})
                }
                BlockReason::UnresolvedReference { name } => {
                    json!({"kind": "unresolved_reference", "name": name})
                }
                _ => panic!("unexpected fixture block reason: {reason:?}"),
            };
            json!({"kind": "blocked", "stale_revision": stale_revision, "reason": reason})
        }
        _ => panic!("unexpected fixture status: {status:?}"),
    }
}
