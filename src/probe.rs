// SPDX-FileCopyrightText: 2026 Yiyu Zhou <yiyu@yiyuzhou.io>
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Connectivity checks, which tell an open path to the internet from one that
//! an ISE portal intercepts.

use crate::{client, html};
use anyhow::{Context, Result, bail};
use reqwest::{
    StatusCode,
    blocking::{Client, Response},
    header::LOCATION,
    redirect,
};
use std::ops::ControlFlow;

pub enum State {
    Online,
    /// Behind the portal, whose page is at this URL
    Captive(String),
}

enum Expect {
    /// Bare 204, the only proof of an unintercepted path to the internet
    NoContent,
    /// Body text of the real site, so that an intercepted 200 cannot pass
    Body(&'static str),
}

struct Probe {
    url: &'static str,
    expect: Expect,
}

const PROBES: [Probe; 3] = [
    Probe {
        url: "http://connectivitycheck.gstatic.com/generate_204",
        expect: Expect::NoContent,
    },
    Probe {
        url: "http://detectportal.firefox.com/success.txt",
        expect: Expect::Body("success"),
    },
    Probe {
        url: "http://captive.apple.com/hotspot-detect.html",
        expect: Expect::Body("Success"),
    },
];

impl Probe {
    /// State that this probe shows, or why it shows none
    fn check(&self, client: &Client) -> Result<State, String> {
        let resp = client
            .get(self.url)
            .send()
            .map_err(|e| format!("{}: {e}", self.url))?;
        let status = resp.status();
        let location = location(&resp);
        if let Some(portal) = location.as_deref().and_then(html::portal_url) {
            return Ok(State::Captive(portal));
        }

        // Some interceptions answer 200 with a meta refresh or a script
        let body = resp.text().unwrap_or_default();
        html::portal_url(&body)
            .map(State::Captive)
            .or_else(|| self.is_online(status, &body).then_some(State::Online))
            .ok_or_else(|| match location {
                Some(loc) => format!("{}: HTTP {status} -> {loc}", self.url),
                None => format!("{}: HTTP {status}", self.url),
            })
    }

    fn is_online(&self, status: StatusCode, body: &str) -> bool {
        match self.expect {
            Expect::NoContent => status == StatusCode::NO_CONTENT,
            Expect::Body(text) => status.is_success() && body.contains(text),
        }
    }
}

fn location(resp: &Response) -> Option<String> {
    resp.headers()
        .get(LOCATION)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
}

/// Client for the probes, which sees redirects rather than following them
pub fn prober() -> Result<Client> {
    client()
        .redirect(redirect::Policy::none())
        .build()
        .context("failed to build the probe client")
}

/// Tries each probe until one shows a state.  A probe that cannot be reached
/// shows none, never "online", since behind the portal even DNS can fail.
pub fn detect(client: &Client) -> Result<State> {
    let outcome =
        PROBES
            .iter()
            .try_fold(Vec::new(), |mut notes, probe| match probe.check(client) {
                Ok(state) => ControlFlow::Break(state),
                Err(note) => {
                    notes.push(note);
                    ControlFlow::Continue(notes)
                }
            });
    match outcome {
        ControlFlow::Break(state) => Ok(state),
        ControlFlow::Continue(notes) => bail!(
            "could not tell whether this machine is online or behind a portal:\n  {}\n\
             If the portal page is open in a browser, pass its URL: ise-aup <portal-url>",
            notes.join("\n  ")
        ),
    }
}
