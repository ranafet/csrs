use std::error::Error;

const PROTOS: &[&str] = &[
    "proto/callsign.proto",
    "proto/radio_emission.proto",
    "proto/requests.proto",
    "proto/station.proto",
];

fn main() -> Result<(), Box<dyn Error>> {
    for proto in PROTOS {
        println!("cargo:rerun-if-changed={proto}");
    }

    prost_build::Config::new()
        .protoc_executable(protoc_bin_vendored::protoc_bin_path()?)
        .compile_protos(PROTOS, &["proto"])?;

    Ok(())
}
