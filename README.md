# Call Sign Resolution Service

A Rust library containing the Call Sign Resolution Service (CSRS) reference
protocol for resolving a MAC address to a station call sign in an amateur packet
radio environment.

The Protocol Buffer types generated from `proto/*.proto` are exposed in
`csrs::protocol` and re-exported from the crate root. Messages implement
`prost::Message` for protobuf wire encoding and decoding:

```rust
use csrs::ResolveRequest;
use prost::Message;

let request = ResolveRequest::new([0x00, 0x11, 0x22, 0x33, 0x44, 0x55]);
let wire_bytes = request.encode_to_vec();
let decoded = ResolveRequest::decode(wire_bytes.as_slice()).unwrap();
assert_eq!(decoded, request);
```

Use `ResolveResponse::resolved(station)` or `ResolveResponse::failure()` to
construct the response oneof. The library does not impose a MAC address length
beyond the bytes field defined by the protocol.

## Reference server

The `csrs-server` binary uses a FutureSDR message block for request resolution.
It reads `/etc/csrsrc.toml` by default; pass a different config path as its
single argument when running locally:

```sh
cargo run --bin csrs-server -- ./csrsrc.toml
```

The configuration contains a `stations` list. The server binds to
`127.0.0.1:7357` unless `listen` is set. Station MAC addresses may use colon-
separated, hyphen-separated, or compact hexadecimal octets.

```toml
listen = "127.0.0.1:7357"

[[stations]]
id = 1
mac_address = "02:11:22:aa:bb:cc"
station_type = "simplex"

[stations.callsign]
prefix = "W"
region = 1
suffix = "ABC"
```

TCP payloads use protobuf length-delimited framing: each request is a
length-delimited `ResolveRequest`, and each reply is a length-delimited
`ResolveResponse`. Frames over 1 MiB are rejected. Unknown MAC addresses return
the protocol's `Failure` response. The protocol has no authentication, so keep
the listener on a trusted network or loopback unless protected externally.
