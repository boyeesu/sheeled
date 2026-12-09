//! Generates tonic service and prost message code from the ext_proc proto.
//!
//! `protoc` comes from `protoc-bin-vendored`, so the build needs no system
//! protobuf installation.

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Point prost at the bundled protoc.
    std::env::set_var("PROTOC", protoc_bin_vendored::protoc_bin_path()?);

    tonic_build::configure()
        .build_server(true)
        .build_client(false)
        .compile_protos(&["proto/ext_proc.proto"], &["proto"])?;

    println!("cargo:rerun-if-changed=proto/ext_proc.proto");
    Ok(())
}
