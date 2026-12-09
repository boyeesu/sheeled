//! The `sheeled` command-line interface.
//!
//! Subcommands:
//! - `scan`  — scan text (from an argument, a file, or stdin) for PII.
//! - `redact`— scan and print the redacted text.
//! - `packs` — list registered country packs and their entities.
//! - `check` — evaluate a transfer policy decision.

use clap::{Parser, Subcommand};
use sheeled_core::{Confidence, EntityKind, Jurisdiction};
use sheeled_engine::{Engine, EngineConfig};
use sheeled_policy::{PolicyEngine, PolicyInput, RegoPolicyEngine};
use sheeled_redact::{redact, PseudonymMap, RedactionPolicy};
use std::io::Read;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "sheeled",
    version,
    about = "Sheeled — a guardrail for AI in Africa"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Scan text for African PII and print findings.
    Scan {
        /// Text to scan. If omitted, reads from --file or stdin.
        text: Option<String>,
        /// Read input from a file.
        #[arg(long)]
        file: Option<String>,
        /// Output findings as JSON.
        #[arg(long)]
        json: bool,
        /// Restrict to a single jurisdiction (ISO 3166-1 alpha-2, e.g. NG).
        #[arg(long)]
        jurisdiction: Option<String>,
    },
    /// Scan and print the redacted text.
    Redact {
        /// Text to redact. If omitted, reads from stdin.
        text: Option<String>,
        /// Read input from a file.
        #[arg(long)]
        file: Option<String>,
        /// Redaction mode: mask, partial, remove, report.
        #[arg(long, default_value = "mask")]
        mode: String,
    },
    /// List registered country packs.
    Packs,
    /// Evaluate a transfer policy decision.
    Check {
        /// Origin jurisdiction, e.g. NG.
        #[arg(long)]
        from: String,
        /// Destination jurisdiction, e.g. KE.
        #[arg(long)]
        to: String,
        /// Claimed legal basis, e.g. consent, contract_necessity, licence.
        #[arg(long)]
        basis: Option<String>,
        /// Whether documented consent exists.
        #[arg(long, default_value_t = false)]
        consent: bool,
    },
    /// Scan text for content-safety hits (fraud patterns, toxicity).
    Content {
        /// Text to scan. If omitted, reads from stdin.
        text: Option<String>,
        /// Read input from a file.
        #[arg(long)]
        file: Option<String>,
    },
    /// Generate synthetic data: BIO-tagged training sentences, or a regression
    /// corpus for the rules engine.
    Dataset {
        #[command(subcommand)]
        what: DatasetCommand,
    },
}

#[derive(Subcommand)]
enum DatasetCommand {
    /// Emit BIO-tagged sentences (JSON Lines) for model training.
    Train {
        /// Number of sentences.
        #[arg(long, default_value_t = 1000)]
        count: usize,
        /// Deterministic seed.
        #[arg(long, default_value_t = 42)]
        seed: u64,
        /// Write to a file instead of stdout.
        #[arg(long)]
        out: Option<String>,
        /// Output format: `spans` (tokenizer-agnostic, for training) or `bio`.
        #[arg(long, default_value = "spans")]
        format: String,
    },
    /// Emit a regression corpus (JSON) with expected entities.
    Regression {
        #[arg(long, default_value_t = 1000)]
        count: usize,
        #[arg(long, default_value_t = 42)]
        seed: u64,
        #[arg(long)]
        out: Option<String>,
    },
    /// Build a corpus and run the rules engine over it, reporting pass/fail.
    Verify {
        #[arg(long, default_value_t = 1000)]
        count: usize,
        #[arg(long, default_value_t = 42)]
        seed: u64,
        /// Print only the summary line.
        #[arg(long)]
        quiet: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<(), String> {
    match cli.command {
        Command::Scan {
            text,
            file,
            json,
            jurisdiction,
        } => {
            let input = read_input(text, file)?;
            let engine = build_engine(jurisdiction.as_deref())?;

            let findings = match jurisdiction {
                Some(code) => {
                    let j = Jurisdiction::from_code(&code)
                        .ok_or_else(|| format!("unknown jurisdiction: {code}"))?;
                    engine.scan_jurisdiction(&input, j)
                }
                None => engine.scan(&input),
            };

            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&to_json(&input, &findings))
                        .map_err(|e| e.to_string())?
                );
            } else if findings.is_empty() {
                println!("no findings");
            } else {
                for f in &findings {
                    let span = format!("{}..{}", f.span.start, f.span.end);
                    println!(
                        "{} [{}] {} — \"{}\"{}",
                        f.entity.label(),
                        confidence_label(f.confidence),
                        span,
                        f.slice(&input),
                        f.uncertainty
                            .as_ref()
                            .map(|u| format!("  (unconfirmed: {})", u.note))
                            .unwrap_or_default(),
                    );
                }
                println!("\n{} finding(s)", findings.len());
            }
            Ok(())
        }
        Command::Redact { text, file, mode } => {
            let input = read_input(text, file)?;
            let engine = Engine::new(EngineConfig::default());
            let findings = engine.scan(&input);

            let mut policy = RedactionPolicy::new();
            let m = parse_mode(&mode)?;
            for entity in all_entities() {
                policy.set(entity, m);
            }

            let mut map = PseudonymMap::new();
            let out = redact(&input, &findings, &policy, &mut map);
            println!("{out}");
            Ok(())
        }
        Command::Packs => {
            for pack in sheeled_packs::all_packs() {
                let r = pack.regulator();
                println!("{} — {}", pack.code().code(), r.name);
                println!("  law: {}", r.law);
                println!(
                    "  breach notification: {}",
                    pack.breach_notification()
                        .map(|b| {
                            let mut s = b.standard.to_string();
                            if let Some(h) = b.guidance_hours {
                                s.push_str(&format!(" (guidance: {h}h)"));
                            }
                            s
                        })
                        .unwrap_or_else(|| "no statutory duty".to_string())
                );
                let entities: Vec<&str> = pack
                    .detectors()
                    .iter()
                    .flat_map(|d| d.entities().to_vec())
                    .map(|e| e.label())
                    .collect();
                let mut entities = entities;
                entities.sort();
                entities.dedup();
                println!("  entities: {}", entities.join(", "));
                let unc = pack.uncertainties();
                if !unc.is_empty() {
                    println!("  uncertainties: {} (see docs)", unc.len());
                }
                println!();
            }
            Ok(())
        }
        Command::Check {
            from,
            to,
            basis,
            consent,
        } => {
            let mut input = PolicyInput::new(
                Jurisdiction::from_code(&from).ok_or_else(|| format!("unknown: {from}"))?,
            );
            input.destination_jurisdiction =
                Some(Jurisdiction::from_code(&to).ok_or_else(|| format!("unknown: {to}"))?);
            input.legal_basis = basis;
            input.consent_documented = consent;

            let engine = RegoPolicyEngine::embedded().map_err(|e| e.to_string())?;
            let decision = engine.evaluate(&input).map_err(|e| e.to_string())?;
            println!(
                "{}",
                serde_json::to_string_pretty(&decision).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        Command::Content { text, file } => {
            let input = read_input(text, file)?;
            let engine = Engine::new(EngineConfig {
                use_content_safety: true,
                ..Default::default()
            });
            let hits = engine.scan_content(&input);
            if hits.is_empty() {
                println!("no content-safety hits");
            } else {
                for h in &hits {
                    println!(
                        "{:?} / {:?} [{:?}] \"{}\" ({})",
                        h.category, h.severity, h.action, h.term, h.language
                    );
                }
                println!("\n{} hit(s)", hits.len());
            }
            Ok(())
        }
        Command::Dataset { what } => match what {
            DatasetCommand::Train {
                count,
                seed,
                out,
                format,
            } => {
                let body = match format.as_str() {
                    "spans" => sheeled_dataset::span_to_jsonl(
                        &sheeled_dataset::build_span_dataset(count, seed),
                    ),
                    "bio" => sheeled_dataset::bio_to_jsonl(&sheeled_dataset::build_bio_dataset(
                        count, seed,
                    )),
                    other => {
                        return Err(format!("unknown format {other:?}; use `spans` or `bio`"));
                    }
                };
                write_out(out, body)?;
                Ok(())
            }
            DatasetCommand::Regression { count, seed, out } => {
                let cases = sheeled_dataset::regression::build(count, seed);
                let body = sheeled_dataset::regression_to_json(&cases);
                write_out(out, body)?;
                Ok(())
            }
            DatasetCommand::Verify { count, seed, quiet } => {
                let cases = sheeled_dataset::regression::build(count, seed);
                let results = sheeled_dataset::verify(&cases);
                let passed = results.iter().filter(|r| r.ok).count();
                let total = results.len();
                if !quiet {
                    for r in results.iter().filter(|r| !r.ok) {
                        let kind = if r.expected.is_empty() {
                            "NEGATIVE"
                        } else {
                            "POSITIVE"
                        };
                        println!(
                            "[{kind}] expected {:?}, found {:?}\n        {}",
                            r.expected, r.found, r.text
                        );
                    }
                }
                println!("regression corpus: {passed}/{total} passed");
                if passed == total {
                    Ok(())
                } else {
                    Err(format!("{} case(s) failed", total - passed))
                }
            }
        },
    }
}

/// Write `body` to a file if `out` is set, otherwise to stdout.
fn write_out(out: Option<String>, body: String) -> Result<(), String> {
    match out {
        Some(path) => std::fs::write(&path, body).map_err(|e| format!("write {path}: {e}")),
        None => {
            print!("{body}");
            Ok(())
        }
    }
}

fn build_engine(jurisdiction: Option<&str>) -> Result<Engine, String> {
    let config = match jurisdiction {
        Some(code) => {
            let j = Jurisdiction::from_code(code)
                .ok_or_else(|| format!("unknown jurisdiction: {code}"))?;
            EngineConfig {
                jurisdictions: vec![j],
                ..Default::default()
            }
        }
        None => EngineConfig::default(),
    };
    Ok(Engine::new(config))
}

fn read_input(text: Option<String>, file: Option<String>) -> Result<String, String> {
    if let Some(t) = text {
        return Ok(t);
    }
    if let Some(path) = file {
        return std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"));
    }
    let mut buf = String::new();
    std::io::stdin()
        .read_to_string(&mut buf)
        .map_err(|e| e.to_string())?;
    Ok(buf)
}

fn parse_mode(s: &str) -> Result<sheeled_redact::RedactMode, String> {
    use sheeled_redact::RedactMode::*;
    match s.to_ascii_lowercase().as_str() {
        "mask" => Ok(Mask),
        "partial" => Ok(Partial),
        "remove" => Ok(Remove),
        "report" => Ok(Report),
        "tokenize" => Ok(Tokenize),
        other => Err(format!("unknown redaction mode: {other}")),
    }
}

fn all_entities() -> Vec<EntityKind> {
    sheeled_packs::all_entities()
}

fn confidence_label(c: Confidence) -> &'static str {
    match c {
        Confidence::High => "high",
        Confidence::Medium => "medium",
        Confidence::Low => "low",
    }
}

fn to_json(input: &str, findings: &[sheeled_core::Finding]) -> serde_json::Value {
    serde_json::json!({
        "findings": findings.iter().map(|f| serde_json::json!({
            "entity": f.entity.label(),
            "start": f.span.start,
            "end": f.span.end,
            "confidence": confidence_label(f.confidence),
            "jurisdiction": f.jurisdiction.code(),
            "sensitivity": format!("{:?}", f.sensitivity),
            "match": f.slice(input),
            "uncertainty": f.uncertainty.as_ref().map(|u| u.note.clone()),
        })).collect::<Vec<_>>(),
        "count": findings.len(),
    })
}
