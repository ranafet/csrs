use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use csrs::{Callsign, ResolveRequest, ResolveResponse, Station, StationType};
use futuresdr::async_net::{TcpListener, TcpStream};
use futuresdr::futures::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use futuresdr::prelude::{Flowgraph, Pmt, Runtime};
use futuresdr::runtime::dev::prelude::*;
use prost::Message;
use serde::Deserialize;

const DEFAULT_CONFIG_PATH: &str = "/etc/csrsrc.toml";
const DEFAULT_LISTEN_ADDRESS: &str = "127.0.0.1:7357";
const MAX_FRAME_SIZE: usize = 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ServerConfig {
    #[serde(default = "default_listen_address")]
    listen: String,
    stations: Vec<StationRecord>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StationRecord {
    id: u32,
    mac_address: String,
    callsign: CallsignRecord,
    station_type: ConfigStationType,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CallsignRecord {
    prefix: String,
    region: i32,
    suffix: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum ConfigStationType {
    Simplex,
    Repeater,
}

fn default_listen_address() -> String {
    DEFAULT_LISTEN_ADDRESS.to_owned()
}

#[derive(Block)]
#[message_inputs(resolve)]
#[null_kernel]
struct ResolverBlock {
    stations: Arc<HashMap<Vec<u8>, Station>>,
}

impl ResolverBlock {
    async fn resolve(
        &mut self,
        _io: &mut WorkIo,
        _messages: &mut MessageOutputs,
        _meta: &BlockMeta,
        message: Pmt,
    ) -> Result<Pmt> {
        let Pmt::Blob(request) = message else {
            return Ok(Pmt::InvalidValue);
        };

        let response = resolve_request(&self.stations, &request);
        let mut framed_response = Vec::with_capacity(response.encoded_len() + 5);
        response.encode_length_delimited(&mut framed_response)?;
        Ok(Pmt::Blob(framed_response))
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let config_path = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_CONFIG_PATH));
    if args.next().is_some() {
        return Err("usage: csrs-server [config-file]".into());
    }

    let config_text = fs::read_to_string(&config_path)?;
    let config: ServerConfig = toml::from_str(&config_text)?;
    let stations = load_database(config.stations)?;

    let runtime = Runtime::new();
    let mut flowgraph = Flowgraph::new();
    let resolver_block = flowgraph.add(ResolverBlock {
        stations: Arc::new(stations),
    })?;
    let running_flowgraph = runtime.start(flowgraph)?;
    let resolver = running_flowgraph.block(resolver_block.id());
    let listen_address = config.listen;

    futuresdr::runtime::block_on(run_server(listen_address, resolver, &runtime))?;

    Ok(())
}

async fn run_server(
    listen_address: String,
    resolver: futuresdr::runtime::FlowgraphBlockHandle,
    runtime: &Runtime,
) -> io::Result<()> {
    let listener = TcpListener::bind(&listen_address).await?;
    eprintln!("CSRS server listening on {listen_address}");

    loop {
        let (stream, peer) = listener.accept().await?;
        let resolver = resolver.clone();
        runtime.spawn_background(async move {
            if let Err(error) = serve_connection(stream, resolver).await {
                eprintln!("CSRS client {peer} disconnected after error: {error}");
            }
        });
    }
}

fn load_database(records: Vec<StationRecord>) -> io::Result<HashMap<Vec<u8>, Station>> {
    if records.is_empty() {
        return Err(invalid_config("stations must contain at least one record"));
    }

    let mut station_ids = HashSet::with_capacity(records.len());
    let mut stations = HashMap::with_capacity(records.len());

    for record in records {
        if !station_ids.insert(record.id) {
            return Err(invalid_config(format!(
                "duplicate station id {}",
                record.id
            )));
        }

        let mac_address = parse_mac_address(&record.mac_address).map_err(|error| {
            invalid_config(format!(
                "station {} has an invalid mac_address: {error}",
                record.id
            ))
        })?;
        let callsign = Callsign {
            prefix: record.callsign.prefix,
            region: record.callsign.region,
            suffix: record.callsign.suffix,
        };
        let station_type = match record.station_type {
            ConfigStationType::Simplex => StationType::Simplex,
            ConfigStationType::Repeater => StationType::Repeater,
        };
        let station = Station {
            id: record.id,
            mac_address: mac_address.clone(),
            callsign: Some(callsign),
            station_type: station_type as i32,
        };

        if stations.insert(mac_address.clone(), station).is_some() {
            return Err(invalid_config(format!(
                "duplicate station MAC address {:02x?}",
                mac_address
            )));
        }
    }

    Ok(stations)
}

fn parse_mac_address(address: &str) -> Result<Vec<u8>, String> {
    let address = address.trim();
    if !address.is_ascii() {
        return Err("address must contain only ASCII hexadecimal digits".into());
    }
    if address.contains(':') && address.contains('-') {
        return Err("do not mix ':' and '-' separators".into());
    }

    let separator = if address.contains(':') {
        Some(':')
    } else if address.contains('-') {
        Some('-')
    } else {
        None
    };

    if let Some(separator) = separator {
        if address.split(separator).any(|octet| octet.len() != 2) {
            return Err("each separated octet must contain two hexadecimal digits".into());
        }
    }

    let compact = address.replace(':', "").replace('-', "");
    if compact.is_empty() || compact.len() % 2 != 0 {
        return Err("address must contain one or more complete hexadecimal octets".into());
    }

    compact
        .as_bytes()
        .chunks_exact(2)
        .map(|octet| {
            let octet = std::str::from_utf8(octet).expect("ASCII address");
            u8::from_str_radix(octet, 16)
                .map_err(|_| format!("invalid hexadecimal octet '{octet}'"))
        })
        .collect()
}

fn resolve_request(stations: &HashMap<Vec<u8>, Station>, request_wire: &[u8]) -> ResolveResponse {
    match ResolveRequest::decode(request_wire) {
        Ok(request) => stations
            .get(&request.mac_address)
            .cloned()
            .map(ResolveResponse::resolved)
            .unwrap_or_else(ResolveResponse::failure),
        Err(_) => ResolveResponse::failure(),
    }
}

async fn serve_connection(
    mut stream: TcpStream,
    resolver: futuresdr::runtime::FlowgraphBlockHandle,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    while let Some(request) = read_frame(&mut stream).await? {
        let response = resolver.call("resolve", Pmt::Blob(request)).await?;
        let Pmt::Blob(response) = response else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "FutureSDR resolver returned a non-blob response",
            )
            .into());
        };
        stream.write_all(&response).await?;
    }

    Ok(())
}

async fn read_frame<R>(reader: &mut R) -> io::Result<Option<Vec<u8>>>
where
    R: AsyncRead + Unpin,
{
    let mut length = 0usize;
    let mut frame_length = None;

    for index in 0..5 {
        let mut byte = [0u8; 1];
        let read = reader.read(&mut byte).await?;
        if read == 0 {
            if index == 0 {
                return Ok(None);
            }
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "incomplete protobuf frame length",
            ));
        }

        if index == 4 && byte[0] > 0x0f {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "protobuf frame length exceeds 32 bits",
            ));
        }
        length |= ((byte[0] & 0x7f) as usize) << (index * 7);

        if byte[0] & 0x80 == 0 {
            frame_length = Some(length);
            break;
        }
    }

    let Some(frame_length) = frame_length else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "protobuf frame length uses more than five bytes",
        ));
    };
    if frame_length > MAX_FRAME_SIZE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("protobuf frame exceeds {MAX_FRAME_SIZE} bytes"),
        ));
    }

    let mut frame = vec![0; frame_length];
    reader.read_exact(&mut frame).await?;
    Ok(Some(frame))
}

fn invalid_config(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_mac_address_formats() {
        assert_eq!(
            parse_mac_address("02:11:22:aa:bb:cc").unwrap(),
            vec![0x02, 0x11, 0x22, 0xaa, 0xbb, 0xcc]
        );
        assert_eq!(
            parse_mac_address("02-11-22-AA-BB-CC").unwrap(),
            vec![0x02, 0x11, 0x22, 0xaa, 0xbb, 0xcc]
        );
        assert_eq!(
            parse_mac_address("021122AABBCC").unwrap(),
            vec![0x02, 0x11, 0x22, 0xaa, 0xbb, 0xcc]
        );
    }

    #[test]
    fn futuresdr_message_block_resolves_a_request() {
        let address = vec![0x02, 0x11, 0x22, 0xaa, 0xbb, 0xcc];
        let station = Station {
            id: 7,
            mac_address: address.clone(),
            callsign: Some(Callsign {
                prefix: "W".into(),
                region: 1,
                suffix: "ABC".into(),
            }),
            station_type: StationType::Simplex as i32,
        };
        let runtime = Runtime::new();
        let mut flowgraph = Flowgraph::new();
        let resolver = flowgraph
            .add(ResolverBlock {
                stations: Arc::new(HashMap::from([(address.clone(), station.clone())])),
            })
            .unwrap();
        let running = runtime.start(flowgraph).unwrap();
        let request = ResolveRequest::new(address);
        let response = futuresdr::runtime::block_on(running.call(
            resolver.id(),
            "resolve",
            Pmt::Blob(request.encode_to_vec()),
        ))
        .unwrap();
        let Pmt::Blob(response) = response else {
            panic!("resolver block did not return a protobuf blob");
        };

        assert_eq!(
            ResolveResponse::decode_length_delimited(response.as_slice()).unwrap(),
            ResolveResponse::resolved(station)
        );
        futuresdr::runtime::block_on(running.stop_and_wait()).unwrap();
    }

    #[test]
    fn resolves_known_addresses_and_returns_failure_for_unknown_ones() {
        let address = vec![0x02, 0x11, 0x22, 0xaa, 0xbb, 0xcc];
        let station = Station {
            id: 7,
            mac_address: address.clone(),
            callsign: Some(Callsign {
                prefix: "W".into(),
                region: 1,
                suffix: "ABC".into(),
            }),
            station_type: StationType::Simplex as i32,
        };
        let database = HashMap::from([(address.clone(), station.clone())]);
        let request = ResolveRequest::new(address);

        assert_eq!(
            resolve_request(&database, &request.encode_to_vec()),
            ResolveResponse::resolved(station)
        );
        assert_eq!(
            resolve_request(&database, &ResolveRequest::new([1, 2, 3]).encode_to_vec()),
            ResolveResponse::failure()
        );
        assert_eq!(
            resolve_request(&database, &[0xff]),
            ResolveResponse::failure()
        );
    }
}
