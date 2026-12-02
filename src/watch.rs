// SPDX-FileCopyrightText: 2026 Yiyu Zhou <yiyu@yiyuzhou.io>
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Watch mode, which runs the acceptance whenever this machine gains an
//! address, as it does on joining a network or after a new MAC address.

use crate::spaced;
use anyhow::{Context, Result};
use std::{net::IpAddr, thread::sleep, time::Duration};

/// Wait after a new address, so that routes and DNS servers come up with it
const SETTLE: Duration = Duration::from_secs(2);

/// Tries per new address, since a network can take a while to answer
const ATTEMPTS: u32 = 3;
const RETRY_INTERVAL: Duration = Duration::from_secs(5);

/// Whether an address can reach a portal, which those of the loopback and
/// link-local ranges cannot
fn is_routable(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => !v4.is_loopback() && !v4.is_link_local(),
        IpAddr::V6(v6) => !v6.is_loopback() && !v6.is_unicast_link_local(),
    }
}

/// Runs `connect` at start and on every new routable address, until killed.
/// Failures are logged rather than returned, so that the next network gets
/// its turn.
pub fn run(connect: impl Fn() -> Result<()>) -> Result<()> {
    let mut watch = netwatcher::watch_interfaces_blocking()
        .context("failed to watch the network interfaces")?;
    std::iter::repeat_with(|| watch.changed())
        .filter(|update| {
            update.is_initial || update.addrs_added().any(|(_, addr)| is_routable(addr.ip))
        })
        .for_each(|_| {
            sleep(SETTLE);
            spaced(ATTEMPTS, RETRY_INTERVAL).any(|_| {
                connect()
                    .inspect_err(|e| eprintln!("ise-aup: {e:#}"))
                    .is_ok()
            });
        });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_local_addresses() {
        let routable = ["10.1.2.3", "2001:db8::1"];
        let local = ["127.0.0.1", "169.254.1.1", "::1", "fe80::1"];
        assert!(routable.iter().all(|ip| is_routable(ip.parse().unwrap())));
        assert!(!local.iter().any(|ip| is_routable(ip.parse().unwrap())));
    }
}
