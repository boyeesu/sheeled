//! Integration test for the ONNX bundle path.
//!
//! This is the end-to-end check that matters: a model exported by
//! `training/export_onnx.py` must load through the real [`OnnxNer`] and produce
//! findings. It is skipped when no bundle is present, so a checkout without a
//! trained model still builds and tests cleanly.
//!
//! Point `SHEELED_ONNX_BUNDLE` at a bundle directory to run it explicitly, or
//! leave the default `training/model/onnx` in place.

#![cfg(feature = "onnx")]

use sheeled_core::EntityKind;
use sheeled_ner::onnx::OnnxNer;
use sheeled_ner::NerBackend;

fn bundle_dir() -> Option<String> {
    let dir =
        std::env::var("SHEELED_ONNX_BUNDLE").unwrap_or_else(|_| "training/model/onnx".to_string());
    // Walk up from the crate dir, since `cargo test` runs with cwd = crate root.
    let candidates = [
        dir.clone(),
        format!("../../{dir}"),
        format!("{}/../../{dir}", env!("CARGO_MANIFEST_DIR")),
    ];
    candidates
        .into_iter()
        .find(|p| std::path::Path::new(p).join("labels.json").exists())
}

#[test]
fn loads_a_bundle_and_finds_known_entities() {
    let Some(dir) = bundle_dir() else {
        eprintln!("skipping: no ONNX bundle (set SHEELED_ONNX_BUNDLE to run)");
        return;
    };
    let ner = OnnxNer::from_dir(&dir, 0.5).expect("load bundle");

    // These are the shapes the model was trained on; if the tensor plumbing or
    // label resolution regresses, this fails.
    let cases = [
        ("Customer NIN 13478900989 on file.", EntityKind::NgNin),
        (
            "BVN 22134567890 was provided at onboarding.",
            EntityKind::NgBvn,
        ),
    ];
    for (text, entity) in cases {
        let tags = ner.tag(text);
        assert!(
            tags.iter().any(|t| t.entity == entity),
            "expected {entity:?} in {text:?}, got {tags:?}"
        );
    }
}

#[test]
fn a_bare_reference_number_is_not_an_entity() {
    let Some(dir) = bundle_dir() else {
        eprintln!("skipping: no ONNX bundle");
        return;
    };
    let ner = OnnxNer::from_dir(&dir, 0.5).expect("load bundle");
    // The trained model must not fire on an unanchored number. If it does, the
    // false-positive rate that the whole evaluation rests on is meaningless.
    let tags = ner.tag("Order reference 10293847561 shipped.");
    assert!(
        tags.is_empty(),
        "model fired on a bare reference number: {tags:?}"
    );
}
