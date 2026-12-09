//! Measure what adding an ONNX model to the engine actually changes.
//!
//! This is the only fair evaluation of the model. NER evidence attaches to
//! *candidates*, so it cannot invent entities — it can only let an anchored
//! entity fire without its keyword, or raise confidence. Measuring the model
//! standalone (as `compare.py` does) overstates its errors and understates its
//! mechanism.
//!
//! Run against a labelled JSONL (`{"text", "annotations":[{label,start,end}]}`):
//!
//! ```sh
//! cargo run -p sheeled-ner --features onnx --example eval_ner -- \
//!   training/model_v3/onnx training/data/test.jsonl
//! ```

#[cfg(feature = "onnx")]
fn main() {
    use sheeled_engine::{Engine, EngineConfig};
    use sheeled_ner::onnx::OnnxNer;
    use sheeled_ner::{NerBackend, NerTag};
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    /// Memoise the model's tags per input string.
    ///
    /// The threshold sweep below scans the same rows several times; without
    /// this, the (expensive) ONNX pass runs once per threshold. The model is
    /// called once per distinct input, and the resolver — the cheap part — is
    /// what actually varies with the threshold.
    struct CachedNer {
        inner: Arc<OnnxNer>,
        cache: Mutex<HashMap<String, Vec<NerTag>>>,
    }

    impl NerBackend for CachedNer {
        fn name(&self) -> &'static str {
            self.inner.name()
        }
        fn tag(&self, input: &str) -> Vec<NerTag> {
            if let Some(hit) = self.cache.lock().expect("cache lock").get(input) {
                return hit.clone();
            }
            let tags = self.inner.tag(input);
            self.cache
                .lock()
                .expect("cache lock")
                .insert(input.to_string(), tags.clone());
            tags
        }
    }

    let mut args = std::env::args().skip(1);
    let bundle = args
        .next()
        .unwrap_or_else(|| "training/model_v3/onnx".into());
    let eval = args
        .next()
        .unwrap_or_else(|| "training/data/test.jsonl".into());
    // Optional comma-separated entity filter, e.g. `PERSON,ADDRESS`. Both the
    // gold spans and the predictions are restricted to it, so a focused run
    // (measure names and addresses only) is not polluted by an email the engine
    // correctly found but the gold set does not carry.
    let filter: Option<Vec<String>> = args.next().map(|s| {
        s.split(',')
            .map(|x| x.trim().to_ascii_uppercase())
            .filter(|x| !x.is_empty())
            .collect()
    });

    let inner = match OnnxNer::from_dir(&bundle, 0.5) {
        Ok(m) => Arc::new(m),
        Err(e) => {
            eprintln!("could not load {bundle}: {e}");
            std::process::exit(1);
        }
    };
    let model: Arc<dyn NerBackend> = Arc::new(CachedNer {
        inner,
        cache: Mutex::new(HashMap::new()),
    });

    let text = std::fs::read_to_string(&eval).expect("read eval file");
    let rows: Vec<serde_json::Value> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    println!("rows: {}", rows.len());

    // The rules-only baseline.
    let base = Engine::new(EngineConfig {
        use_gazetteer_ner: false,
        ..Default::default()
    });
    let (tp, fp, fnn) = score(&base, &rows, filter.as_deref());
    println!(
        "  rules only     tp={tp:<5} fp={fp:<5} fn={fnn:<5}  P={:.3} R={:.3}",
        prec(tp, fp),
        rec(tp, fnn)
    );

    // Sweep the NER support threshold — the precision/recall dial. Making the
    // threshold configurable is only useful if the operating point is measured.
    for threshold in [0.80_f32, 0.85, 0.90, 0.95, 0.98, 0.995] {
        let engine = Engine::new(EngineConfig {
            use_gazetteer_ner: false,
            ner_threshold: threshold,
            ..Default::default()
        })
        .with_ner(model.clone());
        let (tp, fp, fnn) = score(&engine, &rows, filter.as_deref());
        println!(
            "  model @ {threshold:<6} tp={tp:<5} fp={fp:<5} fn={fnn:<5}  P={:.3} R={:.3}",
            prec(tp, fp),
            rec(tp, fnn)
        );
    }
}

#[cfg(feature = "onnx")]
fn score(
    engine: &sheeled_engine::Engine,
    rows: &[serde_json::Value],
    filter: Option<&[String]>,
) -> (usize, usize, usize) {
    let (mut tp, mut fp, mut fnn) = (0usize, 0usize, 0usize);
    for v in rows {
        let Some(sentence) = v.get("text").and_then(|t| t.as_str()) else {
            continue;
        };
        let gold = gold_spans(v, filter);
        let pred = spans(engine, sentence, filter);
        tp += pred.intersection(&gold).count();
        fp += pred.difference(&gold).count();
        fnn += gold.difference(&pred).count();
    }
    (tp, fp, fnn)
}

#[cfg(feature = "onnx")]
fn gold_spans(
    v: &serde_json::Value,
    filter: Option<&[String]>,
) -> std::collections::HashSet<(String, usize, usize)> {
    // Merge adjacent gold spans of the same entity that are separated only by a
    // single space. Some corpora (Nemotron) label a multi-word name per token
    // ("Bilal","Rahimi"); the engine emits it as one span ("Bilal Rahimi"). On
    // an exact-span score those are two false negatives and two false
    // positives at once, for a prediction that is right. Merging them makes the
    // score measure detection, not tokenisation.
    let mut anns: Vec<(String, usize, usize)> = v
        .get("annotations")
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|a| {
                    let label = a["label"].as_str().unwrap_or("").to_string();
                    if let Some(f) = filter {
                        if !f.iter().any(|x| x == &label) {
                            return None;
                        }
                    }
                    Some((
                        label,
                        a["start"].as_u64().unwrap_or(0) as usize,
                        a["end"].as_u64().unwrap_or(0) as usize,
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    anns.sort_by_key(|(_, s, e)| (*s, *e));

    let text = v.get("text").and_then(|t| t.as_str()).unwrap_or("");
    let mut merged: Vec<(String, usize, usize)> = Vec::new();
    for (label, start, end) in anns {
        if let Some(last) = merged.last_mut() {
            if last.0 == label
                && last.2 <= start
                && text.is_char_boundary(last.2)
                && text.is_char_boundary(start)
            {
                let gap = &text[last.2..start];
                if !gap.is_empty() && gap.len() <= 1 && gap.chars().all(|c| c == ' ') {
                    last.2 = end.max(last.2);
                    continue;
                }
            }
        }
        merged.push((label, start, end));
    }
    merged.into_iter().collect()
}

#[cfg(feature = "onnx")]
fn spans(
    engine: &sheeled_engine::Engine,
    text: &str,
    filter: Option<&[String]>,
) -> std::collections::HashSet<(String, usize, usize)> {
    engine
        .scan(text)
        .into_iter()
        .filter(|f| {
            f.entity != sheeled_core::EntityKind::PhoneNumber
                && f.entity != sheeled_core::EntityKind::PaymentCard
        })
        .filter(|f| {
            filter
                .map(|fl| fl.iter().any(|x| x == f.entity.label()))
                .unwrap_or(true)
        })
        .map(|f| (f.entity.label().to_string(), f.span.start, f.span.end))
        .collect()
}

#[cfg(feature = "onnx")]
fn prec(tp: usize, fp: usize) -> f64 {
    if tp + fp == 0 {
        0.0
    } else {
        tp as f64 / (tp + fp) as f64
    }
}

#[cfg(feature = "onnx")]
fn rec(tp: usize, fnn: usize) -> f64 {
    if tp + fnn == 0 {
        0.0
    } else {
        tp as f64 / (tp + fnn) as f64
    }
}

#[cfg(not(feature = "onnx"))]
fn main() {
    eprintln!("build with --features onnx");
}
