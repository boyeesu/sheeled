//! An ONNX token-classification NER backend.
//!
//! This runs a Hugging Face-style token-classification model (for example a
//! fine-tuned XLM-RoBERTa, which covers Swahili, Hausa, Yoruba, Amharic and
//! Arabic alongside English) via ONNX Runtime.
//!
//! **Status.** The backend is complete and compiles behind the `onnx` feature,
//! but Sheeled does not ship model weights: an African-language NER model that
//! is actually good does not exist off the shelf, and training one is open
//! work. A deployment supplies its own model and label map. Until a model is
//! trained and evaluated, the [`GazetteerNer`](crate::GazetteerNer) is the
//! default and this backend is an opt-in upgrade path.
//!
//! ## Expected model contract
//!
//! - Inputs: `input_ids`, `attention_mask`, and `token_type_ids` if the model
//!   declares it (XLM-R does not).
//! - Output: `logits` of shape `[batch, sequence, num_labels]`.
//! - A tokenizer in Hugging Face `tokenizer.json` format.
//! - A label map, either from the model's `config.json` (`id2label`) or a
//!   sidecar you provide.
//!
//! Labels follow the BIO convention: `B-PER`, `I-PER`, `O`, and so on.

use crate::{NerBackend, NerTag};
use sheeled_core::{EntityKind, Span};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

/// Default token budget per inference call. XLM-R's position embeddings allow
/// 514 ([CLS] + 512 + [SEP]).
const DEFAULT_MAX_LENGTH: usize = 512;

/// Content tokens shared between adjacent windows, so an entity that straddles
/// a window boundary still lands whole inside at least one window.
const WINDOW_OVERLAP: usize = 64;

/// Resolve a model output label to the entity Sheeled reports.
///
/// Two ways a label resolves, in order:
///
/// 1. **Sheeled's own labels.** A label like `NG_NIN` or `PERSON` (with or
///    without a `B-`/`I-` prefix) maps straight to that entity via
///    [`EntityKind::from_label`]. This is what a model fine-tuned on Sheeled's
///    own data produces, and it needs no configuration.
/// 2. **A supplied map.** For a third-party model whose labels are generic
///    (`PER`, `LOC`, `ORG`), the caller passes a map. There is deliberately
///    **no default** for these: `PER` → `PERSON` is reasonable, but `LOC` →
///    `ADDRESS` would be wrong (a bare place name is not a postal address), and
///    Sheeled will not guess on the operator's behalf.
pub fn resolve_label(label: &str, extra: &HashMap<String, EntityKind>) -> Option<EntityKind> {
    let base = label
        .strip_prefix("B-")
        .or_else(|| label.strip_prefix("I-"))
        .unwrap_or(label);
    EntityKind::from_label(base).or_else(|| extra.get(base).copied())
}

/// An ONNX token-classification backend.
pub struct OnnxNer {
    /// ONNX Runtime sessions are not `Sync`, so the backend guards it. The
    /// `NerBackend` contract requires `Send + Sync`.
    session: Mutex<ort::session::Session>,
    /// The environment must outlive every session created from it.
    _env: ort::environment::Environment,
    tokenizer: tokenizers::Tokenizer,
    /// Index in the label list to Sheeled entity.
    id_to_entity: Vec<Option<EntityKind>>,
    /// Human-readable label per id, for evidence.
    id_to_label: Vec<String>,
    /// Softmax probability below which a token is ignored.
    threshold: f32,
    /// Maximum tokens (including the two special tokens) per inference call.
    ///
    /// This must not exceed the model's `max_position_embeddings` (512 for
    /// XLM-R, i.e. 514 positions with the two specials). Inputs longer than
    /// this are processed in overlapping windows rather than truncated, so an
    /// entity near the end of a document is still found.
    max_length: usize,
    /// Window stride in content tokens; `max_length - 2 - stride` tokens of
    /// overlap between windows avoid splitting an entity across a boundary.
    stride: usize,
}

impl OnnxNer {
    /// Load a model, tokenizer and label map.
    ///
    /// `id_to_label` is normally read from the model's `config.json`; a
    /// deployment that has one can pass it directly. `label_map` supplies
    /// resolution for labels that are *not* Sheeled's own (e.g. a third-party
    /// model's `PER`/`LOC`); it may be empty for a Sheeled-trained model.
    pub fn load(
        model_path: impl AsRef<Path>,
        tokenizer_path: impl AsRef<Path>,
        id_to_label: Vec<String>,
        label_map: &HashMap<String, EntityKind>,
        threshold: f32,
    ) -> Result<Self, String> {
        let env = ort::init()
            .with_name("sheeled-ner")
            .build()
            .map_err(|e| format!("ort environment: {e}"))?;

        let session = ort::session::Session::builder(&env)
            .map_err(|e| format!("ort session builder: {e}"))?
            .commit_from_file(model_path)
            .map_err(|e| format!("ort load model: {e}"))?;

        let tokenizer = tokenizers::Tokenizer::from_file(tokenizer_path)
            .map_err(|e| format!("load tokenizer: {e}"))?;

        // Resolve each id's entity. Sheeled's own labels resolve by name; the
        // supplied map is the fallback for anything else.
        let id_to_entity = id_to_label
            .iter()
            .map(|label| resolve_label(label, label_map))
            .collect();

        Ok(Self {
            session: Mutex::new(session),
            _env: env,
            tokenizer,
            id_to_entity,
            id_to_label,
            threshold,
            max_length: DEFAULT_MAX_LENGTH,
            stride: DEFAULT_MAX_LENGTH - 2 - WINDOW_OVERLAP,
        })
    }

    /// Override the per-call token budget (must exceed the two special tokens).
    ///
    /// The default is 512, the XLM-R limit. Lower it for a model with a smaller
    /// context; the backend windows longer inputs instead of truncating them.
    pub fn with_max_length(mut self, max_length: usize) -> Self {
        let safe = max_length.max(16);
        self.max_length = safe;
        self.stride = (safe - 2).saturating_sub(WINDOW_OVERLAP).max(1);
        self
    }

    /// Load a model bundle produced by `training/export_onnx.py`.
    ///
    /// Expects a directory containing `model.onnx`, `tokenizer.json`,
    /// `labels.json` (the label list, in id order) and optionally
    /// `config.json` (whose `id2label` is used if `labels.json` is absent).
    ///
    /// This is the deployment entry point: nothing else needs to know the
    /// label set, because the bundle carries it.
    pub fn from_dir(dir: impl AsRef<Path>, threshold: f32) -> Result<Self, String> {
        let dir = dir.as_ref();
        let model = find_model_file(dir)?;
        let tokenizer = dir.join("tokenizer.json");

        let id_to_label = read_labels(dir)?;
        // A Sheeled-trained model needs no extra map: its labels are Sheeled's.
        Self::load(&model, &tokenizer, id_to_label, &HashMap::new(), threshold)
    }
}

/// Locate the ONNX graph in a bundle directory.
///
/// Prefers `model.onnx`, but accepts a single differently-named `.onnx` file,
/// so an export that names its graph (e.g. `sheeled-african-pii.onnx`) loads
/// without renaming. Errors if there is no `.onnx`, or more than one to choose
/// from.
fn find_model_file(dir: &Path) -> Result<std::path::PathBuf, String> {
    let preferred = dir.join("model.onnx");
    if preferred.exists() {
        return Ok(preferred);
    }
    let mut candidates: Vec<std::path::PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("read dir {}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "onnx"))
        .collect();
    candidates.sort();
    match candidates.len() {
        0 => Err(format!("no .onnx file in {}", dir.display())),
        1 => Ok(candidates.remove(0)),
        n => Err(format!(
            "{n} .onnx files in {}; rename the intended one to model.onnx",
            dir.display()
        )),
    }
}

/// Read the id-ordered label list from `labels.json`, falling back to
/// `config.json`'s `id2label`.
fn read_labels(dir: &Path) -> Result<Vec<String>, String> {
    let labels_path = dir.join("labels.json");
    if labels_path.exists() {
        let text = std::fs::read_to_string(&labels_path)
            .map_err(|e| format!("read {}: {e}", labels_path.display()))?;
        let list: Vec<String> =
            serde_json::from_str(&text).map_err(|e| format!("parse labels.json: {e}"))?;
        return Ok(list);
    }

    let config_path = dir.join("config.json");
    let text = std::fs::read_to_string(&config_path)
        .map_err(|e| format!("read {}: {e}", config_path.display()))?;
    let value: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("parse config.json: {e}"))?;
    let id2label = value
        .get("id2label")
        .and_then(|v| v.as_object())
        .ok_or_else(|| "config.json has no id2label map".to_string())?;

    // id2label is keyed by stringified index; order by numeric index.
    let mut pairs: Vec<(usize, String)> = Vec::with_capacity(id2label.len());
    for (k, v) in id2label {
        let idx: usize = k
            .parse()
            .map_err(|_| format!("non-numeric id2label key {k:?}"))?;
        let label = v
            .as_str()
            .ok_or_else(|| format!("id2label[{k}] is not a string"))?;
        pairs.push((idx, label.to_string()));
    }
    pairs.sort_by_key(|(i, _)| *i);
    Ok(pairs.into_iter().map(|(_, l)| l).collect())
}

impl NerBackend for OnnxNer {
    fn name(&self) -> &'static str {
        "onnx"
    }

    fn tag(&self, input: &str) -> Vec<NerTag> {
        match self.tag_inner(input) {
            Ok(tags) => tags,
            // A model error must not take the pipeline down: an NER backend is
            // supporting evidence, so failing to produce it degrades to no
            // evidence rather than a hard failure. It must not fail *silently*
            // either — a mis-typed tensor once made every call return nothing
            // with no signal, which is worse than a crash.
            Err(e) => {
                tracing::warn!(backend = "onnx", error = %e, "NER inference failed; no tags");
                Vec::new()
            }
        }
    }
}

impl OnnxNer {
    /// Tokenize once, without special tokens, then run the model over
    /// overlapping windows so a long document is covered rather than truncated.
    fn tag_inner(&self, input: &str) -> Result<Vec<NerTag>, String> {
        // Encode *without* special tokens so offsets index the original text and
        // any window can be sliced out of the sequence.
        let encoding = self
            .tokenizer
            .encode(input, false)
            .map_err(|e| format!("tokenize: {e}"))?;
        let ids: Vec<u32> = encoding.get_ids().to_vec();
        let offsets: Vec<(usize, usize)> = encoding.get_offsets().to_vec();

        if ids.is_empty() {
            return Ok(Vec::new());
        }

        // The two special-token ids, discovered by encoding the empty string
        // with specials on ([CLS]/[SEP] for XLM-R). A tokenizer that does not
        // add exactly two falls back to a single truncated pass.
        let specials = self
            .tokenizer
            .encode("", true)
            .map_err(|e| format!("tokenize specials: {e}"))?;
        let special_ids = specials.get_ids();
        if special_ids.len() != 2 {
            let take = ids.len().min(self.max_length);
            return self.run_window(&ids[..take], &offsets[..take]);
        }
        let (cls, sep) = (special_ids[0], special_ids[1]);

        // Content budget per window (the two specials occupy the rest).
        let content = self.max_length.saturating_sub(2).max(1);
        let stride = self.stride.clamp(1, content);

        let mut all: Vec<NerTag> = Vec::new();
        let mut start = 0usize;
        loop {
            let end = (start + content).min(ids.len());
            let window_ids: Vec<u32> = std::iter::once(cls)
                .chain(ids[start..end].iter().copied())
                .chain(std::iter::once(sep))
                .collect();
            // A zero-width offset marks a special token; the decoder skips it.
            let window_offsets: Vec<(usize, usize)> = std::iter::once((0usize, 0usize))
                .chain(offsets[start..end].iter().copied())
                .chain(std::iter::once((0usize, 0usize)))
                .collect();
            all.extend(self.run_window(&window_ids, &window_offsets)?);
            if end == ids.len() {
                break;
            }
            start += stride;
        }

        // Windows overlap, so the same entity can be tagged more than once.
        // Sorting by position and merging same-entity overlaps deduplicates it.
        all.sort_by_key(|t| (t.span.start, t.span.end));
        Ok(merge_adjacent(all))
    }

    /// Run one window through the model and decode its tags.
    fn run_window(
        &self,
        window_ids: &[u32],
        offsets: &[(usize, usize)],
    ) -> Result<Vec<NerTag>, String> {
        // ONNX models take int64 ids. `tokenizers` hands back u32, which ort
        // would send as uint32 and the model would reject — so cast explicitly.
        let ids: Vec<i64> = window_ids.iter().map(|&x| x as i64).collect();
        let mask: Vec<i64> = vec![1; ids.len()];
        let len = ids.len();

        let input_ids = ort::value::Tensor::from_array(([1usize, len], ids))
            .map_err(|e| format!("input_ids tensor: {e}"))?;
        let attention_mask = ort::value::Tensor::from_array(([1usize, len], mask))
            .map_err(|e| format!("attention_mask tensor: {e}"))?;

        let inputs = ort::inputs![
            "input_ids" => input_ids,
            "attention_mask" => attention_mask,
        ];

        let mut session = self
            .session
            .lock()
            .map_err(|_| "onnx session lock poisoned".to_string())?;
        let outputs = session
            .run(inputs)
            .map_err(|e| format!("session run: {e}"))?;

        // The model's first output is the logits tensor.
        let (shape, data) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| format!("extract logits: {e}"))?;

        // Expected shape: [1, seq, num_labels].
        if shape.len() != 3 {
            return Err(format!("unexpected logits rank {}", shape.len()));
        }
        let seq = shape[1] as usize;
        let num_labels = shape[2] as usize;

        let mut tags = Vec::new();
        for (tok, &(start, end)) in offsets.iter().enumerate().take(seq) {
            // A zero-width span is a special or added token.
            if start == end {
                continue;
            }
            let base = tok * num_labels;
            if base + num_labels > data.len() {
                break;
            }
            let row = &data[base..base + num_labels];
            let (best_id, best_score) = argmax(row);
            if best_score < self.threshold {
                continue;
            }
            let Some(entity) = self.id_to_entity.get(best_id).copied().flatten() else {
                continue; // "O" or an unmapped label.
            };
            tags.push(NerTag {
                entity,
                span: Span::new(start, end),
                score: best_score,
                label: self
                    .id_to_label
                    .get(best_id)
                    .cloned()
                    .unwrap_or_else(|| "UNKNOWN".to_string()),
            });
        }
        Ok(tags)
    }
}

fn argmax(row: &[f32]) -> (usize, f32) {
    // Softmax over the row, then take the largest probability.
    let max = row.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    let exp_sum: f32 = row.iter().map(|v| (v - max).exp()).sum();
    let mut best = (0usize, 0.0f32);
    for (i, v) in row.iter().enumerate() {
        let p = (v - max).exp() / exp_sum;
        if p > best.1 {
            best = (i, p);
        }
    }
    best
}

/// Merge tags that are adjacent in the text and share an entity.
///
/// Used on the sorted, windowed tag list to fold the duplicate hunks that
/// overlapping windows produce. Overlapping spans of the same entity are
/// unioned, never shrunk.
fn merge_adjacent(tags: Vec<NerTag>) -> Vec<NerTag> {
    let mut out: Vec<NerTag> = Vec::new();
    for tag in tags {
        match out.last_mut() {
            Some(last)
                if last.entity == tag.entity
                    && (tag.span.start == last.span.end || tag.span.start <= last.span.end + 1) =>
            {
                last.span.end = last.span.end.max(tag.span.end);
                last.score = last.score.max(tag.score);
            }
            _ => out.push(tag),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn softmax_argmax_picks_the_largest() {
        let (id, score) = argmax(&[0.1, 0.2, 5.0, 0.3]);
        assert_eq!(id, 2);
        assert!(score > 0.9);
    }

    #[test]
    fn merges_adjacent_same_entity() {
        let tags = vec![
            NerTag {
                entity: EntityKind::EmailAddress,
                span: Span::new(0, 4),
                score: 0.9,
                label: "B-PER".into(),
            },
            NerTag {
                entity: EntityKind::EmailAddress,
                span: Span::new(5, 9),
                score: 0.8,
                label: "I-PER".into(),
            },
        ];
        let merged = merge_adjacent(tags);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].span, Span::new(0, 9));
    }

    #[test]
    fn does_not_merge_different_entities() {
        let tags = vec![
            NerTag {
                entity: EntityKind::EmailAddress,
                span: Span::new(0, 4),
                score: 0.9,
                label: "B-PER".into(),
            },
            NerTag {
                entity: EntityKind::NgNin,
                span: Span::new(5, 16),
                score: 0.9,
                label: "B-ID".into(),
            },
        ];
        assert_eq!(merge_adjacent(tags).len(), 2);
    }

    #[test]
    fn merge_unions_overlapping_spans_never_shrinks() {
        // Overlapping windows can produce a contained duplicate; merging must
        // keep the wider span, not replace it with the narrower one.
        let tags = vec![
            NerTag {
                entity: EntityKind::Person,
                span: Span::new(0, 10),
                score: 0.9,
                label: "B-PERSON".into(),
            },
            NerTag {
                entity: EntityKind::Person,
                span: Span::new(2, 5),
                score: 0.8,
                label: "I-PERSON".into(),
            },
            NerTag {
                entity: EntityKind::Person,
                span: Span::new(10, 14),
                score: 0.7,
                label: "I-PERSON".into(),
            },
        ];
        let merged = merge_adjacent(tags);
        assert_eq!(merged.len(), 1, "all three overlap or touch");
        assert_eq!(merged[0].span, Span::new(0, 14));
        assert_eq!(merged[0].score, 0.9);
    }

    #[test]
    fn sheeled_labels_resolve_with_no_map() {
        // A model trained on Sheeled's synthetic data emits Sheeled's own
        // labels; they must resolve without any configuration.
        let empty = HashMap::new();
        assert_eq!(resolve_label("NG_NIN", &empty), Some(EntityKind::NgNin));
        assert_eq!(resolve_label("B-NG_NIN", &empty), Some(EntityKind::NgNin));
        assert_eq!(
            resolve_label("I-KE_KRA_PIN", &empty),
            Some(EntityKind::KeKraPin)
        );
    }

    #[test]
    fn unknown_labels_resolve_only_via_the_supplied_map() {
        let empty = HashMap::new();
        // "PER" is not a Sheeled label, and there is deliberately no default
        // that quietly files a person under EMAIL_ADDRESS.
        assert_eq!(resolve_label("PER", &empty), None);
        assert_eq!(resolve_label("B-PER", &empty), None);

        let mut m = HashMap::new();
        m.insert("PER".to_string(), EntityKind::EmailAddress);
        assert_eq!(resolve_label("B-PER", &m), Some(EntityKind::EmailAddress));
    }

    #[test]
    fn o_and_unknown_machinery_labels_do_not_resolve() {
        let empty = HashMap::new();
        assert_eq!(resolve_label("O", &empty), None);
    }

    #[test]
    fn read_labels_prefers_labels_json() {
        let dir = std::env::temp_dir().join(format!("sheeled_ner_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("labels.json"), r#"["O","B-NG_NIN","I-NG_NIN"]"#).unwrap();
        let labels = read_labels(&dir).unwrap();
        assert_eq!(labels, vec!["O", "B-NG_NIN", "I-NG_NIN"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_labels_falls_back_to_config_id2label_ordered() {
        let dir = std::env::temp_dir().join(format!("sheeled_ner_cfg_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Deliberately out of order in the object.
        std::fs::write(
            dir.join("config.json"),
            r#"{"id2label":{"2":"I-NG_NIN","0":"O","1":"B-NG_NIN"}}"#,
        )
        .unwrap();
        let labels = read_labels(&dir).unwrap();
        assert_eq!(labels, vec!["O", "B-NG_NIN", "I-NG_NIN"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
