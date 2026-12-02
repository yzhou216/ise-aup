// SPDX-FileCopyrightText: 2026 Yiyu Zhou <yiyu@yiyuzhou.io>
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Session with an ISE hotspot portal, from its first page through the
//! acceptance of its AUP to the change of authorization that opens the
//! network.

use crate::{client, html, spaced};
use anyhow::{Context, Result, anyhow, bail};
use reqwest::{
    Url,
    blocking::{Client, Response},
    cookie::{CookieStore, Jar},
};
use std::{sync::Arc, time::Duration};

/// ISE answers its ajax endpoints with `{"status": .., "messages": [..]}`
const STATUS_OK: &str = r#""status":"success""#;
const STATUS_ERR: &str = r#""status":"error""#;

const COA_POLLS: u32 = 10;
const COA_POLL_INTERVAL: Duration = Duration::from_secs(2);

fn json_has(body: &str, needle: &str) -> bool {
    let compact: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    compact.contains(needle)
}

/// One page of the portal, with the session state it carries
struct Page {
    /// URL of the page, against which its relative form actions resolve
    url: Url,
    html: String,
    token: String,
    session_id: String,
}

impl Page {
    /// Reads a response into the page it shows.  ISE rotates the token through
    /// a `token` response header as well as the form fields, and the header
    /// wins.  Each value the page lacks carries over from the page before it.
    fn read(resp: Response, jar: &Jar, previous: Option<&Page>) -> Result<Self> {
        let url = resp.url().clone();
        let header_token = resp
            .headers()
            .get("token")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let html = resp.text().context("the portal sent an unreadable page")?;

        let token = header_token
            .or_else(|| html::input(&html, "token"))
            .filter(|t| !t.is_empty())
            .or_else(|| previous.map(|p| p.token.clone()))
            .unwrap_or_default();
        let session_id = html::session_id(&html)
            .or_else(|| cookie(jar, &url, "portalSessionId"))
            .or_else(|| previous.map(|p| p.session_id.clone()))
            .unwrap_or_default();
        Ok(Self {
            url,
            html,
            token,
            session_id,
        })
    }
}

fn cookie(jar: &Jar, url: &Url, name: &str) -> Option<String> {
    jar.cookies(url)?
        .to_str()
        .ok()?
        .split("; ")
        .find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='))
        .map(str::to_string)
}

pub struct Portal {
    client: Client,
    jar: Arc<Jar>,
    page: Page,
}

impl Portal {
    pub fn open(url: &str) -> Result<Self> {
        let jar = Arc::new(Jar::default());
        let client = client()
            .cookie_provider(Arc::clone(&jar))
            .timeout(Duration::from_secs(20)) // A CoA can take a while to answer
            .build()
            .context("failed to build the portal client")?;
        let resp = client
            .get(url)
            .send()
            .with_context(|| format!("could not reach the portal at {url}"))?;
        let page = Page::read(resp, &jar, None)?;
        Ok(Self { client, jar, page })
    }

    fn post(&self, action: &str, fields: &[(&str, &str)]) -> Result<Response> {
        let url = self
            .page
            .url
            .join(action)
            .with_context(|| format!("bad portal action {action}"))?;
        let session = [
            ("token", self.page.token.as_str()),
            ("portalSessionId", self.page.session_id.as_str()),
        ];
        let form: Vec<_> = session.iter().chain(fields).collect();
        self.client
            .post(url)
            .form(&form)
            .send()
            .with_context(|| format!("POST {action} failed"))
    }

    /// Portal on the page that submitting `action` leads to
    fn navigate(self, action: &str, fields: &[(&str, &str)]) -> Result<Self> {
        let resp = self.post(action, fields)?;
        let page = Page::read(resp, &self.jar, Some(&self.page))?;
        Ok(Self { page, ..self })
    }

    fn ajax(&self, action: &str, fields: &[(&str, &str)]) -> Result<String> {
        self.post(action, fields)?
            .text()
            .with_context(|| format!("{action} sent an unreadable response"))
    }

    /// Portal on the page after the AUP, or on the same page if it has none
    pub fn accept_aup(self) -> Result<Self> {
        match html::form_action(&self.page.html, "aupForm") {
            None => {
                note!("no AUP form on this page, it may already be accepted");
                Ok(self)
            }
            Some(_) if self.page.token.is_empty() => bail!("unexpected portal page (no token)"),
            Some(action) => {
                note!("accepting the AUP");
                self.navigate(&action, &[("aupAccepted", "true")])
            }
        }
    }

    pub fn message(&self) -> Option<String> {
        html::instruction_message(&self.page.html)
    }

    /// Asks for the change of authorization (CoA) that has the controller
    /// re-authorize this MAC once the AUP is accepted.  Which endpoints to
    /// call, and whether to call them at all, come from the page itself.
    pub fn issue_coa(&self) -> Result<()> {
        let html = &self.page.html;
        if html::js_param(html, "doCoA").as_deref() != Some("true") {
            return Ok(());
        }
        let param =
            |name, fallback: &str| html::js_param(html, name).unwrap_or_else(|| fallback.into());
        let coa_url = param("coaUrl", "DoCoA.action");
        let poll_url = param("coaPollingUrl", "CheckCoAStatus.action");
        let coa_type = param("coaType", "Reauth");

        note!("requesting authorization (CoA {coa_type})");
        let body = self.ajax(
            &coa_url,
            &[
                ("delayToCoA", &param("coaDelay", "0")),
                ("coaType", &coa_type),
                ("coaSource", "GUEST"),
                ("coaReason", "Guest authenticated for network access"),
                ("waitForCoA", "true"),
            ],
        )?;
        if json_has(&body, STATUS_ERR) {
            bail!(
                "the portal refused the authorization request: {}",
                body.trim()
            );
        }

        spaced(COA_POLLS, COA_POLL_INTERVAL)
            .find_map(|_| {
                let body = self.ajax(&poll_url, &[]).unwrap_or_default();
                if json_has(&body, STATUS_OK) && json_has(&body, r#""complete""#) {
                    Some(Ok(()))
                } else if json_has(&body, STATUS_ERR) {
                    Some(Err(anyhow!("authorization failed: {}", body.trim())))
                } else {
                    None
                }
            })
            .unwrap_or_else(|| {
                note!("authorization did not confirm, checking connectivity anyway");
                Ok(())
            })
    }
}
