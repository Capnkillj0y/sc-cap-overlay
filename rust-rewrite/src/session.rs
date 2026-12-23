//! Cancellable local subscription driver. The host owns credential storage, audio and timers.
use crate::telemetry::Frame;
use crate::transport::TelemetryStream;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tonic::Code;

pub enum NetworkEvent {
    Frame(Frame, Instant),
    Retrying,
    Rejected,
}
/// The generation id lets the host discard queued events from an aborted subscription.
pub async fn run(key: String, generation: u64, tx: mpsc::Sender<(u64, NetworkEvent)>) {
    loop {
        let result = match TelemetryStream::connect(&key).await {
            Ok(mut stream) => loop {
                match stream.next().await {
                    Ok(Some(frame)) => {
                        if tx
                            .send((generation, NetworkEvent::Frame(frame, Instant::now())))
                            .await
                            .is_err()
                        {
                            return;
                        }
                    }
                    Ok(None) => break Ok(()),
                    Err(e) => break Err(e),
                }
            },
            Err(e) => Err(e),
        };
        if result.as_ref().err().is_some_and(|e| {
            matches!(
                e.code(),
                Code::Unauthenticated | Code::PermissionDenied | Code::InvalidArgument
            )
        }) {
            let _ = tx.send((generation, NetworkEvent::Rejected)).await;
            return;
        }
        if tx.send((generation, NetworkEvent::Retrying)).await.is_err() {
            return;
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}
