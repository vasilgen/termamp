//! The settings every web request shares, and a plain GET.

use std::time::Duration;

use ureq::http::Response;
use ureq::tls::{RootCerts, TlsConfig};
use ureq::{Agent, Body};

/// A client for requests that finish: 5 seconds to connect, `timeout` in all. It says
/// who's asking ([`crate::USER_AGENT`]), as radio-browser and OpenStreetMap ask.
pub fn agent(timeout: Duration) -> Agent {
    Agent::config_builder()
        .user_agent(crate::USER_AGENT)
        .tls_config(tls())
        .timeout_connect(Some(Duration::from_secs(5)))
        .timeout_global(Some(timeout))
        .build()
        .new_agent()
}

/// Certificates are checked the way the OS does: some stations send an incomplete
/// chain that browsers accept but a built-in list of authorities rejects.
pub fn tls() -> TlsConfig {
    TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build()
}

/// GETs `url` with these query parameters (`?name=value&…`).
pub fn get(agent: &Agent, url: &str, params: &[(&str, String)]) -> Result<Response<Body>, ureq::Error> {
    agent.get(url).query_pairs(params.iter().map(|(name, value)| (*name, value.as_str()))).call()
}

/// The same, read as text.
pub fn get_text(agent: &Agent, url: &str, params: &[(&str, String)]) -> Result<String, ureq::Error> {
    let mut response = get(agent, url, params)?;
    response.body_mut().read_to_string()
}
