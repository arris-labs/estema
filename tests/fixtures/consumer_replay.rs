use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;

use estema::reference::{
    EntityRef, Generated, ReferenceOutcome, ReferenceRecipe, ResultRecord, ResultScope,
    capture_reference,
};
use estema::runtime::{self, BlockReason, EditError, EvaluationOutput, FeatureStatus};
use serde::Deserialize;
use serde_json::{Value, json};

type Parameters = BTreeMap<String, u64>;
pub type Feature = runtime::Feature<u64, Parameters, u64>;
type AuthoredGraph = runtime::AuthoredGraph<u64, Parameters, u64>;
type CachedResult = runtime::CachedResult<u64, Output>;
pub type Runtime = runtime::Runtime<u64, Parameters, u64, Output>;
pub type Report = runtime::RebuildReport<u64, u64, Infallible>;

pub const RECORDING: &str = include_str!("consumer_gate.json");

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    Source {
        diameter_um: u64,
    },
    Pattern {
        count: u64,
    },
    Cut {
        diameter_um: u64,
    },
    Datum {
        floor: EntityRef<u64>,
        diameter_um: u64,
    },
    Independent,
}

#[derive(Deserialize)]
pub struct Projection {
    source_feature: u64,
    pattern_feature: u64,
    cut_feature: u64,
    datum_feature: u64,
    independent_feature: u64,
    lineage: Lineage,
}

#[derive(Deserialize)]
struct Lineage {
    root_role: String,
    instance_role_prefix: String,
    first_pattern_copy: u64,
    entity_id_stride: u64,
}

impl Lineage {
    fn copy_role(&self, copy: u64) -> String {
        format!("{}{copy}", self.instance_role_prefix)
    }
}

pub struct Mock<'a> {
    pub projection: &'a Projection,
    pub calls: RefCell<Vec<u64>>,
}

impl Mock<'_> {
    pub fn rebuild(&self, runtime: &mut Runtime) -> Report {
        runtime
            .rebuild(&mut self.evaluators(runtime.revision()))
            .unwrap()
    }

    pub fn evaluators(
        &self,
        revision: u64,
    ) -> runtime::Evaluators<'_, u64, Parameters, Output, Infallible> {
        // The adapter uses successive allocations to make recycled pick handles detectable.
        let base = (revision + 1) * self.projection.lineage.entity_id_stride;
        let mut evaluators: runtime::Evaluators<'_, u64, Parameters, Output, Infallible> =
            BTreeMap::new();
        for key in ["source", "pattern", "cut", "datum", "independent"] {
            evaluators.insert(
                key.into(),
                Box::new(move |input| {
                    let p = self.projection;
                    self.calls.borrow_mut().push(input.feature);
                    let mut inventory = BTreeMap::new();
                    let mut roles = BTreeMap::new();
                    let mut generated = Vec::new();
                    let output = match key {
                        "source" => {
                            roles.insert(p.lineage.root_role.clone(), base);
                            inventory.insert(base, "face".into());
                            Output::Source {
                                diameter_um: input.parameters["counterbore_diameter_um"],
                            }
                        }
                        "pattern" => {
                            let source = input.upstream[&p.source_feature];
                            let count = input.parameters["count"];
                            // The authored count includes the original hole.
                            for copy in p.lineage.first_pattern_copy..count {
                                roles.insert(p.lineage.copy_role(copy), base + copy);
                                inventory.insert(base + copy, "face".into());
                            }
                            generated.push(Generated {
                                origin: source
                                    .record
                                    .scope
                                    .entity(source.record.roles[&p.lineage.root_role]),
                                outputs: inventory.keys().copied().collect(),
                            });
                            Output::Pattern { count }
                        }
                        "cut" => {
                            let pattern = input.upstream[&p.pattern_feature];
                            let Output::Pattern { count } = pattern.output else {
                                panic!("cut requires the pattern instances");
                            };
                            let Output::Source { diameter_um } =
                                input.upstream[&p.source_feature].output
                            else {
                                panic!("cut requires the source plate and hole parameters");
                            };
                            for copy in p.lineage.first_pattern_copy..count {
                                let role = p.lineage.copy_role(copy);
                                inventory.insert(base + copy, "face".into());
                                generated.push(Generated {
                                    origin: pattern
                                        .record
                                        .scope
                                        .entity(pattern.record.roles[&role]),
                                    outputs: vec![base + copy],
                                });
                            }
                            Output::Cut { diameter_um }
                        }
                        "datum" => {
                            let cut = input.upstream[&p.cut_feature];
                            let Output::Cut { diameter_um } = cut.output else {
                                panic!("datum requires a cut floor");
                            };
                            let floor = input.inputs["plane"];
                            assert_eq!(floor.result, cut.record.scope);
                            assert_eq!(cut.record.inventory[&floor.entity], "face");
                            Output::Datum { floor, diameter_um }
                        }
                        "independent" => Output::Independent,
                        _ => unreachable!(),
                    };
                    Ok(EvaluationOutput {
                        output,
                        inventory,
                        signatures: BTreeMap::new(),
                        roles,
                        generated,
                    })
                }),
            );
        }
        evaluators
    }
}

#[derive(Deserialize)]
pub struct ParameterEdit {
    feature: u64,
    parameter: String,
    value: u64,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    Build,
    Browse {
        through: u64,
    },
    Pick {
        copy: u64,
    },
    RequestSharedEdit {
        #[serde(flatten)]
        edit: ParameterEdit,
        comment: String,
        confirmation: String,
    },
    ApproveSharedEdit,
    SetParameter(ParameterEdit),
    SetReference {
        feature: u64,
        input: String,
        copy: u64,
        producer: Option<u64>,
    },
    SaveReload,
    Insert {
        feature: u64,
        index: usize,
        dependencies: Option<Vec<u64>>,
    },
    Reorder {
        feature: u64,
        index: usize,
    },
    Remove {
        feature: u64,
    },
    SetSuppressed {
        feature: u64,
        suppressed: bool,
    },
    SetRollback {
        marker: Option<u64>,
    },
}

fn floor_pick(pattern: &ResultRecord<u64>, cut: &ResultRecord<u64>, role: &str) -> EntityRef<u64> {
    let origin = pattern.scope.entity(pattern.roles[role]);
    let row = cut
        .generated
        .iter()
        .find(|row| row.origin == origin)
        .unwrap();
    cut.scope.entity(row.outputs[0])
}

fn capture_current_floor(
    runtime: &Runtime,
    p: &Projection,
    copy: u64,
) -> (EntityRef<u64>, ReferenceRecipe<u64>) {
    let lookup = |id| runtime.current_result(id).map(|result| &result.record);
    let pattern = lookup(p.pattern_feature).unwrap();
    let cut = lookup(p.cut_feature).unwrap();
    let floor = floor_pick(pattern, cut, &p.lineage.copy_role(copy));
    (floor, capture_reference(floor, lookup).unwrap())
}

impl Action {
    pub fn apply_edit(
        self,
        runtime: &mut Runtime,
        p: &Projection,
        inserted: &Feature,
        expected: &mut AuthoredGraph,
    ) -> Result<(), EditError<u64>> {
        match self {
            Self::SetParameter(edit) => {
                let feature = expected
                    .features
                    .iter_mut()
                    .find(|f| f.id == edit.feature)
                    .unwrap();
                feature.parameters.insert(edit.parameter, edit.value);
                runtime
                    .set_parameters(edit.feature, feature.parameters.clone())
                    .map_err(EditError::Graph)
            }
            Self::SetReference {
                feature,
                input,
                copy,
                producer,
            } => {
                let (_, mut recipe) = capture_current_floor(runtime, p, copy);
                if let Some(producer) = producer {
                    recipe.producer = producer;
                }
                runtime.set_reference(feature, &input, recipe.clone())?;
                let feature = expected
                    .features
                    .iter_mut()
                    .find(|f| f.id == feature)
                    .unwrap();
                feature.references.get_mut(&input).unwrap().recipe = recipe;
                Ok(())
            }
            Self::Insert {
                feature,
                index,
                dependencies,
            } => {
                assert_eq!(feature, inserted.id);
                let mut feature = inserted.clone();
                if let Some(dependencies) = dependencies {
                    feature.dependencies = dependencies;
                }
                runtime.insert_feature(index, feature.clone())?;
                expected.features.insert(index, feature);
                Ok(())
            }
            Self::Reorder { feature, index } => {
                runtime.reorder_feature(feature, index)?;
                let previous = expected
                    .features
                    .iter()
                    .position(|f| f.id == feature)
                    .unwrap();
                let feature = expected.features.remove(previous);
                expected.features.insert(index, feature);
                Ok(())
            }
            Self::Remove { feature } => {
                runtime.remove_feature(feature)?;
                expected.features.retain(|f| f.id != feature);
                expected.suppressed.remove(&feature);
                Ok(())
            }
            Self::SetSuppressed {
                feature,
                suppressed,
            } => {
                runtime
                    .set_suppressed(feature, suppressed)
                    .map_err(EditError::Graph)?;
                if suppressed {
                    expected.suppressed.insert(feature);
                } else {
                    expected.suppressed.remove(&feature);
                }
                Ok(())
            }
            Self::SetRollback { marker } => {
                runtime
                    .set_rollback_marker(marker)
                    .map_err(EditError::Graph)?;
                expected.rollback_marker = marker;
                Ok(())
            }
            _ => panic!("a client action cannot stage an authored edit"),
        }
    }
}

fn status_json(status: &FeatureStatus<u64, u64, Infallible>) -> Value {
    match status {
        FeatureStatus::Current { revision } => json!({"kind": "current", "revision": revision}),
        FeatureStatus::Suppressed { stale_revision } => {
            json!({"kind": "suppressed", "stale_revision": stale_revision})
        }
        FeatureStatus::BeyondRollback { stale_revision } => {
            json!({"kind": "beyond_rollback", "stale_revision": stale_revision})
        }
        FeatureStatus::Blocked {
            stale_revision,
            reason: BlockReason::Upstream { features },
        } => json!({
            "kind": "blocked",
            "stale_revision": stale_revision,
            "reason": {"kind": "upstream", "features": features},
        }),
        FeatureStatus::Blocked {
            stale_revision,
            reason: BlockReason::UnresolvedReference { name },
        } => json!({
            "kind": "blocked",
            "stale_revision": stale_revision,
            "reason": {"kind": "unresolved_reference", "name": name},
        }),
        _ => panic!("unexpected consumer replay status {status:?}"),
    }
}

fn scope_json(scope: ResultScope<u64>) -> Value {
    json!({"producer": scope.producer, "revision": scope.revision})
}

fn entity_json(entity: EntityRef<u64>) -> Value {
    json!({"result": scope_json(entity.result), "entity": entity.entity})
}

pub fn assert_report(
    name: &str,
    runtime: &Runtime,
    report: &Report,
    pending_dirty_roots: &BTreeSet<u64>,
    calls: &[u64],
    expected: &Value,
) {
    assert_eq!(report.order, calls, "{name}");
    for (id, status) in &report.statuses {
        match status {
            FeatureStatus::Current { revision } => {
                let current = runtime.current_result(*id).unwrap();
                assert_eq!(current.record.scope.revision, *revision, "{name}");
                assert!(runtime.stale_result(*id).is_none(), "{name}");
            }
            FeatureStatus::Blocked { stale_revision, .. }
            | FeatureStatus::Suppressed { stale_revision }
            | FeatureStatus::BeyondRollback { stale_revision } => {
                assert!(runtime.current_result(*id).is_none(), "{name}");
                assert_eq!(
                    runtime
                        .stale_result(*id)
                        .map(|result| result.record.scope.revision),
                    *stale_revision,
                    "{name}"
                );
            }
            _ => panic!("unexpected consumer replay status {status:?}"),
        }
    }
    let mut actual = report_json(runtime, report);
    actual["pending_dirty_roots"] = json!(pending_dirty_roots);
    assert_eq!(&actual, expected, "{name}");
}

fn report_json(runtime: &Runtime, report: &Report) -> Value {
    let statuses: BTreeMap<_, _> = report
        .statuses
        .iter()
        .map(|(id, status)| (id, status_json(status)))
        .collect();
    let claims: Vec<_> = report
        .references
        .iter()
        .flat_map(|(consumer, references)| {
            references.iter().map(move |(name, claim)| {
                let outcome = match claim.outcome {
                    ReferenceOutcome::Resolved { entity } => {
                        json!({"kind": "resolved", "entity": entity_json(entity)})
                    }
                    ReferenceOutcome::Lost { at, last_matched } => {
                        json!({"kind": "lost", "at": at, "last_matched": last_matched.map(entity_json)})
                    }
                    _ => panic!("unexpected consumer replay claim {claim:?}"),
                };
                json!({
                    "consumer": consumer,
                    "name": name,
                    "reference": claim.reference,
                    "producer": scope_json(claim.producer),
                    "source": claim.source,
                    "candidates": claim.candidates,
                    "outcome": outcome
                })
            })
        })
        .collect();
    json!({
        "revision": runtime.revision(),
        "authored_order": runtime.authored_order(),
        "rollback_marker": runtime.rollback_marker(),
        "suppressed": runtime.authored_graph().suppressed,
        "dirty_roots": runtime.dirty(),
        "affected": report.dirty,
        "calls": report.order,
        "statuses": statuses,
        "claims": claims,
    })
}

pub fn result_views(
    runtime: &Runtime,
    ids: &[u64],
) -> BTreeMap<u64, (Option<CachedResult>, Option<CachedResult>)> {
    ids.iter()
        .map(|&id| {
            (
                id,
                (
                    runtime.current_result(id).cloned(),
                    runtime.stale_result(id).cloned(),
                ),
            )
        })
        .collect()
}

fn check_rejected_edit(
    runtime: &mut Runtime,
    p: &Projection,
    inserted: &Feature,
    ids: &[u64],
    edit: &Value,
) {
    use estema::GraphError;

    let original = runtime.authored_graph();
    let results = result_views(runtime, ids);
    let dirty = runtime.dirty().clone();
    let revision = runtime.revision();
    if let Some(setup) = edit.get("setup") {
        let setup: Action = serde_json::from_value(setup.clone()).unwrap();
        let mut expected = original.clone();
        setup
            .apply_edit(runtime, p, inserted, &mut expected)
            .unwrap();
        assert_eq!(runtime.authored_graph(), expected);
    }
    let before = runtime.authored_graph();
    let action: Action = serde_json::from_value(edit["action"].clone()).unwrap();
    let error = action
        .apply_edit(runtime, p, inserted, &mut before.clone())
        .unwrap_err();
    let error = match error {
        EditError::Graph(GraphError::DuplicateFeature(feature)) => {
            json!({"kind": "duplicate_feature", "feature": feature})
        }
        EditError::Graph(GraphError::UnknownDependency {
            feature,
            dependency,
        }) => {
            json!({"kind": "unknown_dependency", "feature": feature, "dependency": dependency})
        }
        EditError::OrderViolation {
            feature,
            dependency,
        } => {
            json!({"kind": "order_violation", "feature": feature, "dependency": dependency})
        }
        EditError::PositionOutOfBounds { index, len } => {
            json!({"kind": "position_out_of_bounds", "index": index, "len": len})
        }
        EditError::RollbackMarker { feature } => {
            json!({"kind": "rollback_marker", "feature": feature})
        }
        _ => panic!("unexpected consumer edit error {error:?}"),
    };
    assert_eq!(error, edit["error"], "{edit}");
    assert_eq!(runtime.authored_graph(), before, "{edit}");
    assert_eq!(runtime.dirty(), &dirty, "{edit}");
    assert_eq!(runtime.revision(), revision, "{edit}");
    assert_eq!(result_views(runtime, ids), results, "{edit}");

    if let Some(setup) = edit.get("setup") {
        let feature = setup["feature"].as_u64().unwrap();
        let position = original
            .features
            .iter()
            .position(|f| f.id == feature)
            .unwrap();
        runtime.reorder_feature(feature, position).unwrap();
        assert_eq!(runtime.authored_graph(), original, "{edit}");
        assert_eq!(runtime.dirty(), &dirty, "{edit}");
    }
}

fn normalize_entity(mut entity: EntityRef<u64>, stride: u64) -> EntityRef<u64> {
    entity.result.revision = 0;
    entity.entity %= stride;
    entity
}

// Compare the mock geometry and lineage after removing run-local scopes and allocations.
fn normalize_result(result: &CachedResult, stride: u64) -> CachedResult {
    let mut result = result.clone();
    result.record.scope.revision = 0;
    result.record.inventory = result
        .record
        .inventory
        .into_iter()
        .map(|(id, kind)| (id % stride, kind))
        .collect();
    for entity in result.record.roles.values_mut() {
        *entity %= stride;
    }
    for generated in &mut result.record.generated {
        generated.origin = normalize_entity(generated.origin, stride);
        for output in &mut generated.outputs {
            *output %= stride;
        }
    }
    if let Output::Datum { floor, .. } = &mut result.output {
        *floor = normalize_entity(*floor, stride);
    }
    result
}

fn check_fresh_reload(
    runtime: &Runtime,
    mock: &Mock<'_>,
    check: &mut impl FnMut(&str, &Runtime, &Report),
) {
    let p = mock.projection;
    let graph = runtime.authored_graph();
    let encoded = serde_json::to_string(&graph).unwrap();
    let mut fresh = Runtime::from_authored_graph(serde_json::from_str(&encoded).unwrap()).unwrap();
    let ids: BTreeSet<_> = runtime.authored_order().iter().copied().collect();
    assert_eq!(fresh.authored_graph(), graph);
    assert_eq!(fresh.revision(), 0);
    assert_eq!(fresh.dirty(), &ids);
    assert!(
        ids.iter()
            .all(|&id| fresh.current_result(id).is_none() && fresh.stale_result(id).is_none())
    );

    let report = mock.rebuild(&mut fresh);
    let calls = mock.calls.take();
    assert_eq!(calls, ids.iter().copied().collect::<Vec<_>>());
    assert_eq!(report.order, calls);
    assert_eq!(report.dirty, ids);
    assert_eq!(fresh.revision(), 1);
    assert!(fresh.dirty().is_empty());
    assert_eq!(fresh.authored_graph(), graph);

    let stride = p.lineage.entity_id_stride;
    for id in ids {
        assert_eq!(report.statuses[&id], FeatureStatus::Current { revision: 1 });
        assert!(fresh.stale_result(id).is_none());
        assert_eq!(
            normalize_result(fresh.current_result(id).unwrap(), stride),
            normalize_result(runtime.current_result(id).unwrap(), stride)
        );
    }

    let input = &runtime.feature(p.datum_feature).unwrap().references["plane"];
    let claim = runtime.resolve(input.id, &input.recipe).unwrap();
    let reloaded = &report.references[&p.datum_feature]["plane"];
    assert_eq!(claim.reference, reloaded.reference);
    assert_eq!(claim.source, reloaded.source);
    assert_eq!(claim.producer.producer, reloaded.producer.producer);
    assert_eq!(
        claim
            .candidates
            .iter()
            .map(|id| id % stride)
            .collect::<Vec<_>>(),
        reloaded
            .candidates
            .iter()
            .map(|id| id % stride)
            .collect::<Vec<_>>()
    );
    let ReferenceOutcome::Resolved { entity: original } = claim.outcome else {
        panic!("the repaired reference should resolve before reload");
    };
    let ReferenceOutcome::Resolved { entity: restored } = reloaded.outcome else {
        panic!("the repaired reference should resolve after reload");
    };
    assert_eq!(
        normalize_entity(original, stride),
        normalize_entity(restored, stride)
    );
    check("fresh_reload", &fresh, &report);
}

pub fn replay_through(
    last_transition: &str,
    check: impl FnMut(&str, &Runtime, &Report),
) -> Runtime {
    let fixture = serde_json::from_str(RECORDING).unwrap();
    replay_recording(
        &fixture,
        last_transition,
        false,
        |_, mock, runtime| mock.rebuild(runtime),
        check,
    )
}

#[allow(dead_code)] // Used by examples/report_parity.rs.
pub fn parity_reports(shuffled: bool) -> Value {
    let fixture: Value = serde_json::from_str(RECORDING).unwrap();
    let last = fixture["portable"]["transitions"]
        .as_array()
        .unwrap()
        .last()
        .unwrap();
    let mut reports = Vec::new();
    replay_recording(
        &fixture,
        last["name"].as_str().unwrap(),
        shuffled,
        |_, mock, runtime| mock.rebuild(runtime),
        |name, runtime, report| {
            reports.push(json!({"name": name, "report": report_json(runtime, report)}));
        },
    );
    json!({
        "name": "consumer_gate",
        "source_revision": fixture["source"]["revision"],
        "reports": reports,
    })
}

pub fn replay_recording(
    fixture: &Value,
    last_transition: &str,
    shuffled: bool,
    mut rebuild: impl FnMut(&str, &Mock<'_>, &mut Runtime) -> Report,
    mut check: impl FnMut(&str, &Runtime, &Report),
) -> Runtime {
    let p: Projection = serde_json::from_value(fixture["projection"].clone()).unwrap();
    let portable = &fixture["portable"];
    let mut features: Vec<Feature> = serde_json::from_value(portable["features"].clone()).unwrap();
    let inserted: Feature = serde_json::from_value(portable["inserted_feature"].clone()).unwrap();
    let mut runtime = if shuffled {
        let authored_order: Vec<_> = features.iter().map(|feature| feature.id).collect();
        features.rotate_left(2);
        let mut runtime = Runtime::new(features).unwrap();
        // The unordered constructor chooses a schedule. Restore the source
        // history before replaying any edits or evaluating any features.
        for (index, id) in authored_order.into_iter().enumerate() {
            runtime.reorder_feature(id, index).unwrap();
        }
        runtime
    } else {
        Runtime::new_ordered(features).unwrap()
    };
    let mut ids = runtime.authored_order().to_vec();
    ids.push(inserted.id);
    let mock = Mock {
        projection: &p,
        calls: RefCell::default(),
    };

    let mut retained = None;
    let mut pick = None;
    let mut pending = None;
    let mut independent = None;
    let invalid_edits = portable["invalid_edits"].as_array().unwrap();
    let unchanged_recipe = &portable["additional_cases"]["unchanged_recipe"];
    let portable = portable["transitions"].as_array().unwrap();
    let native = fixture["source"]["transitions"].as_array().unwrap();
    assert_eq!(portable.len(), native.len());
    let mut rejected = 0;
    for (transition, source) in portable.iter().zip(native) {
        let name = transition["name"].as_str().unwrap();
        assert_eq!(source["name"], name);
        let mut expected_graph = runtime.authored_graph();
        let previous_results = result_views(&runtime, &ids);
        let previous_revision = runtime.revision();
        let mut approved_diameter = None;
        let action: Action = serde_json::from_value(transition["action"].clone()).unwrap();
        match action {
            Action::Build => {}
            Action::Browse { through } => {
                assert_eq!(through, p.cut_feature);
                retained = Some(
                    [p.source_feature, p.pattern_feature, through]
                        .map(|id| runtime.current_result(id).unwrap().record.clone()),
                );
            }
            Action::Pick { copy } => {
                assert_eq!(source["client"]["copy"], copy);
                let historical_name = &fixture["source"]["historical_floors"][copy.to_string()];
                assert_eq!(&source["client"]["name"], historical_name);
                let role = p.lineage.copy_role(copy);
                assert!(
                    native[0]["evaluation"]["floors"]
                        .as_array()
                        .unwrap()
                        .contains(&json!({"copy": copy, "name": historical_name, "role": role}))
                );

                let records = retained.take().unwrap();
                let [_, pattern, cut] = &records;
                let floor = floor_pick(pattern, cut, &role);
                let recipe = capture_reference(floor, |id| {
                    records.iter().find(|record| record.scope.producer == id)
                })
                .unwrap();
                let encoded = serde_json::to_string(&recipe).unwrap();
                let restored: ReferenceRecipe<u64> = serde_json::from_str(&encoded).unwrap();
                assert_eq!(restored, recipe);
                assert_eq!(
                    restored,
                    runtime.feature(p.datum_feature).unwrap().references["plane"].recipe
                );
                drop(records);
                pick = Some((floor, restored));
            }
            Action::RequestSharedEdit {
                edit,
                comment,
                confirmation,
            } => {
                assert_eq!(edit.feature, p.source_feature);
                assert_eq!(source["client"]["comment"], comment);
                assert_eq!(source["client"]["confirmation"], confirmation);
                assert_eq!(source["client"]["pick"], native[2]["client"]["name"]);
                assert_eq!(source["client"]["proposed_command"], native[4]["command"]);
                assert!(pick.is_some());
                pending = Some(edit);
            }
            Action::ApproveSharedEdit => {
                let edit: ParameterEdit = pending.take().unwrap();
                approved_diameter = Some(edit.value);
                Action::SetParameter(edit)
                    .apply_edit(&mut runtime, &p, &inserted, &mut expected_graph)
                    .unwrap();
            }
            Action::SetReference {
                ref input, copy, ..
            } => {
                let role = p.lineage.copy_role(copy);
                let floor_name =
                    &source["command"]["edit_feature"]["edit"]["inputs"][input]["topo"];
                assert!(floor_name.is_string());
                assert!(
                    source["evaluation"]["floors"]
                        .as_array()
                        .unwrap()
                        .contains(&json!({"copy": copy, "name": floor_name, "role": role}))
                );
                action
                    .apply_edit(&mut runtime, &p, &inserted, &mut expected_graph)
                    .unwrap();
            }
            Action::SaveReload => check_fresh_reload(&runtime, &mock, &mut check),
            edit => edit
                .apply_edit(&mut runtime, &p, &inserted, &mut expected_graph)
                .unwrap(),
        }

        assert_eq!(runtime.authored_graph(), expected_graph, "{name}");
        assert_eq!(runtime.revision(), previous_revision, "{name}");
        assert_eq!(result_views(&runtime, &ids), previous_results, "{name}");
        if name == "insert_unused" {
            // Duplicate rejection must preserve the pending insertion.
            let duplicate = invalid_edits
                .iter()
                .find(|edit| edit["error"]["kind"] == "duplicate_feature")
                .unwrap();
            check_rejected_edit(&mut runtime, &p, &inserted, &ids, duplicate);
        }
        if name == "remove_unused" {
            let encoded = serde_json::to_string(&runtime.authored_graph()).unwrap();
            let fresh =
                Runtime::from_authored_graph(serde_json::from_str(&encoded).unwrap()).unwrap();
            assert_eq!(fresh.authored_graph(), expected_graph);
            assert!(fresh.feature(inserted.id).is_none());
        }

        let pending_dirty_roots = runtime.dirty().clone();
        let report = rebuild(name, &mock, &mut runtime);
        let calls = mock.calls.take();
        assert_eq!(runtime.authored_graph(), expected_graph, "{name}");
        assert_report(
            name,
            &runtime,
            &report,
            &pending_dirty_roots,
            &calls,
            &transition["expected"],
        );
        check(name, &runtime, &report);
        if name == "initial" {
            independent = runtime.current_result(p.independent_feature).cloned();
            assert_eq!(independent.as_ref().unwrap().output, Output::Independent);
        }
        assert_eq!(
            runtime.current_result(p.independent_feature),
            independent.as_ref(),
            "{name}"
        );
        if calls.contains(&inserted.id) {
            assert_eq!(
                runtime.current_result(inserted.id).unwrap().output,
                Output::Independent,
                "{name}"
            );
        }
        for (id, (current, stale)) in previous_results {
            if runtime.feature(id).is_none() {
                assert!(runtime.current_result(id).is_none(), "{name}");
                assert!(runtime.stale_result(id).is_none(), "{name}");
            } else if !calls.contains(&id) {
                let cached = runtime
                    .current_result(id)
                    .or_else(|| runtime.stale_result(id));
                assert_eq!(cached, current.as_ref().or(stale.as_ref()), "{name}");
            }
        }

        if let Some(diameter_um) = approved_diameter {
            let (historical, recipe) = pick.as_ref().unwrap();
            let input = &runtime.feature(p.datum_feature).unwrap().references["plane"];
            let claim = runtime.resolve(input.id, recipe).unwrap();
            assert_eq!(claim, report.references[&p.datum_feature]["plane"]);
            let ReferenceOutcome::Resolved { entity } = claim.outcome else {
                panic!("copy 3 should survive the diameter edit");
            };
            assert_ne!(entity.result.revision, historical.result.revision);
            assert_ne!(entity.entity, historical.entity);
            assert_eq!(
                runtime.current_result(p.datum_feature).unwrap().output,
                Output::Datum {
                    floor: entity,
                    diameter_um
                }
            );
        }
        if name == "remove_copy_3" {
            let (historical, recipe) = pick.take().unwrap();
            let input = &runtime.feature(p.datum_feature).unwrap().references["plane"];
            let claim = runtime.resolve(input.id, &recipe).unwrap();
            assert_eq!(claim, report.references[&p.datum_feature]["plane"]);
            let ReferenceOutcome::Lost { at, last_matched } = claim.outcome else {
                panic!("copy 3 should be lost after reducing the count");
            };
            assert_eq!(
                json!({
                    "copy": historical.entity % p.lineage.entity_id_stride,
                    "missing_role": claim.source,
                    "reference": claim.reference,
                    "candidates": claim.candidates,
                    "at": at,
                    "last_matched": last_matched.map(entity_json),
                }),
                fixture["projection"]["projected_loss"]
            );
            let pattern = &runtime.current_result(p.pattern_feature).unwrap().record;
            assert!(!pattern.roles.contains_key(&claim.source.role));
        }
        if matches!(
            name,
            "repair_to_copy_1" | "restore_copy_3" | "restore_cut" | "restore_head"
        ) {
            let claim = &report.references[&p.datum_feature]["plane"];
            let ReferenceOutcome::Resolved { entity } = claim.outcome else {
                panic!("the repaired datum should resolve after {name}");
            };
            let (floor, recipe) = capture_current_floor(&runtime, &p, 1);
            let input = &runtime.feature(p.datum_feature).unwrap().references["plane"];
            let diameter_um =
                runtime.feature(p.source_feature).unwrap().parameters["counterbore_diameter_um"];
            assert_eq!(input.recipe, recipe);
            assert_eq!(entity, floor);
            assert_eq!(
                runtime.current_result(p.datum_feature).unwrap().output,
                Output::Datum { floor, diameter_um },
                "{name}"
            );
            if name == "restore_copy_3" {
                assert_ne!(capture_current_floor(&runtime, &p, 3).0, floor);
            }
        }

        for edit in invalid_edits.iter().filter(|edit| edit["at"] == name) {
            check_rejected_edit(&mut runtime, &p, &inserted, &ids, edit);
            rejected += 1;
        }
        if unchanged_recipe["after"] == name {
            let before = result_views(&runtime, &ids);
            let action: Action =
                serde_json::from_value(unchanged_recipe["action"].clone()).unwrap();
            action
                .apply_edit(&mut runtime, &p, &inserted, &mut expected_graph)
                .unwrap();
            let pending = runtime.dirty().clone();
            let report = mock.rebuild(&mut runtime);
            assert_report(
                "unchanged_recipe",
                &runtime,
                &report,
                &pending,
                &mock.calls.take(),
                &unchanged_recipe["expected"],
            );
            assert_eq!(runtime.authored_graph(), expected_graph);
            assert_eq!(result_views(&runtime, &ids), before);
            check("unchanged_recipe", &runtime, &report);
        }
        if name == last_transition {
            if transition == portable.last().unwrap() {
                assert_eq!(rejected, invalid_edits.len());
            }
            return runtime;
        }
    }
    panic!("unknown ending transition {last_transition}")
}
