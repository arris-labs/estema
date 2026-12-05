use std::fmt::Debug;

use estema::reference::{EntityId, ReferenceOutcome, ReferenceReport, RoleRef};
use estema::runtime::{BlockReason, FeatureStatus, RebuildReport};
use serde::Deserialize;

use super::fixture;
use fixture::expected::*;

#[derive(Clone, Deserialize)]
pub struct ReplayVariant {
    pub name: String,
    pub diameter_mm: u32,
    pub height_mm: u32,
    pub incremental_calls: Vec<u64>,
    pub fresh_calls: Vec<u64>,
    pub candidates: Vec<EntityId>,
    pub outcome: ReplayOutcome,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReplayOutcome {
    Resolved { entity: EntityId },
    Ambiguous { at: u64 },
    Lost { at: u64, last_matched: EntityId },
}

use ReplayOutcome::{Ambiguous, Lost, Resolved};

pub fn assert_report<RefId: AsRef<str> + Clone + Debug + Eq>(
    runtime: &fixture::Runtime<RefId>,
    report: &RebuildReport<u64, RefId, fixture::Failure>,
    variant: &ReplayVariant,
) -> [Option<fixture::Output>; 4] {
    let picks = variant.picks();
    let lookup = |id| runtime.current_result(id).map(|result| &result.record);
    let pad = lookup(20).unwrap();
    let claims = &report.references[&30];
    let inputs = &runtime.feature(30).unwrap().references;
    assert_eq!(claims.len(), picks.len());
    assert_eq!(inputs.len(), picks.len());
    for &(name, id, role, _) in picks {
        let input = &inputs[name];
        let claim = &claims[name];
        assert_eq!(input.id.as_ref(), id);
        assert_eq!(
            claim,
            &ReferenceReport {
                reference: input.id.clone(),
                producer: pad.scope,
                source: RoleRef {
                    feature: 10,
                    role: role.into(),
                },
                candidates: variant.candidates.clone(),
                outcome: match variant.outcome {
                    Resolved { entity } => ReferenceOutcome::Resolved {
                        entity: pad.scope.entity(entity),
                    },
                    Ambiguous { at } => ReferenceOutcome::Ambiguous { at },
                    Lost { at, last_matched } => ReferenceOutcome::Lost {
                        at,
                        last_matched: Some(lookup(10).unwrap().scope.entity(last_matched)),
                    },
                },
            },
            "{name}: {report:#?}"
        );
    }

    [10, 20, 30, 40].map(|id| {
        if id == 30 && !matches!(variant.outcome, Resolved { .. }) {
            assert!(runtime.current_result(id).is_none());
            assert_eq!(
                report.statuses[&id],
                FeatureStatus::Blocked {
                    stale_revision: runtime
                        .stale_result(id)
                        .map(|result| result.record.scope.revision),
                    reason: BlockReason::UnresolvedReference { name: "rim".into() },
                }
            );
            None
        } else {
            let result = runtime.current_result(id).unwrap();
            assert_eq!(
                report.statuses[&id],
                FeatureStatus::Current {
                    revision: result.record.scope.revision
                }
            );
            Some(result.output.clone())
        }
    })
}

impl ReplayVariant {
    fn picks(&self) -> &[(&'static str, &'static str, &'static str, EntityId)] {
        if self.name == "merged" {
            &fixture::MERGE_PICKS
        } else {
            &[(
                "rim",
                fixture::FILLET_REFERENCE,
                fixture::SKETCH_CIRCLE,
                HISTORICAL_PICK,
            )]
        }
    }
}

pub fn variants() -> Vec<ReplayVariant> {
    #[derive(Deserialize)]
    struct ReplayExpectations {
        historical_pick: EntityId,
        variants: Vec<ReplayVariant>,
    }

    let expectations: ReplayExpectations =
        serde_json::from_str(include_str!("first_referenced_fillet.json")).unwrap();
    assert_eq!(expectations.historical_pick, HISTORICAL_PICK);
    expectations.variants
}

fn historical_graph(graph: &mut [fixture::AuthoredFeature]) {
    let pad = graph.iter_mut().find(|feature| feature.id == 20).unwrap();
    pad.parameters
        .insert("height_mm".into(), fixture::HISTORICAL.height_mm);
    let fillet = graph.iter_mut().find(|feature| feature.id == 30).unwrap();
    fillet.references.get_mut("rim").unwrap().recipe = fixture::capture_historical_recipe();
}

pub fn incremental(
    mock: &fixture::Mock,
    variant: &ReplayVariant,
    mut graph: Vec<fixture::AuthoredFeature>,
) -> (
    fixture::Runtime,
    RebuildReport<u64, &'static str, fixture::Failure>,
) {
    let name = &variant.name;
    let (runtime, report) = if name == "merged" {
        fixture::replay_merged_lineage_from_graph(mock, graph)
    } else {
        historical_graph(&mut graph);
        let mut runtime = fixture::Runtime::new(graph).unwrap();
        let mut evaluators = mock.evaluators();
        runtime.rebuild(&mut evaluators).unwrap();
        assert_eq!(mock.take_calls(), FIRST_BUILD_CALLS, "{name}");
        fixture::set_parameter(&mut runtime, 20, "height_mm", fixture::HEAD.height_mm);
        let mut report = runtime.rebuild(&mut evaluators).unwrap();
        if variant.diameter_mm != fixture::HEAD.diameter_mm {
            assert_eq!(mock.take_calls(), PAD_HEIGHT_CALLS, "{name}");
            fixture::set_parameter(&mut runtime, 10, "diameter_mm", variant.diameter_mm);
            report = runtime.rebuild(&mut evaluators).unwrap();
        }
        if variant.height_mm != fixture::HEAD.height_mm {
            assert_eq!(mock.take_calls(), DIAMETER_CALLS, "{name}");
            fixture::set_parameter(&mut runtime, 20, "height_mm", variant.height_mm);
            report = runtime.rebuild(&mut evaluators).unwrap();
        }
        assert_eq!(mock.take_calls(), variant.incremental_calls, "{name}");
        (runtime, report)
    };
    assert_eq!(report.order, variant.incremental_calls, "{name}");
    (runtime, report)
}
