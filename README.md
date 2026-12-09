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
