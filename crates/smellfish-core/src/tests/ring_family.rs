// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

use crate::evidence::ring_family::classify_ring_family;
use crate::model::{RdkitDescriptors, RdkitMotifHit, RingFamily, SourceClass};

fn hit(label: &str) -> [RdkitMotifHit; 1] {
    [RdkitMotifHit {
        label: label.to_string(),
        source_class: SourceClass::Unknown,
        kingdom: String::new(),
        kingdoms: Vec::new(),
    }]
}

#[test]
fn descriptor_heuristics_classify_ring_families() {
    let polycyclic = RdkitDescriptors {
        ring_count: Some(4.0),
        aromatic_ring_count: Some(0.0),
        aliphatic_ring_count: Some(4.0),
        fraction_csp3: Some(0.75),
    };
    assert_eq!(
        classify_ring_family(&polycyclic, &[]),
        RingFamily::Polycyclic
    );

    let polyaromatic = RdkitDescriptors {
        ring_count: Some(3.0),
        aromatic_ring_count: Some(3.0),
        aliphatic_ring_count: Some(0.0),
        fraction_csp3: Some(0.10),
    };
    assert_eq!(
        classify_ring_family(&polyaromatic, &[]),
        RingFamily::Polyaromatic
    );

    let monocycle = RdkitDescriptors {
        ring_count: Some(1.0),
        aromatic_ring_count: Some(0.0),
        aliphatic_ring_count: Some(1.0),
        fraction_csp3: Some(1.0),
    };
    assert_eq!(
        classify_ring_family(&monocycle, &[]),
        RingFamily::CompactRing
    );

    let mixed = RdkitDescriptors {
        ring_count: Some(2.0),
        aromatic_ring_count: Some(1.0),
        aliphatic_ring_count: Some(1.0),
        fraction_csp3: Some(0.3),
    };
    assert_eq!(
        classify_ring_family(&mixed, &[]),
        RingFamily::MixedAromaticAliphatic
    );
    assert_eq!(
        classify_ring_family(&RdkitDescriptors::default(), &[]),
        RingFamily::Acyclic
    );
}

#[test]
fn motif_labels_override_descriptor_heuristics() {
    let empty = RdkitDescriptors::default();
    assert_eq!(
        classify_ring_family(&empty, &hit("Flavone ring")),
        RingFamily::Flavonoid
    );
    assert_eq!(
        classify_ring_family(&empty, &hit("Indole ring")),
        RingFamily::Heteroaromatic
    );
    assert_eq!(
        classify_ring_family(&empty, &hit("Sugar-like oxygen ring")),
        RingFamily::Sugar
    );
    assert_eq!(
        classify_ring_family(&empty, &hit("Steroid nucleus")),
        RingFamily::Steroid
    );
    assert_eq!(
        classify_ring_family(&empty, &hit("Macrolide core")),
        RingFamily::Macrolide
    );
    for ertl_hetero in ["[Oar]", "[Oar+]", "[Nar]", "[Nar+]", "[Sar]"] {
        assert_eq!(
            classify_ring_family(&empty, &hit(ertl_hetero)),
            RingFamily::Heteroaromatic,
            "{ertl_hetero} should classify as Heteroaromatic"
        );
    }

    let synthetic_pyridine = [RdkitMotifHit {
        label: "[Nar]".to_string(),
        source_class: SourceClass::Synthetic,
        kingdom: String::new(),
        kingdoms: Vec::new(),
    }];
    assert_ne!(
        classify_ring_family(&aromatic_single_for_test(), &synthetic_pyridine),
        RingFamily::Heteroaromatic,
        "synthetic-leaning [Nar] must not trigger Heteroaromatic NP skeleton"
    );

    // Exercise CompactRing vs Polycyclic descriptor boundaries precisely.
    let aromatic_single = RdkitDescriptors {
        ring_count: Some(1.0),
        aromatic_ring_count: Some(1.0),
        aliphatic_ring_count: Some(0.0),
        fraction_csp3: Some(0.2),
    };
    assert_eq!(
        classify_ring_family(&aromatic_single, &[]),
        RingFamily::CompactRing
    );
    let low_aliphatic_low_csp3 = RdkitDescriptors {
        ring_count: Some(2.0),
        aromatic_ring_count: Some(0.0),
        aliphatic_ring_count: Some(1.0),
        fraction_csp3: Some(0.49),
    };
    assert_eq!(
        classify_ring_family(&low_aliphatic_low_csp3, &[]),
        RingFamily::CompactRing
    );
    let threshold_poly = RdkitDescriptors {
        ring_count: Some(2.0),
        aromatic_ring_count: Some(0.0),
        aliphatic_ring_count: Some(1.0),
        fraction_csp3: Some(0.5),
    };
    assert_eq!(
        classify_ring_family(&threshold_poly, &[]),
        RingFamily::Polycyclic
    );
}

const fn aromatic_single_for_test() -> RdkitDescriptors {
    RdkitDescriptors {
        ring_count: Some(1.0),
        aromatic_ring_count: Some(1.0),
        aliphatic_ring_count: Some(0.0),
        fraction_csp3: Some(0.2),
    }
}
