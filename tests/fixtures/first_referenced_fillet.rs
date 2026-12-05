// Fields for the capture and rebuild replays are consumed in subsequent plan steps.
#![allow(dead_code)]

use estema::reference::{Generated, ResultRecord, ResultScope};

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

pub struct Revision {
    pub id: u64,
    pub sketch_revision: u64,
    pub diameter_mm: u32,
    pub height_mm: u32,
    pub sketch_inventory: &'static [(u64, &'static str)],
    pub sketch_roles: &'static [(&'static str, u64)],
    pub pad_inventory: &'static [(u64, &'static str)],
    // Rows map sketch entities to their ordered Generated outputs in the pad.
    pub pad_generated: &'static [(u64, &'static [u64])],
}

pub const HISTORICAL: Revision = Revision {
    id: 1,
    sketch_revision: 1,
    diameter_mm: 10,
    height_mm: 6,
    sketch_inventory: &[(7, "sketch_entity")],
    sketch_roles: &[(SKETCH_CIRCLE, 7)],
    pad_inventory: &[(70, "edge")],
    pad_generated: &[(7, &[70])],
};

pub const HEAD: Revision = Revision {
    id: 2,
    sketch_revision: 1,
    diameter_mm: 10,
    height_mm: 8,
    sketch_inventory: &[(7, "sketch_entity")],
    sketch_roles: &[(SKETCH_CIRCLE, 7)],
    pad_inventory: &[(81, "edge")],
    pad_generated: &[(7, &[81])],
};

pub const EDITED: Revision = Revision {
    id: 3,
    sketch_revision: 3,
    diameter_mm: 12,
    height_mm: 8,
    sketch_inventory: &[(9, "sketch_entity"), (11, "sketch_entity")],
    sketch_roles: &[(SKETCH_CIRCLE, 9), ("other", 11)],
    pad_inventory: &[(92, "edge"), (91, "edge")],
    pad_generated: &[(9, &[91]), (11, &[92])],
};

pub const LOST: Revision = Revision {
    id: 4,
    pad_inventory: &[(92, "edge")],
    pad_generated: &[(11, &[92])],
    ..EDITED
};

pub const SPLIT: Revision = Revision {
    id: 5,
    pad_inventory: &[(83, "edge"), (92, "edge"), (86, "face"), (82, "edge")],
    pad_generated: &[(9, &[82, 82, 86]), (11, &[92]), (9, &[83, 82])],
    ..EDITED
};

/// Convert the mock adapter's table rows to the geometry-free public records.
pub fn reference_records(revision: &Revision) -> [ResultRecord<u64>; 2] {
    let sketch_scope = ResultScope {
        producer: GRAPH[0].id,
        revision: revision.sketch_revision,
    };
    let sketch = ResultRecord {
        scope: sketch_scope,
        inventory: revision
            .sketch_inventory
            .iter()
            .map(|&(entity, kind)| (entity, kind.into()))
            .collect(),
        roles: revision
            .sketch_roles
            .iter()
            .map(|&(role, entity)| (role.into(), entity))
            .collect(),
        generated: Vec::new(),
    };
    let pad = ResultRecord {
        scope: ResultScope {
            producer: GRAPH[1].id,
            revision: revision.id,
        },
        inventory: revision
            .pad_inventory
            .iter()
            .map(|&(entity, kind)| (entity, kind.into()))
            .collect(),
        roles: Default::default(),
        generated: revision
            .pad_generated
            .iter()
            .map(|&(origin, outputs)| Generated {
                origin: sketch_scope.entity(origin),
                outputs: outputs.to_vec(),
            })
            .collect(),
    };
    [sketch, pad]
}

pub mod expected {
    pub const HISTORICAL_PICK: u64 = 70;
    pub const HEAD_WINNER: u64 = 81;
    pub const EDITED_WINNER: u64 = 91;
    pub const UNRELATED_EDGE: u64 = 92;
    pub const LAST_ORIGIN: u64 = 9;
    pub const SPLIT_CANDIDATES: &[u64] = &[82, 83];

    // Each entry denotes one evaluator call, in dispatch order.
    pub const DIAMETER_CALLS: &[u64] = &[10, 20, 30];
    pub const RADIUS_CALLS: &[u64] = &[30];
    pub const NO_OP_CALLS: &[u64] = &[];
}
