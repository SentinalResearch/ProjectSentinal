use super::*;
use std::sync::{
    atomic::{AtomicU32, Ordering},
    Arc,
};

fn address() -> SocketAddr {
    "100.66.29.67:7420".parse().unwrap()
}

#[tokio::test]
async fn waits_until_the_address_exists() {
    let (_keep, shutdown) = watch::channel(false);
    let tries = Arc::new(AtomicU32::new(0));
    let counted = tries.clone();
    let listener = wait_for(address(), Duration::from_millis(1), shutdown, |_| {
        let attempt = counted.fetch_add(1, Ordering::SeqCst);
        async move {
            if attempt < 3 {
                Err(io::Error::from(io::ErrorKind::AddrNotAvailable))
            } else {
                Ok("listening")
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(listener, Some("listening"));
    assert_eq!(tries.load(Ordering::SeqCst), 4);
}

#[tokio::test]
async fn another_error_is_returned_at_once() {
    let (_keep, shutdown) = watch::channel(false);
    let result = wait_for(address(), Duration::from_millis(1), shutdown, |_| async {
        Err::<(), _>(io::Error::from(io::ErrorKind::AddrInUse))
    })
    .await;
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::AddrInUse);
}

#[tokio::test]
async fn shutdown_ends_the_wait() {
    let (stop, shutdown) = watch::channel(false);
    let waiting = tokio::spawn(wait_for(
        address(),
        Duration::from_secs(60),
        shutdown,
        |_| async { Err::<(), _>(io::Error::from(io::ErrorKind::AddrNotAvailable)) },
    ));
    tokio::time::sleep(Duration::from_millis(20)).await;
    stop.send(true).unwrap();
    let result = tokio::time::timeout(Duration::from_secs(2), waiting)
        .await
        .unwrap()
        .unwrap();
    assert!(result.unwrap().is_none());
}

/// A real address no Machine has (TEST-NET-1): waiting, not an error.
#[tokio::test]
async fn a_missing_address_is_waited_for() {
    let (_keep, shutdown) = watch::channel(false);
    let missing: SocketAddr = "192.0.2.1:0".parse().unwrap();
    let waiting = tokio::time::timeout(
        Duration::from_millis(300),
        when_available(missing, shutdown),
    )
    .await;
    assert!(waiting.is_err(), "still waiting, did not fail: {waiting:?}");
}
