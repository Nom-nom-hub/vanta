//! Loader-backed host for script-driven `fetch`/`XMLHttpRequest` requests.
//!
//! Every request goes through `vanta-network::Client` and the same
//! mixed-content, CSP `connect-src`, and CORS checks used for page
//! subresources. Scripts never receive raw socket or host access.

use std::cell::RefCell;
use std::rc::Rc;

use vanta_js::{FetchRequest, FetchResponse, NetworkHost, NetworkHostRef, Runtime};
use vanta_network::{Client, CookieContext, Method, Request, Url};
use vanta_security::{
    CorsCredentials, CorsMode, CspPolicyList, CspResource, MixedContentKind, check_cors_preflight,
    check_cors_response, check_mixed_content, is_cors_safelisted_request,
};

/// Host implementation installed on a page runtime.
pub(crate) struct LoaderNetworkHost {
    client: Client,
    document_url: Url,
    csp: CspPolicyList,
}

impl LoaderNetworkHost {
    fn new(document_url: Url, csp: CspPolicyList) -> Result<Self, String> {
        let client =
            Client::new().map_err(|error| format!("network client unavailable: {error}"))?;
        Ok(Self {
            client,
            document_url,
            csp,
        })
    }

    fn resolve(&self, reference: &str) -> Result<Url, String> {
        self.document_url
            .join(reference)
            .or_else(|_| Url::parse(reference))
            .map_err(|error| format!("invalid request URL '{reference}': {error}"))
    }

    fn screen(&self, target: &Url) -> Result<(), String> {
        check_mixed_content(&self.document_url, target, MixedContentKind::Active)
            .map_err(|violation| violation.to_string())?;
        self.csp
            .check_url(CspResource::Connect, target, &self.document_url, None)
            .map_err(|violation| violation.to_string())?;
        Ok(())
    }

    fn origin_header(&self) -> String {
        vanta_security::cors::format_origin(&self.document_url.origin())
    }

    fn preflight(
        &mut self,
        target: &Url,
        method: &str,
        header_names: &[String],
        credentials: CorsCredentials,
    ) -> Result<(), String> {
        let mut request = Request::new(Method::Options, &target.as_string())
            .map_err(|error| error.to_string())?
            .cookie_context(CookieContext::subresource(&self.document_url))
            .omit_cookies();
        request = request
            .header("Origin", self.origin_header())
            .map_err(|error| error.to_string())?
            .header("Access-Control-Request-Method", method.to_string())
            .map_err(|error| error.to_string())?;
        if !header_names.is_empty() {
            request = request
                .header("Access-Control-Request-Headers", header_names.join(", "))
                .map_err(|error| error.to_string())?;
        }
        let response = self
            .client
            .request(request)
            .map_err(|error| format!("CORS preflight failed: {error}"))?;
        if !(200..300).contains(&response.status) {
            return Err(format!(
                "CORS preflight returned HTTP status {}",
                response.status
            ));
        }
        check_cors_preflight(
            &self.document_url.origin(),
            target,
            method,
            header_names,
            credentials,
            &response.headers,
        )
        .map_err(|violation| violation.to_string())
    }
}

impl NetworkHost for LoaderNetworkHost {
    fn fetch(&mut self, request: FetchRequest) -> Result<FetchResponse, String> {
        let target = self.resolve(&request.url)?;
        self.screen(&target)?;
        let method = Method::from_bytes(request.method.as_bytes())
            .ok_or_else(|| format!("unsupported HTTP method '{}'", request.method))?;
        let cross_origin = self.document_url.origin() != target.origin();
        let credentials = if request.credentials {
            CorsCredentials::Include
        } else {
            CorsCredentials::Omit
        };
        let header_names: Vec<String> = request
            .headers
            .iter()
            .map(|(name, _)| name.clone())
            .collect();
        if cross_origin && !is_cors_safelisted_request(method.as_str(), &header_names) {
            self.preflight(&target, method.as_str(), &header_names, credentials)?;
        }
        let mut outgoing = Request::new(method, &target.as_string())
            .map_err(|error| error.to_string())?
            .cookie_context(CookieContext::subresource(&self.document_url));
        if !request.credentials {
            outgoing = outgoing.omit_cookies();
        }
        if cross_origin {
            outgoing = outgoing
                .header("Origin", self.origin_header())
                .map_err(|error| error.to_string())?;
        }
        for (name, value) in &request.headers {
            outgoing = outgoing
                .header(name.clone(), value.clone())
                .map_err(|error| error.to_string())?;
        }
        if let Some(body) = request.body {
            outgoing = outgoing.body(body);
        }
        let response = self
            .client
            .request(outgoing)
            .map_err(|error| error.to_string())?;
        self.screen(&response.final_url)?;
        if cross_origin {
            check_cors_response(
                &self.document_url.origin(),
                &response.final_url,
                CorsMode::Cors,
                credentials,
                &response.headers,
            )
            .map_err(|violation| violation.to_string())?;
        }
        let headers = response
            .headers
            .iter()
            .map(|header| (header.name.clone(), header.value.clone()))
            .collect();
        Ok(FetchResponse {
            url: response.final_url.as_string(),
            status: response.status,
            status_text: status_text(response.status).to_string(),
            headers,
            body: response.body,
        })
    }
}

fn status_text(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        304 => "Not Modified",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        410 => "Gone",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "",
    }
}

/// Installs a loader-backed network host on `runtime` when a client can be
/// created. The host is bound to the page URL and CSP for its whole lifetime.
pub(crate) fn install(runtime: &mut Runtime, document_url: &Url, csp: &CspPolicyList) {
    if let Ok(host) = LoaderNetworkHost::new(document_url.clone(), csp.clone()) {
        let host: NetworkHostRef = Rc::new(RefCell::new(host));
        runtime.install_network_host(host);
    }
}
