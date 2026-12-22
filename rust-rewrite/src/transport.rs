//! Local-only, read-only telemetry stream. The caller owns retries and cancellation.
//! No process injection, game memory access, or game file modification.
use crate::telemetry::{Frame, WireFrame};
use prost::Message;
use std::time::Duration;
use tonic::{client::Grpc, codec::ProstCodec, transport::Endpoint, Request, Status, Streaming};

pub const ENDPOINT: &str = "http://127.0.0.1:2942";
pub const RPC: &str = "/sc.game.telemetry.v1.GameTelemetryService/TelemetryStream";

#[derive(Clone, PartialEq, Message)]
struct EmptyRequest {}

pub struct TelemetryStream(Streaming<WireFrame>);
impl TelemetryStream {
    pub async fn connect(key: &str) -> Result<Self, Status> {
        let key = key.trim();
        if key.is_empty() || !key.bytes().all(|b| (32..=126).contains(&b)) {
            return Err(Status::invalid_argument(
                "Invalid local telemetry passphrase",
            ));
        }
        let mut auth = format!("Bearer {key}")
            .parse::<tonic::metadata::MetadataValue<_>>()
            .map_err(|_| Status::invalid_argument("Invalid local telemetry passphrase"))?;
        auth.set_sensitive(true);
        let endpoint = Endpoint::from_static(ENDPOINT).connect_timeout(Duration::from_secs(5));
        let channel = endpoint
            .connect()
            .await
            .map_err(|_| Status::unavailable("Local telemetry unavailable"))?;
        let mut client = Grpc::new(channel);
        let mut request = Request::new(EmptyRequest {});
        request.metadata_mut().insert("authorization", auth);
        let response = tokio::time::timeout(Duration::from_secs(5), async {
            client
                .ready()
                .await
                .map_err(|_| Status::unavailable("Local telemetry unavailable"))?;
            client
                .server_streaming(
                    request,
                    tonic::codegen::http::uri::PathAndQuery::from_static(RPC),
                    ProstCodec::<EmptyRequest, WireFrame>::default(),
                )
                .await
        })
        .await
        .map_err(|_| Status::deadline_exceeded("Telemetry subscription timed out"))??;
        Ok(Self(response.into_inner()))
    }

    /// A five-second stall terminates the subscription; the engine clears alerts
    /// separately after one second without a fresh frame.
    pub async fn next(&mut self) -> Result<Option<Frame>, Status> {
        tokio::time::timeout(Duration::from_secs(5), self.0.message())
            .await
            .map_err(|_| Status::deadline_exceeded("Telemetry stalled"))?
            .map(|wire| wire.map(Into::into))
    }
}
