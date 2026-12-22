//! Offline integration test client for tests/mock_transport.py.
use rwr_x_core::{telemetry::Annunciator, transport::TelemetryStream};

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let mut stream = TelemetryStream::connect("mock-test-only")
        .await
        .expect("mock subscription");
    let first = stream.next().await.unwrap().unwrap();
    assert_eq!(first.ship, "GLSN_Shiv");
    assert_eq!(first.ammo, [Some(8), Some(3)]);
    assert_eq!(first.missile, Annunciator::Nominal);
    let second = stream.next().await.unwrap().unwrap();
    assert_eq!(second.ammo, [Some(5), Some(0)]);
    assert_eq!(second.missile, Annunciator::MajorFlashing);
    assert!(stream.next().await.unwrap().is_none());
    let rejected = match TelemetryStream::connect("rejected").await {
        Err(status) => status,
        Ok(mut s) => s.next().await.expect_err("mock should reject the key"),
    };
    assert_eq!(rejected.code(), tonic::Code::Unauthenticated);
    println!("Mock gRPC subscription, wire decoding and rejected authorization passed.");
}
