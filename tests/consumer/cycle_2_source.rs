//! Included by ArriX's pinned `core_pattern` test in a disposable worktree.

use super::*;
use arrix_core::MeshDetail;
use arrix_doc::Node;
use serde::Deserialize;
use serde_json::{Value, json};

const AUX: u64 = 11;

#[derive(Deserialize)]
struct Transition {
    name: String,
    action: Action,
    expected: Expected,
}

#[derive(Deserialize)]
struct Expected {
    authored_order: Vec<u64>,
    rollback_marker: Option<u64>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Action {
    Build,
    Browse {
        through: u64,
    },
    Pick {
        copy: u32,
    },
    RequestSharedEdit {
        feature: u64,
        parameter: Parameter,
        value: u32,
        comment: String,
        confirmation: String,
    },
    ApproveSharedEdit,
    SetParameter {
        feature: u64,
        parameter: Parameter,
        value: u32,
    },
    SetReference {
        feature: u64,
        input: String,
        copy: u32,
    },
    SaveReload,
    Insert {
        feature: u64,
        index: usize,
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

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Parameter {
    CounterboreDiameterUm,
    Count,
}

#[derive(Deserialize)]
struct Projection {
    pattern_native_feature: u64,
    datum_native_feature: u64,
    source_hole_native_feature: u64,
    source_plate_native_feature: u64,
    independent_native_feature: u64,
    inserted_native_feature: u64,
    pattern_feature: u64,
    cut_feature: u64,
    datum_feature: u64,
    source_feature: u64,
    independent_feature: u64,
    inserted_feature: u64,
    lineage: Lineage,
}

#[derive(Deserialize)]
struct Lineage {
    root_role: String,
    instance_role_prefix: String,
    first_pattern_copy: u32,
}

impl Projection {
    fn edit_parameter(&self, feature: u64, parameter: Parameter, value: u32) -> Command {
        let (source, native, key, expression) = match parameter {
            Parameter::CounterboreDiameterUm => (
                self.source_feature,
                HOLE,
                "cb-diameter",
                format!("{} mm", f64::from(value) / 1000.0),
            ),
            Parameter::Count => (self.pattern_feature, PATTERN, "count", value.to_string()),
        };
        assert_eq!(feature, source);
        edit(
            native,
            FeatureEdit {
                params: [(key.into(), Some(Expr::parse(&expression).unwrap()))].into(),
                ..FeatureEdit::default()
            },
        )
    }

    fn native_history(&self, expected: &Expected) -> Vec<FeatureId> {
        // ArriX's single pattern feature instantiates and cuts. Place AUX
        // after it when the portable order places AUX after the instancer.
        expected
            .authored_order
            .iter()
            .flat_map(|id| {
                if *id == self.independent_feature {
                    vec![fid(AXIS)]
                } else if *id == self.source_feature {
                    [PLATE_SKETCH, PLATE, DATUM, POINTS, HOLE].map(fid).to_vec()
                } else if *id == self.pattern_feature {
                    vec![fid(PATTERN)]
                } else if *id == self.cut_feature {
                    vec![]
                } else if *id == self.datum_feature {
                    vec![fid(FLOOR)]
                } else {
                    assert_eq!(*id, self.inserted_feature);
                    vec![fid(AUX)]
                }
            })
            .collect()
    }

    fn native_rollback(&self, expected: &Expected) -> Option<usize> {
        expected.rollback_marker.map(|marker| {
            assert_eq!(marker, self.pattern_feature);
            self.native_history(expected)
                .iter()
                .position(|&id| id == fid(PATTERN))
                .unwrap()
        })
    }
}

fn edit(feature: u64, edit: FeatureEdit) -> Command {
    Command::EditFeature {
        feature: fid(feature),
        edit,
    }
}

fn copy_index(name: &PersistentName) -> Option<u32> {
    let [NameStep::Instance { feature, index }, ..] = &name.chain[..] else {
        return None;
    };
    if *feature != fid(PATTERN) || name.kind != TopoKind::Face || name.root != copy_floor(1).root {
        return None;
    }
    assert_eq!(*name, copy_floor(*index));
    Some(*index)
}

fn copy_floors(evaluator: &mut Evaluator, count: u32) -> BTreeMap<u32, PersistentName> {
    let mut floors = BTreeMap::new();
    let body = evaluator
        .final_bodies()
        .iter()
        .find(|body| body.slot.feature == fid(PLATE))
        .unwrap()
        .clone();
    let mesh = evaluator.mesh(&body, MeshDetail::Coarse).unwrap();
    for face in &mesh.faces {
        if let Some(copy) = copy_index(&face.name) {
            assert!(floors.insert(copy, face.name.clone()).is_none());
        }
    }
    assert_eq!(
        floors.keys().copied().collect::<Vec<_>>(),
        (1..count).collect::<Vec<_>>()
    );
    floors
}

#[derive(Debug, PartialEq)]
struct Geometry {
    floors: BTreeMap<u32, PersistentName>,
    volume_milli_mm3: Option<i64>,
    datum_origin_um: Option<[i64; 3]>,
}

fn geometry(
    evaluator: &mut Evaluator,
    evaluation: &Evaluation,
    count: u32,
    diameter_um: u32,
    datum_copy: u32,
) -> Geometry {
    let mut floors = BTreeMap::new();
    let volume_milli_mm3 = if matches!(
        evaluation.outcome(fid(PATTERN)),
        Some(FeatureOutcome::Ok { .. })
    ) {
        let measured = volume(evaluation, PATTERN);
        let radius_mm = f64::from(diameter_um) / 2000.0;
        let removed_per_hole = PI * (radius_mm * radius_mm * 2.0 + 4.0 * 2.0);
        assert!(near(
            measured,
            PLATE_VOLUME - f64::from(count) * removed_per_hole
        ));
        floors = copy_floors(evaluator, count);
        Some((measured * 1000.0).round() as i64)
    } else {
        None
    };
    let datum_origin_um = match evaluation.outcome(fid(PATTERN)).unwrap() {
        FeatureOutcome::Ok { .. } if datum_copy < count => {
            let Some(SlotView::Plane(floor)) = evaluation.slot(fid(FLOOR), "plane") else {
                panic!(
                    "expected a plane on copy {datum_copy}: {:?}",
                    evaluation.outcome(fid(FLOOR))
                );
            };
            let expected_mm = [-17.0 + 9.0 * f64::from(datum_copy), 0.0, 3.0];
            let actual_mm = floor.origin().to_array().map(|m| m * 1000.0);
            for (actual, expected) in actual_mm.into_iter().zip(expected_mm) {
                assert!((actual - expected).abs() < 1e-3, "{floor:?}");
            }
            Some(actual_mm.map(|mm| (mm * 1000.0).round() as i64))
        }
        FeatureOutcome::Ok { .. } => {
            assert_eq!(code(evaluation, FLOOR), "ref.lost");
            None
        }
        FeatureOutcome::Suppressed => {
            assert_eq!(code(evaluation, FLOOR), "input.unavailable");
            None
        }
        FeatureOutcome::RolledBack => {
            assert!(matches!(
                evaluation.outcome(fid(FLOOR)),
                Some(FeatureOutcome::RolledBack)
            ));
            None
        }
        outcome => panic!("unexpected pattern outcome: {outcome:?}"),
    };
    Geometry {
        floors,
        volume_milli_mm3,
        datum_origin_um,
    }
}

fn observation(evaluation: &Evaluation, geometry: &Geometry, lineage: &Lineage) -> Value {
    let outcomes: Vec<_> = evaluation
        .events
        .iter()
        .map(|event| {
            let state = match &event.outcome {
                FeatureOutcome::Ok { cached: true, .. } => "cached",
                FeatureOutcome::Ok { cached: false, .. } => "evaluated",
                FeatureOutcome::Failed { .. } => "failed",
                FeatureOutcome::Suppressed => "suppressed",
                FeatureOutcome::RolledBack => "rolled_back",
            };
            json!([event.feature.0.0, state])
        })
        .collect();
    let datum_diagnostic = match evaluation.outcome(fid(FLOOR)) {
        Some(FeatureOutcome::Failed { diagnostic, .. }) => Some(diagnostic),
        _ => None,
    };
    let floors: Vec<_> = geometry.floors.iter().map(|(index, name)| {
        json!({"copy": index, "name": name, "role": format!("{}{index}", lineage.instance_role_prefix)})
    }).collect();
    json!({
        "outcomes": outcomes,
        "datum_diagnostic": datum_diagnostic,
        "floors": floors,
        "volume_milli_mm3": geometry.volume_milli_mm3,
        "datum_origin_um": geometry.datum_origin_um,
    })
}

#[test]
fn record_estema_consumer_gate() {
    let fixture: Value = serde_json::from_str(include_str!("consumer_gate.json")).unwrap();
    let projection: Projection = serde_json::from_value(fixture["projection"].clone()).unwrap();
    assert_eq!(projection.source_hole_native_feature, HOLE);
    assert_eq!(projection.source_plate_native_feature, PLATE);
    assert_eq!(projection.pattern_native_feature, PATTERN);
    assert_eq!(projection.datum_native_feature, FLOOR);
    assert_eq!(projection.independent_native_feature, AXIS);
    assert_eq!(projection.inserted_native_feature, AUX);
    assert_eq!(projection.lineage.first_pattern_copy, 1);
    let transitions: Vec<Transition> =
        serde_json::from_value(fixture["portable"]["transitions"].clone()).unwrap();
    let mut count = 5;
    let mut diameter_um = 8000;
    let mut datum_copy = 3;
    let mut doc = with_hole((-17.0, 0.0), |line| vec![linear(count, line)]);
    doc = with(
        &doc,
        Command::AddFeature {
            part: PART,
            at: 0,
            record: record(AXIS, "core.datum-plane", "Independent"),
        },
    );
    let mut evaluator = Evaluator::new(Registry::with_core_types());
    evaluator.evaluate(&doc);
    let historical_floors = copy_floors(&mut evaluator, count);
    let historical_order: Vec<_> = doc.parts()[&PART].history.iter().map(|f| f.0.0).collect();
    let end = historical_order.len();
    doc = on_face(&doc, end, historical_floors[&datum_copy].clone());
    let mut observations = Vec::new();
    let mut current = None::<Geometry>;
    let mut browsed = None;
    let mut picked = None;
    let mut pending = None;
    for Transition {
        name,
        action,
        expected,
    } in transitions
    {
        let mut client = Value::Null;
        let mut fresh = false;
        let mut build = false;
        let command = match action {
            Action::Build => {
                build = true;
                None
            }
            Action::Browse { through } => {
                assert_eq!(through, projection.cut_feature);
                assert_eq!(historical_floors, current.as_ref().unwrap().floors);
                browsed = Some(PATTERN);
                client = json!({"kind": "browse", "through_native_feature": PATTERN});
                None
            }
            Action::Pick { copy } => {
                assert_eq!(browsed, Some(PATTERN));
                let selection = historical_floors[&copy].clone();
                assert_eq!(copy_index(&selection), Some(copy));
                picked = Some((copy, selection.clone()));
                client = json!({"kind": "pick", "copy": copy, "name": selection});
                None
            }
            Action::RequestSharedEdit {
                feature,
                parameter,
                value,
                comment,
                confirmation,
            } => {
                assert!(matches!(parameter, Parameter::CounterboreDiameterUm));
                let (copy, selection) = picked.as_ref().unwrap();
                assert_eq!(*copy, datum_copy);
                assert_eq!(current.as_ref().unwrap().floors[copy], *selection);
                assert!(comment.contains(&format!("copy {copy}")));
                let command = projection.edit_parameter(feature, parameter, value);
                client = json!({"kind": "request_confirmation", "pick": selection, "comment": comment,
                    "confirmation": confirmation, "proposed_command": command});
                pending = Some((command, value));
                None
            }
            Action::ApproveSharedEdit => {
                let (command, value) = pending.take().unwrap();
                diameter_um = value;
                client = json!({"kind": "approve", "pick": picked.as_ref().unwrap().1});
                Some(command)
            }
            Action::SetParameter {
                feature,
                parameter,
                value,
            } => {
                assert!(matches!(parameter, Parameter::Count));
                count = value;
                Some(projection.edit_parameter(feature, parameter, value))
            }
            Action::SetReference {
                feature,
                input,
                copy,
            } => {
                assert_eq!(feature, projection.datum_feature);
                assert_eq!(input, "plane");
                let replacement = current.as_ref().unwrap().floors[&copy].clone();
                assert!(current.as_ref().unwrap().datum_origin_um.is_none());
                datum_copy = copy;
                Some(edit(
                    FLOOR,
                    FeatureEdit {
                        inputs: [(input, Some(Ref::Topo(replacement).into()))].into(),
                        ..FeatureEdit::default()
                    },
                ))
            }
            Action::SaveReload => {
                let reopened = arrix_doc::open_zip(&arrix_doc::save_zip(&doc).unwrap()).unwrap();
                assert_eq!(reopened, doc);
                doc = reopened;
                fresh = true;
                None
            }
            Action::Insert { feature, index } => {
                assert_eq!(feature, projection.inserted_feature);
                assert_eq!(expected.authored_order[index], feature);
                let at = projection
                    .native_history(&expected)
                    .iter()
                    .position(|&id| id == fid(AUX))
                    .unwrap();
                Some(Command::AddFeature {
                    part: PART,
                    at,
                    record: record(AUX, "core.datum-plane", "Unused"),
                })
            }
            Action::Reorder { feature, index } => {
                assert_eq!(feature, projection.inserted_feature);
                assert_eq!(expected.authored_order[index], feature);
                let to = projection
                    .native_history(&expected)
                    .iter()
                    .position(|&id| id == fid(AUX))
                    .unwrap();
                let move_command = Command::ReorderFeature {
                    feature: fid(AUX),
                    to,
                };
                let at = projection.native_rollback(&expected);
                if at == doc.parts()[&PART].rollback {
                    Some(move_command)
                } else {
                    Some(Command::Group {
                        label: "Move unused feature and keep the cutoff at the pattern".into(),
                        commands: vec![move_command, Command::SetRollback { part: PART, at }],
                    })
                }
            }
            Action::Remove { feature } => {
                assert_eq!(feature, projection.inserted_feature);
                Some(Command::DeleteFeature { feature: fid(AUX) })
            }
            Action::SetSuppressed {
                feature,
                suppressed,
            } => {
                assert_eq!(feature, projection.cut_feature);
                Some(edit(
                    PATTERN,
                    FeatureEdit {
                        suppressed: Some(suppressed),
                        ..FeatureEdit::default()
                    },
                ))
            }
            Action::SetRollback { marker } => {
                assert_eq!(marker, expected.rollback_marker);
                Some(Command::SetRollback {
                    part: PART,
                    at: projection.native_rollback(&expected),
                })
            }
        };
        let touched = if let Some(command) = &command {
            let applied = apply(&doc, command).unwrap();
            doc = applied.document;
            if client["kind"] == "approve" {
                assert_eq!(applied.touched, [Node::Feature(fid(HOLE))].into());
            }
            applied.touched
        } else {
            Default::default()
        };
        assert_eq!(
            doc.parts()[&PART].history,
            projection.native_history(&expected)
        );
        assert_eq!(
            doc.parts()[&PART].rollback,
            projection.native_rollback(&expected)
        );
        let evaluation = if fresh {
            let mut fresh_evaluator = Evaluator::new(Registry::with_core_types());
            let evaluated = fresh_evaluator.evaluate(&doc);
            let observed = geometry(
                &mut fresh_evaluator,
                &evaluated,
                count,
                diameter_um,
                datum_copy,
            );
            assert_eq!(Some(&observed), current.as_ref());
            observation(&evaluated, &observed, &projection.lineage)
        } else if build || command.is_some() {
            let evaluated = evaluator.evaluate(&doc);
            let observed = geometry(&mut evaluator, &evaluated, count, diameter_um, datum_copy);
            if let Some((copy, name)) = &picked {
                if let Some(surviving_name) = observed.floors.get(copy) {
                    assert_eq!(surviving_name, name);
                }
            }
            let recorded = observation(&evaluated, &observed, &projection.lineage);
            current = Some(observed);
            recorded
        } else {
            Value::Null
        };
        observations.push(json!({"name": name, "command": command, "client": client,
            "native_history": doc.parts()[&PART].history.iter().map(|f| f.0.0).collect::<Vec<_>>(),
            "native_rollback": doc.parts()[&PART].rollback, "touched": touched, "evaluation": evaluation}));
    }
    assert!(pending.is_none());
    let mut source_floor = copy_floor(1);
    source_floor.chain.clear();
    let recording = json!({
        "revision": std::env::var("ESTEMA_CYCLE_2_SOURCE_REVISION").unwrap(),
        "fixture": "crates/arrix-doc/tests/core_pattern.rs",
        "source_floor": {"name": source_floor, "role": projection.lineage.root_role},
        "historical_order": historical_order,
        "historical_floors": historical_floors,
        "transitions": observations,
    });
    std::fs::write(
        std::env::var_os("ESTEMA_CYCLE_2_SOURCE_OUTPUT").unwrap(),
        serde_json::to_string_pretty(&recording).unwrap() + "\n",
    )
    .unwrap();
}
