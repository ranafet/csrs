//! Rust library for the Call Sign Resolution Service (CSRS) reference protocol.
//!
//! The Protocol Buffers types are available in [`protocol`] and re-exported at
//! the crate root. Messages implement [`prost::Message`] and can be encoded to
//! or decoded from the protocol's protobuf wire format.
//!
//! ```
//! use csrs::ResolveRequest;
//! use prost::Message;
//!
//! let request = ResolveRequest::new([0x00, 0x11, 0x22, 0x33, 0x44, 0x55]);
//! let encoded = request.encode_to_vec();
//! let decoded = ResolveRequest::decode(encoded.as_slice()).unwrap();
//! assert_eq!(decoded, request);
//! ```

/// Protocol Buffer message and enum definitions from `proto/*.proto`.
pub mod protocol {
    include!(concat!(env!("OUT_DIR"), "/_.rs"));
}

pub use protocol::*;

impl ResolveRequest {
    /// Creates a call-sign resolution request for the supplied MAC address bytes.
    pub fn new(mac_address: impl Into<Vec<u8>>) -> Self {
        Self {
            mac_address: mac_address.into(),
        }
    }
}

impl ResolveResponse {
    /// Creates a successful response containing the resolved station.
    pub fn resolved(station: Station) -> Self {
        Self {
            payload: Some(resolve_response::Payload::Station(station)),
        }
    }

    /// Creates a failure response.
    pub fn failure() -> Self {
        Self {
            payload: Some(resolve_response::Payload::FailureResponse(Failure {})),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prost::Message;

    #[test]
    fn resolve_request_round_trips() {
        let request = ResolveRequest::new([0x00, 0x11, 0x22, 0x33, 0x44, 0x55]);
        let encoded = request.encode_to_vec();
        let decoded = ResolveRequest::decode(encoded.as_slice()).unwrap();

        assert_eq!(decoded, request);
    }

    #[test]
    fn station_response_round_trips() {
        let response = ResolveResponse::resolved(Station {
            id: 42,
            mac_address: vec![0x00, 0x11, 0x22, 0x33, 0x44, 0x55],
            callsign: Some(Callsign {
                prefix: "W".into(),
                region: 1,
                suffix: "ABC".into(),
            }),
            station_type: StationType::Simplex as i32,
        });
        let encoded = response.encode_to_vec();
        let decoded = ResolveResponse::decode(encoded.as_slice()).unwrap();

        assert_eq!(decoded, response);
    }

    #[test]
    fn failure_response_round_trips() {
        let response = ResolveResponse::failure();
        let encoded = response.encode_to_vec();
        let decoded = ResolveResponse::decode(encoded.as_slice()).unwrap();

        assert_eq!(decoded, response);
    }
}
