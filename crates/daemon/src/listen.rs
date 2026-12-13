//! The daemon's listener on its configured address, usually this Machine's
//! Tailscale address. After login, wake or a network change that address
//! exists only once Tailscale connects; until then the daemon waits for it,
//! answering on its local socket, instead of exiting into a restart loop.

use std::{future::Future, io, net::SocketAddr, time::Duration};
use tokio::sync::watch;

/// How often to try again while the address is missing.
pub const RETRY: Duration = Duration::from_secs(2);

/// Listen on `address`, waiting while it does not exist on this Machine.
/// `None` when shutdown is asked for first. Any other error is returned.
pub async fn when_available(
    address: SocketAddr,
    shutdown: watch::Receiver<bool>,
) -> io::Result<Option<tokio::net::TcpListener>> {
    wait_for(address, RETRY, shutdown, tokio::net::TcpListener::bind).await
}

/// [`when_available`] with the bind and the retry time given.
pub async fn wait_for<L, F, Fut>(
    address: SocketAddr,
    retry: Duration,
    mut shutdown: watch::Receiver<bool>,
    mut bind: F,
) -> io::Result<Option<L>>
where
    F: FnMut(SocketAddr) -> Fut,
    Fut: Future<Output = io::Result<L>>,
{
    let mut said = false;
    loop {
        if *shutdown.borrow() {
            return Ok(None);
        }
        match bind(address).await {
            Ok(listener) => {
                if said {
                    tracing::info!(%address, "the address is available now");
                }
                return Ok(Some(listener));
            }
            Err(error) if error.kind() == io::ErrorKind::AddrNotAvailable => {
                if !said {
                    tracing::warn!(
                        %address,
                        "the address is not on this Machine yet (is Tailscale connected?); waiting for it"
                    );
                    said = true;
                }
            }
            Err(error) => return Err(error),
        }
        tokio::select! {
            () = tokio::time::sleep(retry) => {}
            changed = shutdown.changed() => {
                if changed.is_err() {
                    return Ok(None);
                }
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
