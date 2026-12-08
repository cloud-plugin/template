use std::{env, fs, path::PathBuf};

// Generates the gRPC bindings for the plugin contract named in ../manifest.yml.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=../manifest.yml");
    println!("cargo:rerun-if-changed=../proto");
    let manifest = fs::read_to_string("../manifest.yml")?;
    let namespace = manifest
        .lines()
        .find_map(|line| line.strip_prefix("namespace:"))
        .map(str::trim)
        .ok_or("manifest.yml has no namespace")?;
    let source = PathBuf::from("../proto").join(namespace.replace('.', "/"));
    let mut protos = Vec::new();
    for entry in fs::read_dir(&source)? {
        let path = entry?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "proto")
        {
            protos.push(path);
        }
    }
    if protos.len() != 1 {
        return Err(format!("expected one .proto file in {}", source.display()).into());
    }
    let mut prost = tonic_prost_build::Config::new();
    prost.protoc_executable(protoc_bin_vendored::protoc_bin_path()?);
    // The only Core type a plugin read receives is defined by hand in main.rs.
    prost.extern_path(".spitzli.cloud.v1", "crate::cloud");
    tonic_prost_build::configure().compile_with_config(
        prost,
        &protos,
        &[PathBuf::from("../proto")],
    )?;
    let out = PathBuf::from(env::var("OUT_DIR")?);
    fs::rename(out.join(format!("{namespace}.rs")), out.join("contract.rs"))?;
    Ok(())
}
