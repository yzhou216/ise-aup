// SPDX-FileCopyrightText: 2026 Yiyu Zhou <yiyu@yiyuzhou.io>
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Scraping of the pages that an ISE portal serves.
//!
//! ISE renders its guest portals from Cisco's own templates, so the few values
//! this program needs sit in the same places on every deployment: named form
//! and input tags, the `page.init({...})` call of the page script, and its
//! `setPortalSessionId(...)` call.

use regex::Regex;
use std::sync::LazyLock;

/// Any URL under `/portal/`, where ISE serves every portal page, on any host
/// and port.  ISE redirects intercepted traffic to `/portal/gateway`.
static PORTAL_URL: LazyLock<Regex> =
    LazyLock::new(|| re(r#"https?://[^/\s"'<>\\]+/portal/[^\s"'<>\\]+"#));

static SESSION_ID: LazyLock<Regex> = LazyLock::new(|| re(r"setPortalSessionId\(\s*'([^']+)'\s*\)"));

static INSTRUCTION: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?s)cisco-ise-instruction-message[^>]*>(.*?)</p>"));

static MARKUP: LazyLock<Regex> = LazyLock::new(|| re("<[^>]*>"));

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid regex")
}

fn capture(pattern: &Regex, text: &str) -> Option<String> {
    pattern.captures(text).map(|c| c[1].to_string())
}

/// Undoes the one escape that ISE puts in its URLs
fn unescape(text: &str) -> String {
    text.replace("&amp;", "&")
}

/// `<kind>` tag carrying `name="<name>"`
fn tag<'a>(html: &'a str, kind: &str, name: &str) -> Option<&'a str> {
    re(&format!(
        r#"<{kind}\b[^>]*name="{}"[^>]*>"#,
        regex::escape(name)
    ))
    .find(html)
    .map(|m| m.as_str())
}

fn attr(tag: &str, name: &str) -> Option<String> {
    capture(&re(&format!(r#"\s{}="([^"]*)""#, regex::escape(name))), tag).map(|v| unescape(&v))
}

/// Value of the input named `name`
pub fn input(html: &str, name: &str) -> Option<String> {
    attr(tag(html, "input", name)?, "value")
}

/// Action of the form named `name`
pub fn form_action(html: &str, name: &str) -> Option<String> {
    attr(tag(html, "form", name)?, "action")
}

/// One `name: 'value'` entry of the `page.init({...})` call of the page
pub fn js_param(html: &str, name: &str) -> Option<String> {
    capture(
        &re(&format!(r"\b{}\s*:\s*'([^']*)'", regex::escape(name))),
        html,
    )
    .filter(|value| !value.is_empty())
}

/// Portal session that the page script registers, or that a form carries
pub fn session_id(html: &str) -> Option<String> {
    capture(&SESSION_ID, html).or_else(|| input(html, "portalSessionId"))
}

/// Headline that ISE prints on a page, such as the notice once accepted
pub fn instruction_message(html: &str) -> Option<String> {
    let block = capture(&INSTRUCTION, html)?;
    let text = MARKUP.replace_all(&block, " ");
    Some(text.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|t| !t.is_empty())
}

/// First ISE portal URL in `text`, which is either a `Location` header or a
/// page that redirects by a meta refresh or a script
pub fn portal_url(text: &str) -> Option<String> {
    PORTAL_URL.find(text).map(|m| unescape(m.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const AUP_PAGE: &str = r#"
        <form name="aupForm" id="aupForm" action="AupSubmit.action?from=AUP" method="post">
          <input type="hidden" name="token" value="TOKEN1"/>
          <input type="checkbox" name="aupAccepted" value="true"/>
        </form>
        <script>
          page.init({ doCoA: 'true', coaType: 'Reauth', coaUrl: '', coaDelay: '2' });
          portal.setPortalSessionId( 'SESSION1' );
        </script>
        <p class="cisco-ise-instruction-message">
          Welcome to <b>guest</b>
          access.
        </p>
    "#;

    #[test]
    fn reads_forms_and_inputs() {
        assert_eq!(
            form_action(AUP_PAGE, "aupForm").as_deref(),
            Some("AupSubmit.action?from=AUP")
        );
        assert_eq!(input(AUP_PAGE, "token").as_deref(), Some("TOKEN1"));
        assert_eq!(form_action(AUP_PAGE, "loginForm"), None);
    }

    #[test]
    fn reads_page_script() {
        assert_eq!(js_param(AUP_PAGE, "doCoA").as_deref(), Some("true"));
        assert_eq!(js_param(AUP_PAGE, "coaDelay").as_deref(), Some("2"));
        assert_eq!(js_param(AUP_PAGE, "coaUrl"), None);
        assert_eq!(session_id(AUP_PAGE).as_deref(), Some("SESSION1"));
    }

    #[test]
    fn falls_back_to_session_input() {
        let page = r#"<input type="hidden" name="portalSessionId" value="SESSION2">"#;
        assert_eq!(session_id(page).as_deref(), Some("SESSION2"));
    }

    #[test]
    fn flattens_instruction_message() {
        assert_eq!(
            instruction_message(AUP_PAGE).as_deref(),
            Some("Welcome to guest access.")
        );
    }

    #[test]
    fn finds_portal_urls() {
        let url = "https://ise.example.edu:8443/portal/gateway?sessionId=0A&portal=ff&action=cwa";
        assert_eq!(portal_url(url).as_deref(), Some(url));

        let refresh = format!(
            r#"<meta http-equiv="refresh" content="0; URL={}">"#,
            url.replace('&', "&amp;")
        );
        assert_eq!(portal_url(&refresh).as_deref(), Some(url));

        assert_eq!(portal_url("https://example.com/login?next=/"), None);
    }
}
