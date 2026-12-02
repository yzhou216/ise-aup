// SPDX-FileCopyrightText: 2026 Yiyu Zhou <yiyu@yiyuzhou.io>
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Accepts the acceptable use policy (AUP) of Cisco ISE hotspot portals, the
//! captive portals that ask only for a click on "Accept".

/// Prints a progress line, prefixed with the program name
macro_rules! note {
    ($($arg:tt)*) => {
        println!("ise-aup: {}", format_args!($($arg)*))
    };
}

mod html;
mod portal;
mod probe;
mod watch;

use anyhow::{Result, bail};
use clap::Parser;
use portal::Portal;
use probe::State;
use reqwest::blocking::{Client, ClientBuilder};
use std::{thread::sleep, time::Duration};

const UA: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0";

const VERIFY_ATTEMPTS: u32 = 10;
const VERIFY_INTERVAL: Duration = Duration::from_secs(2);

/// Accepts the AUP of Cisco ISE hotspot portals
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// Keep running, and accept again whenever this machine gains an address
    #[arg(long, conflicts_with = "portal_url")]
    watch: bool,

    /// Portal page to accept, for when detection fails
    portal_url: Option<String>,
}

/// Client with the settings that the probes and the portal share
fn client() -> ClientBuilder {
    Client::builder()
        // ISE refuses clients that do not look like a browser
        .user_agent(UA)
        // Whatever intercepts the connection answers with its own certificate
        .danger_accept_invalid_certs(true)
        .timeout(Duration::from_secs(10))
}

/// Indices `0..count`, each but the first after waiting `interval`
fn spaced(count: u32, interval: Duration) -> impl Iterator<Item = u32> {
    (0..count).inspect(move |&i| {
        if i > 0 {
            sleep(interval);
        }
    })
}

/// Accepts the portal at `portal_url`, or at the URL that detection finds,
/// and returns once this machine is online
fn connect(portal_url: Option<&str>) -> Result<()> {
    let prober = probe::prober()?;
    let portal_url = match portal_url {
        Some(url) => url.to_string(),
        None => match probe::detect(&prober)? {
            State::Online => {
                note!("already online, nothing to do");
                return Ok(());
            }
            State::Captive(url) => {
                note!("captive portal detected at {url}");
                url
            }
        },
    };

    let portal = Portal::open(&portal_url)?.accept_aup()?;
    if let Some(message) = portal.message() {
        note!("portal says: {message}");
    }
    portal.issue_coa()?;

    note!("verifying connectivity");
    let online = spaced(VERIFY_ATTEMPTS, VERIFY_INTERVAL)
        .any(|_| matches!(probe::detect(&prober), Ok(State::Online)));
    if !online {
        bail!("the AUP was submitted but this machine is still not online");
    }
    note!("connected");
    Ok(())
}

fn main() {
    let cli = Cli::parse();
    // Ring rather than AWS-LC, which needs CMake or a system AWS-LC to build.
    // Only a second install fails, and none comes before this one.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let result = if cli.watch {
        watch::run(|| connect(None))
    } else {
        connect(cli.portal_url.as_deref())
    };
    if let Err(e) = result {
        eprintln!("ise-aup: {e:#}");
        std::process::exit(1);
    }
}
