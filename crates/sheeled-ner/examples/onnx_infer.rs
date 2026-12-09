//! Load an exported ONNX bundle through the real OnnxNer backend and tag text.
//!
//! Run:
//!   cargo run -p sheeled-ner --features onnx --example onnx_infer -- <bundle-dir>

#[cfg(feature = "onnx")]
fn main() {
    let dir = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "training/model/onnx".to_string());

    println!("loading bundle: {dir}");
    let ner = match sheeled_ner::onnx::OnnxNer::from_dir(&dir, 0.5) {
        Ok(n) => n,
        Err(e) => {
            eprintln!("load failed: {e}");
            std::process::exit(1);
        }
    };

    use sheeled_ner::NerBackend;
    let samples = [
        "Customer NIN 13478900989 on file.",
        "BVN 22134567890 was provided at onboarding.",
        "Call me on +2348021234567 tomorrow.",
        "Order reference 10293847561 shipped.",
        "The customer's KRA PIN is A123456789Z.",
    ];
    for s in samples {
        println!("\n{s}");
        for tag in ner.tag(s) {
            println!(
                "    {:?} [{:.2}] {} {}..{}",
                tag.entity, tag.score, tag.label, tag.span.start, tag.span.end
            );
        }
    }
}

#[cfg(not(feature = "onnx"))]
fn main() {
    eprintln!("build with --features onnx");
}
