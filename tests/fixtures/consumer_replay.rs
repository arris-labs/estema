use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;

use estema::reference::{
    EntityRef, Generated, ReferenceOutcome, ReferenceRecipe, ResultScope, capture_reference,
};
use estema::runtime::{self, BlockReason, EvaluationOutput, FeatureStatus};
use serde::Deserialize;
use serde_json::{Value, json};

type Parameters = BTreeMap<String, u64>;
type Feature = runtime::Feature<u64, Parameters, u64>;
pub type Runtime = runtime::Runtime<u64, Parameters, u64, Output>;
pub type Report = runtime::RebuildReport<u64, u64, Infallible>;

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
        // The adapter uses successive allocations to make recycled pick handles detectable.
        let base = (runtime.revision() + 1) * self.projection.lineage.entity_id_stride;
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
        runtime.rebuild(&mut evaluators).unwrap()
    }
}

#[derive(Deserialize)]
struct ParameterEdit {
    feature: u64,
    parameter: String,
    value: u64,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Action {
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
}

fn status_json(status: &FeatureStatus<u64, u64, Infallible>) -> Value {
    match status {
        FeatureStatus::Current { revision } => json!({"kind": "current", "revision": revision}),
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

fn assert_report(
    name: &str,
    runtime: &Runtime,
    report: &Report,
    pending_dirty_roots: &BTreeSet<u64>,
    calls: &[u64],
    expected: &Value,
) {
    assert_eq!(report.order, calls, "{name}");
    let authored = runtime.authored_graph();
    let statuses: BTreeMap<_, _> = report
        .statuses
        .iter()
        .map(|(id, status)| {
            match status {
                FeatureStatus::Current { revision } => {
                    let current = runtime.current_result(*id).unwrap();
                    assert_eq!(current.record.scope.revision, *revision, "{name}");
                    assert!(runtime.stale_result(*id).is_none(), "{name}");
                }
                FeatureStatus::Blocked { stale_revision, .. } => {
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
            (id, status_json(status))
        })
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
    assert_eq!(
        &json!({
            "revision": runtime.revision(),
            "authored_order": runtime.authored_order(),
            "rollback_marker": runtime.rollback_marker(),
            "suppressed": authored.suppressed,
            "pending_dirty_roots": pending_dirty_roots,
            "dirty_roots": runtime.dirty(),
            "affected": report.dirty,
            "calls": calls,
            "statuses": statuses,
            "claims": claims,
        }),
        expected,
        "{name}"
    );
}

pub fn replay_through_loss(check: impl Fn(&str, &Runtime, &Report)) {
    let fixture: Value = serde_json::from_str(include_str!("consumer_gate.json")).unwrap();
    let p: Projection = serde_json::from_value(fixture["projection"].clone()).unwrap();
    let features: Vec<Feature> =
        serde_json::from_value(fixture["portable"]["features"].clone()).unwrap();
    let mut runtime = Runtime::new_ordered(features).unwrap();
    let mock = Mock {
        projection: &p,
        calls: RefCell::default(),
    };

    let mut retained = None;
    let mut pick = None;
    let mut pending = None;
    let mut independent = None;
    let mut successful_datum = None;
    let portable = fixture["portable"]["transitions"].as_array().unwrap();
    let native = fixture["source"]["transitions"].as_array().unwrap();
    for (index, name) in [
        "initial",
        "browse_pattern",
        "pick_copy_3",
        "request_shared_diameter",
        "approve_shared_diameter",
        "remove_copy_3",
    ]
    .into_iter()
    .enumerate()
    {
        let transition = &portable[index];
        let source = &native[index];
        assert_eq!(transition["name"], name);
        assert_eq!(source["name"], name);
        let mut expected_graph = runtime.authored_graph();
        let mut approved_diameter = None;
        let edit = match serde_json::from_value(transition["action"].clone()).unwrap() {
            Action::Build => None,
            Action::Browse { through } => {
                assert_eq!(through, p.cut_feature);
                retained = Some(
                    [p.source_feature, p.pattern_feature, through]
                        .map(|id| runtime.current_result(id).unwrap().record.clone()),
                );
                None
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
                let origin = pattern.scope.entity(pattern.roles[&role]);
                let row = cut
                    .generated
                    .iter()
                    .find(|row| row.origin == origin)
                    .unwrap();
                let floor = cut.scope.entity(row.outputs[0]);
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
                None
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
                None
            }
            Action::ApproveSharedEdit => {
                let edit = pending.take().unwrap();
                approved_diameter = Some(edit.value);
                Some(edit)
            }
            Action::SetParameter(edit) => Some(edit),
        };
        if let Some(edit) = edit {
            let feature = expected_graph
                .features
                .iter_mut()
                .find(|f| f.id == edit.feature)
                .unwrap();
            *feature.parameters.get_mut(&edit.parameter).unwrap() = edit.value;
            runtime
                .set_parameters(edit.feature, feature.parameters.clone())
                .unwrap();
        }
        let pending_dirty_roots = runtime.dirty().clone();
        let report = mock.rebuild(&mut runtime);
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
        }
        assert_eq!(
            runtime.current_result(p.independent_feature),
            independent.as_ref(),
            "{name}"
        );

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
            let datum = runtime.current_result(p.datum_feature).unwrap();
            assert_eq!(
                datum.output,
                Output::Datum {
                    floor: entity,
                    diameter_um
                }
            );
            successful_datum = Some(datum.clone());
        }
    }

    let (historical, recipe) = pick.unwrap();
    let input = &runtime.feature(p.datum_feature).unwrap().references["plane"];
    let claim = runtime.resolve(input.id, &recipe).unwrap();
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
    assert_eq!(
        runtime.stale_result(p.datum_feature),
        successful_datum.as_ref()
    );
}
