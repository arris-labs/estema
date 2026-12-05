use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use estema::reference::{
    EntityId, EntityRef, Generated, ReferenceOutcome, ReferencePath, ReferenceRecipe,
    ReferenceReport, ResultRecord, ResultScope, RoleRef, Signature, capture_reference,
};
use estema::runtime::{self, Evaluation, EvaluationError, EvaluationOutput};

pub struct Feature {
    pub id: u64,
    pub evaluator: &'static str,
    pub dependencies: &'static [u64],
    pub parameter: (&'static str, u32),
    pub reference: Option<NamedReference>,
}

pub struct NamedReference {
    pub name: &'static str,
    pub producer: u64,
}

pub const GRAPH: [Feature; 4] = [
    Feature {
        id: 10,
        evaluator: "sketch",
        dependencies: &[],
        parameter: ("diameter_mm", 10),
        reference: None,
    },
    Feature {
        id: 20,
        evaluator: "pad",
        dependencies: &[10],
        parameter: ("height_mm", 8),
        reference: None,
    },
    Feature {
        id: 30,
        evaluator: "fillet",
        dependencies: &[],
        parameter: ("radius_mm", 1),
        reference: Some(NamedReference {
            name: "rim",
            producer: 20,
        }),
    },
    Feature {
        id: 40,
        evaluator: "independent",
        dependencies: &[],
        parameter: ("size_mm", 5),
        reference: None,
    },
];

pub const SKETCH_CIRCLE: &str = "circle";
pub const FILLET_REFERENCE: &str = "fillet rim";
pub const RIM_SIGNATURE_SCHEMA: &str = "pad.rim.centroid_x_um.v1";

pub struct Revision {
    pub id: u64,
    pub sketch_revision: u64,
    pub diameter_mm: u32,
    pub height_mm: u32,
    pub sketch_inventory: &'static [(u64, &'static str)],
    pub sketch_roles: &'static [(&'static str, u64)],
    pub pad_inventory: &'static [(u64, &'static str)],
    pub pad_signatures: &'static [(u64, i64)],
    pad_history: PadHistory,
}

enum PadHistory {
    ByOrigin(&'static [(EntityId, &'static [EntityId])]),
    ByOutput(&'static [(EntityId, &'static [EntityId])]),
}

pub const HISTORICAL: Revision = Revision {
    id: 1,
    sketch_revision: 1,
    diameter_mm: 10,
    height_mm: 6,
    sketch_inventory: &[(7, "sketch_entity")],
    sketch_roles: &[(SKETCH_CIRCLE, 7)],
    pad_inventory: &[(70, "edge")],
    pad_signatures: &[(70, 0)],
    pad_history: PadHistory::ByOrigin(&[(7, &[70])]),
};

pub const HEAD: Revision = Revision {
    id: 2,
    sketch_revision: 1,
    diameter_mm: 10,
    height_mm: 8,
    sketch_inventory: &[(7, "sketch_entity")],
    sketch_roles: &[(SKETCH_CIRCLE, 7)],
    pad_inventory: &[(81, "edge")],
    pad_signatures: &[],
    pad_history: PadHistory::ByOrigin(&[(7, &[81])]),
};

pub const EDITED: Revision = Revision {
    id: 3,
    sketch_revision: 3,
    diameter_mm: 12,
    height_mm: 8,
    sketch_inventory: &[(9, "sketch_entity"), (11, "sketch_entity")],
    sketch_roles: &[(SKETCH_CIRCLE, 9), ("other", 11)],
    pad_inventory: &[(92, "edge"), (91, "edge")],
    pad_signatures: &[(91, -200)],
    pad_history: PadHistory::ByOrigin(&[(9, &[91]), (11, &[92])]),
};

pub const LOST: Revision = Revision {
    id: 4,
    height_mm: 9,
    pad_inventory: &[(92, "edge")],
    pad_signatures: &[(92, 0)],
    pad_history: PadHistory::ByOrigin(&[(11, &[92])]),
    ..EDITED
};

pub const SPLIT: Revision = Revision {
    id: 5,
    height_mm: 10,
    pad_inventory: &[(83, "edge"), (92, "edge"), (86, "face"), (82, "edge")],
    pad_signatures: &[(82, 0), (83, 0)],
    pad_history: PadHistory::ByOrigin(&[(9, &[82, 82, 86]), (11, &[92]), (9, &[83, 82])]),
    ..EDITED
};

pub const UNIQUE_SPLIT: Revision = Revision {
    id: 6,
    height_mm: 11,
    pad_signatures: &[(82, -600), (83, 0)],
    ..SPLIT
};

pub const MERGE_PICKS: [(&str, &str, &str, EntityId); 2] = [
    ("rim", FILLET_REFERENCE, SKETCH_CIRCLE, 91),
    ("other_rim", "fillet other rim", "other", 92),
];

pub const MERGED: Revision = Revision {
    id: 7,
    sketch_revision: 7,
    diameter_mm: 14,
    height_mm: EDITED.height_mm,
    sketch_inventory: &[
        (13, "sketch_entity"),
        (15, "sketch_entity"),
        (17, "sketch_entity"),
    ],
    sketch_roles: &[(SKETCH_CIRCLE, 13), ("other", 15), ("lookalike", 17)],
    pad_inventory: &[(84, "edge"), (85, "edge")],
    pad_signatures: &[(85, -200)],
    pad_history: PadHistory::ByOrigin(&[(13, &[84, 84]), (15, &[84]), (17, &[85])]),
};

pub const WEAK_PROVENANCE: Revision = Revision {
    id: 8,
    height_mm: 12,
    pad_signatures: &[(83, 0), (82, 0), (92, 0)],
    pad_history: PadHistory::ByOutput(&[
        (83, &[11, 9]),
        (86, &[9]),
        (82, &[9]),
        (83, &[9]),
        (92, &[11]),
    ]),
    ..SPLIT
};

fn inventory(rows: &[(EntityId, &str)]) -> BTreeMap<EntityId, String> {
    rows.iter()
        .map(|&(entity, kind)| (entity, kind.into()))
        .collect()
}

fn rim_signature(value: i64) -> Signature {
    Signature {
        schema: RIM_SIGNATURE_SCHEMA.into(),
        value,
    }
}

fn signatures(rows: &[(EntityId, i64)]) -> BTreeMap<EntityId, Signature> {
    rows.iter()
        .map(|&(entity, value)| (entity, rim_signature(value)))
        .collect()
}

fn roles(rows: &[(&str, EntityId)]) -> BTreeMap<String, EntityId> {
    rows.iter()
        .map(|&(role, entity)| (role.into(), entity))
        .collect()
}

fn generated(revision: &Revision, sketch: ResultScope<u64>) -> Vec<Generated<u64>> {
    match revision.pad_history {
        PadHistory::ByOrigin(rows) => rows
            .iter()
            .map(|&(origin, outputs)| Generated {
                origin: sketch.entity(origin),
                outputs: outputs.to_vec(),
            })
            .collect(),
        PadHistory::ByOutput(rows) => rows
            .iter()
            .flat_map(|&(output, origins)| {
                origins.iter().map(move |&origin| Generated {
                    origin: sketch.entity(origin),
                    outputs: vec![output],
                })
            })
            .collect(),
    }
}

pub fn precise_weak_provenance(pad: &ResultRecord<u64>) -> ResultRecord<u64> {
    let mut precise = pad.clone();
    precise
        .generated
        .retain(|row| row.origin.entity != 9 || row.outputs != [83]);
    precise
}

/// Convert the mock adapter's table rows to the geometry-free public records.
pub fn reference_records(revision: &Revision) -> [ResultRecord<u64>; 2] {
    let sketch_scope = ResultScope {
        producer: GRAPH[0].id,
        revision: revision.sketch_revision,
    };
    let sketch = ResultRecord {
        scope: sketch_scope,
        inventory: inventory(revision.sketch_inventory),
        signatures: BTreeMap::new(),
        roles: roles(revision.sketch_roles),
        generated: Vec::new(),
    };
    let pad = ResultRecord {
        scope: ResultScope {
            producer: GRAPH[1].id,
            revision: revision.id,
        },
        inventory: inventory(revision.pad_inventory),
        signatures: signatures(revision.pad_signatures),
        roles: Default::default(),
        generated: generated(revision, sketch_scope),
    };
    [sketch, pad]
}

pub type Parameters = BTreeMap<String, u32>;
pub type AuthoredFeature = runtime::Feature<u64, Parameters, &'static str>;
pub type Runtime<RefId = &'static str> = runtime::Runtime<u64, Parameters, RefId, Output>;

pub fn authored_graph() -> Vec<AuthoredFeature> {
    GRAPH
        .iter()
        .map(|feature| {
            let (parameter, value) = feature.parameter;
            let references = feature
                .reference
                .iter()
                .map(|input| {
                    let recipe = ReferenceRecipe {
                        expected_kind: "edge".into(),
                        producer: input.producer,
                        path: ReferencePath::GeneratedFromRole {
                            source: RoleRef {
                                feature: 10,
                                role: SKETCH_CIRCLE.into(),
                            },
                        },
                        signature: Some(rim_signature(0)),
                    };
                    (
                        input.name.into(),
                        runtime::NamedReference {
                            id: FILLET_REFERENCE,
                            recipe,
                        },
                    )
                })
                .collect();
            AuthoredFeature {
                id: feature.id,
                evaluator: feature.evaluator.into(),
                parameters: BTreeMap::from([(parameter.into(), value)]),
                dependencies: feature.dependencies.to_vec(),
                references,
            }
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    Sketch {
        diameter_mm: u32,
    },
    Pad {
        diameter_mm: u32,
        height_mm: u32,
    },
    Fillet {
        radius_mm: u32,
        rim: EntityId,
    },
    TwoRimFillet {
        radius_mm: u32,
        rim: EntityId,
        other_rim: EntityId,
    },
    Independent {
        size_mm: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    PadRejected,
}

#[derive(Default)]
pub struct Mock {
    calls: RefCell<Vec<u64>>,
    pad_error: Cell<Option<EvaluationError<Failure>>>,
    interrupt_independent: Cell<bool>,
}

impl Mock {
    pub fn take_calls(&self) -> Vec<u64> {
        self.calls.take()
    }

    pub fn fail_next_pad(&self) {
        self.pad_error
            .set(Some(EvaluationError::Failed(Failure::PadRejected)));
    }

    pub fn interrupt_next_pad(&self) {
        self.pad_error.set(Some(EvaluationError::Interrupted));
    }

    pub fn interrupt_next_independent(&self) {
        self.interrupt_independent.set(true);
    }

    pub fn evaluators(&self) -> runtime::Evaluators<'_, u64, Parameters, Output, Failure> {
        let mut evaluators = runtime::Evaluators::new();
        for feature in &GRAPH {
            let key = feature.evaluator;
            evaluators.insert(key.into(), Box::new(move |input| self.evaluate(key, input)));
        }
        evaluators
    }

    fn evaluate(
        &self,
        key: &str,
        input: Evaluation<'_, u64, Parameters, Output>,
    ) -> Result<EvaluationOutput<u64, Output>, EvaluationError<Failure>> {
        self.calls.borrow_mut().push(input.feature);
        let parameters = input.parameters;
        let output = match key {
            "sketch" => {
                let diameter_mm = parameters["diameter_mm"];
                let revision = [HEAD, EDITED, MERGED]
                    .into_iter()
                    .find(|row| row.diameter_mm == diameter_mm)
                    .expect("fixture sketch diameter");
                return Ok(EvaluationOutput {
                    output: Output::Sketch { diameter_mm },
                    inventory: inventory(revision.sketch_inventory),
                    signatures: BTreeMap::new(),
                    roles: roles(revision.sketch_roles),
                    generated: Vec::new(),
                });
            }
            "pad" => {
                if let Some(error) = self.pad_error.take() {
                    return Err(error);
                }
                let height_mm = parameters["height_mm"];
                let sketch = input.upstream[&10];
                let Output::Sketch { diameter_mm } = sketch.output else {
                    panic!("pad requires the sketch output");
                };
                let revision = [
                    HISTORICAL,
                    HEAD,
                    EDITED,
                    LOST,
                    SPLIT,
                    UNIQUE_SPLIT,
                    MERGED,
                    WEAK_PROVENANCE,
                ]
                .into_iter()
                .find(|row| row.diameter_mm == diameter_mm && row.height_mm == height_mm)
                .expect("fixture pad dimensions");
                return Ok(EvaluationOutput {
                    output: Output::Pad {
                        diameter_mm,
                        height_mm,
                    },
                    inventory: inventory(revision.pad_inventory),
                    signatures: signatures(revision.pad_signatures),
                    roles: BTreeMap::new(),
                    generated: generated(&revision, sketch.record.scope),
                });
            }
            "fillet" => {
                let pad = &input.upstream[&20].record;
                let pad_edge = |edge: EntityRef<u64>| {
                    assert_eq!(edge.result, pad.scope);
                    assert_eq!(pad.inventory[&edge.entity], "edge");
                    edge.entity
                };
                let radius_mm = parameters["radius_mm"];
                let rim = pad_edge(input.inputs["rim"]);
                if let Some(&other_rim) = input.inputs.get("other_rim") {
                    assert_eq!(input.inputs.len(), 2);
                    Output::TwoRimFillet {
                        radius_mm,
                        rim,
                        other_rim: pad_edge(other_rim),
                    }
                } else {
                    Output::Fillet { radius_mm, rim }
                }
            }
            "independent" => {
                if self.interrupt_independent.take() {
                    return Err(EvaluationError::Interrupted);
                }
                Output::Independent {
                    size_mm: parameters["size_mm"],
                }
            }
            _ => panic!("unknown fixture evaluator {key}"),
        };
        Ok(EvaluationOutput {
            output,
            inventory: BTreeMap::new(),
            signatures: BTreeMap::new(),
            roles: BTreeMap::new(),
            generated: Vec::new(),
        })
    }
}

pub const COMMENT_REFERENCE: &str = "widen pad comment";

pub fn find_result(records: &[ResultRecord<u64>], producer: u64) -> Option<&ResultRecord<u64>> {
    records
        .iter()
        .find(|record| record.scope.producer == producer)
}

pub fn capture_historical_recipe() -> ReferenceRecipe<u64> {
    let records = reference_records(&HISTORICAL);
    let pick = records[1].scope.entity(expected::HISTORICAL_PICK);
    capture_reference(pick, |producer| find_result(&records, producer)).unwrap()
}

pub fn set_parameter<RefId>(runtime: &mut Runtime<RefId>, feature: u64, key: &str, value: u32) {
    let mut parameters = runtime.feature(feature).unwrap().parameters.clone();
    *parameters.get_mut(key).unwrap() = value;
    runtime.set_parameters(feature, parameters).unwrap();
}

pub fn apply_widen_comment<RefId>(
    runtime: &mut Runtime<RefId>,
    recipe: &ReferenceRecipe<u64>,
) -> ReferenceReport<u64, &'static str> {
    let claim = runtime.resolve(COMMENT_REFERENCE, recipe).unwrap();
    if matches!(claim.outcome, ReferenceOutcome::Resolved { .. }) {
        // The consumer interprets the sketch role and the comment text.
        let RoleRef { feature, role } = &claim.source;
        assert_eq!((*feature, role.as_str()), (10, SKETCH_CIRCLE));
        let key = "diameter_mm";
        let diameter = runtime.feature(*feature).unwrap().parameters[key];
        set_parameter(runtime, *feature, key, diameter + 2);
    }
    claim
}

/// Replay the retained pick and its comment through the 12 mm rebuild.
pub fn replay_widen_comment(
    mock: &Mock,
) -> (Runtime, runtime::RebuildReport<u64, &'static str, Failure>) {
    let mut graph = authored_graph();
    graph[1]
        .parameters
        .insert("height_mm".into(), HISTORICAL.height_mm);
    graph.rotate_left(2);
    graph
        .iter_mut()
        .for_each(|feature| feature.dependencies.extend_from_within(..));
    let mut runtime = Runtime::new(graph).unwrap();
    let mut evaluators = mock.evaluators();
    runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(mock.take_calls(), expected::FIRST_BUILD_CALLS);
    let retained = [10, 20].map(|id| runtime.current_result(id).unwrap().record.clone());
    assert_eq!(retained, reference_records(&HISTORICAL));

    set_parameter(&mut runtime, 20, "height_mm", HEAD.height_mm);
    runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(mock.take_calls(), expected::PAD_HEIGHT_CALLS);
    assert_eq!(
        [10, 20].map(|id| runtime.current_result(id).unwrap().record.clone()),
        reference_records(&HEAD)
    );
    assert!(runtime.dirty().is_empty());
    let head_state = (
        runtime.revision(),
        runtime.rollback_marker(),
        runtime.dirty().clone(),
    );
    let independent = runtime.current_result(40).unwrap().clone();

    let pick = retained[1].scope.entity(expected::HISTORICAL_PICK);
    let recipe = capture_reference(pick, |producer| find_result(&retained, producer)).unwrap();
    let serialized = serde_json::to_string(&recipe).unwrap();
    drop(retained);
    let restored = serde_json::from_str(&serialized).unwrap();
    assert_eq!(recipe, restored);
    assert_eq!(
        head_state,
        (
            runtime.revision(),
            runtime.rollback_marker(),
            runtime.dirty().clone()
        )
    );
    assert_eq!(mock.take_calls(), expected::NO_OP_CALLS);

    let claim = apply_widen_comment(&mut runtime, &restored);
    assert_eq!(claim.reference, COMMENT_REFERENCE);
    assert_eq!(
        claim.outcome,
        ReferenceOutcome::Resolved {
            entity: runtime
                .current_result(20)
                .unwrap()
                .record
                .scope
                .entity(expected::HEAD_WINNER),
        }
    );
    assert_eq!(runtime.feature(10).unwrap().parameters["diameter_mm"], 12);
    assert_eq!(
        runtime.feature(30).unwrap().references["rim"].recipe,
        restored
    );
    let rebuilt = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(rebuilt.order, expected::DIAMETER_CALLS, "{rebuilt:#?}");
    assert_eq!(rebuilt.dirty, [10, 20, 30].into(), "{rebuilt:#?}");
    assert_eq!(mock.take_calls(), expected::DIAMETER_CALLS, "{rebuilt:#?}");
    assert_eq!(
        [10, 20].map(|id| runtime.current_result(id).unwrap().record.clone()),
        reference_records(&EDITED)
    );
    assert_eq!(runtime.current_result(40).unwrap(), &independent);
    (runtime, rebuilt)
}

pub fn replay_merged_lineage(
    mock: &Mock,
) -> (Runtime, runtime::RebuildReport<u64, &'static str, Failure>) {
    replay_merged_lineage_from_graph(mock, authored_graph())
}

pub fn replay_merged_lineage_from_graph(
    mock: &Mock,
    mut graph: Vec<AuthoredFeature>,
) -> (Runtime, runtime::RebuildReport<u64, &'static str, Failure>) {
    let sketch = graph.iter_mut().find(|feature| feature.id == 10).unwrap();
    sketch
        .parameters
        .insert("diameter_mm".into(), EDITED.diameter_mm);
    let retained = reference_records(&EDITED);
    let fillet = graph.iter_mut().find(|feature| feature.id == 30).unwrap();
    fillet.references = MERGE_PICKS
        .into_iter()
        .map(|(name, id, role, entity)| {
            let pick = retained[1].scope.entity(entity);
            let recipe =
                capture_reference(pick, |producer| find_result(&retained, producer)).unwrap();
            assert_eq!(
                recipe.path,
                ReferencePath::GeneratedFromRole {
                    source: RoleRef {
                        feature: 10,
                        role: role.into()
                    },
                }
            );
            let stored = serde_json::to_string(&recipe).unwrap();
            let restored = serde_json::from_str(&stored).unwrap();
            assert_eq!(recipe, restored);
            (
                name.into(),
                runtime::NamedReference {
                    id,
                    recipe: restored,
                },
            )
        })
        .collect();
    drop(retained);
    assert_eq!(mock.take_calls(), expected::NO_OP_CALLS);

    let mut runtime = Runtime::new(graph).unwrap();
    let mut evaluators = mock.evaluators();
    let initial = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(mock.take_calls(), expected::FIRST_BUILD_CALLS);
    let pad = &runtime.current_result(20).unwrap().record;
    assert_eq!(initial.references[&30].len(), MERGE_PICKS.len());
    for (name, id, role, entity) in MERGE_PICKS {
        assert_eq!(
            initial.references[&30][name],
            ReferenceReport {
                reference: id,
                producer: pad.scope,
                source: RoleRef {
                    feature: 10,
                    role: role.into()
                },
                candidates: vec![entity],
                outcome: ReferenceOutcome::Resolved {
                    entity: pad.scope.entity(entity)
                },
            }
        );
    }
    assert_eq!(
        runtime.current_result(30).unwrap().output,
        Output::TwoRimFillet {
            radius_mm: 1,
            rim: 91,
            other_rim: 92,
        }
    );
    let independent = runtime.current_result(40).unwrap().clone();

    set_parameter(&mut runtime, 10, "diameter_mm", MERGED.diameter_mm);
    let rebuilt = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(rebuilt.dirty, [10, 20, 30].into(), "{rebuilt:#?}");
    assert_eq!(rebuilt.order, expected::DIAMETER_CALLS, "{rebuilt:#?}");
    assert_eq!(mock.take_calls(), expected::DIAMETER_CALLS, "{rebuilt:#?}");
    assert_eq!(runtime.current_result(40), Some(&independent));
    (runtime, rebuilt)
}

pub mod expected {
    pub const HISTORICAL_PICK: u64 = 70;
    pub const HEAD_WINNER: u64 = 81;
    pub const EDITED_WINNER: u64 = 91;
    pub const UNRELATED_EDGE: u64 = 92;
    pub const LAST_ORIGIN: u64 = 9;
    pub const SPLIT_CANDIDATES: &[u64] = &[82, 83];
    pub const SPLIT_WINNER: u64 = 83;
    pub const MERGED_WINNER: u64 = 84;
    pub const MERGED_UNRELATED_EDGE: u64 = 85;

    // Each entry denotes one evaluator call, in dispatch order.
    pub const FIRST_BUILD_CALLS: &[u64] = &[10, 20, 30, 40];
    pub const PAD_HEIGHT_CALLS: &[u64] = &[20, 30];
    pub const DIAMETER_CALLS: &[u64] = &[10, 20, 30];
    pub const RADIUS_CALLS: &[u64] = &[30];
    pub const NO_OP_CALLS: &[u64] = &[];
    pub const FAILED_PAD_CALLS: &[u64] = &[20, 40];
    pub const INTERRUPTED_CALLS: &[u64] = &[10, 20];
    pub const UNRESOLVED_PAD_CALLS: &[u64] = &[20];
}
