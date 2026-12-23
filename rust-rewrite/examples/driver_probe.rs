use rwr_x_core::session::{run, NetworkEvent};
use std::time::Duration;
use tokio::sync::mpsc;
#[tokio::main(flavor = "current_thread")]
async fn main() {
    let (tx, mut rx) = mpsc::channel(8);
    let task = tokio::spawn(run("mock-test-only".into(), 42, tx.clone()));
    for _ in 0..2 {
        let (id, event) = tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(id, 42);
        assert!(matches!(event, NetworkEvent::Frame(..)));
    }
    assert!(matches!(
        tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .unwrap(),
        Some((42, NetworkEvent::Retrying))
    ));
    // After the two-second retry, the mock service streams again.
    assert!(matches!(
        tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .unwrap(),
        Some((42, NetworkEvent::Frame(..)))
    ));
    task.abort();
    let _ = task.await;
    let denied = tokio::spawn(run("rejected".into(), 43, tx));
    loop {
        let (id, event) = tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .unwrap()
            .unwrap();
        if id == 43 {
            assert!(matches!(event, NetworkEvent::Rejected));
            break;
        }
    }
    denied.await.unwrap();
    println!("Session retries, generation routing, cancellation and auth rejection passed.");
}
