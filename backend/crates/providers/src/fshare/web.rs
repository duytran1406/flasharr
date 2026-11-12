//! The web site tier (`specs/fshare.md` rules 12-15 and 24, rows X7-X9): form
//! login, profile check and the download form. Used when the API refuses an
//! account or cannot give a link. It depends on page markup (the `csrf-token`
//! meta tag and form field names), so every failure says which step failed.
//!
//! Cookies are kept by hand per instance, never in a shared cookie store, and
//! never logged (bug B-SEC-07).

use flasharr_core::{domain::CoreError, ports::Secret};
use reqwest::{header, Response, StatusCode, Url};
use serde_json::Value;

use super::{
    client::FshareClient,
    errors::{self, PROVIDER},
    links::FshareLink,
};
use crate::common::http::transport_error;

/// A logged-in web session: the cookie header and the CSRF token. Secrets.
#[derive(Debug, Clone)]
pub struct WebSession {
    pub cookies: Secret,
    pub csrf: Secret,
}

impl FshareClient {
    /// Logs in through the web form, then confirms the session on the profile
    /// page. A login whose profile check fails is a failed login (bug B-FSH-10;
    /// legacy reported it as a success).
    pub async fn web_login(&self, email: &str, password: &Secret) -> Result<WebSession, CoreError> {
        let login_url = self.web_url("/site/login")?;
        let page = self.web_get(&login_url, "", "login page").await?;
        let first_cookies = set_cookies(&page);
        let html = page
            .text()
            .await
            .map_err(|error| transport_error(PROVIDER, "login page", &error))?;
        let csrf = csrf_token(&html).ok_or_else(|| errors::unexpected("the login page"))?;
        let form = [
            ("_csrf-app", csrf.as_str()),
            ("LoginForm[email]", email),
            ("LoginForm[password]", password.expose()),
            ("LoginForm[rememberMe]", "1"),
        ];
        let response = self
            .web
            .post(login_url.clone())
            .timeout(self.timeouts.web)
            .header(header::COOKIE, first_cookies.clone())
            .header(header::REFERER, login_url.as_str())
            .form(&form)
            .send()
            .await
            .map_err(|error| transport_error(PROVIDER, "web login", &error))?;
        let cookies = merge_cookies(&first_cookies, &set_cookies(&response));
        match response.status() {
            StatusCode::FOUND | StatusCode::MOVED_PERMANENTLY | StatusCode::SEE_OTHER => {}
            StatusCode::OK => {
                let body = response.text().await.unwrap_or_default();
                if body.contains("LoginForm[email]") || body.contains("form-signup") {
                    return Err(errors::login_refused(None));
                }
            }
            _ => return Err(errors::from_status("web login", &response)),
        }
        self.web_profile(&WebSession {
            cookies: Secret::new(cookies),
            csrf: Secret::new(csrf),
        })
        .await
    }

    /// Confirms a web session on `/account/profile` (X8) and returns it with
    /// refreshed cookies and CSRF token. A redirect means the session is gone.
    pub async fn web_profile(&self, session: &WebSession) -> Result<WebSession, CoreError> {
        let url = self.web_url("/account/profile")?;
        let response = self
            .web_get(&url, session.cookies.expose(), "profile check")
            .await?;
        let cookies = merge_cookies(session.cookies.expose(), &set_cookies(&response));
        match response.status() {
            StatusCode::OK => {
                let html = response.text().await.unwrap_or_default();
                let csrf = csrf_token(&html).unwrap_or_else(|| session.csrf.expose().to_owned());
                Ok(WebSession {
                    cookies: Secret::new(cookies),
                    csrf: Secret::new(csrf),
                })
            }
            status if status.is_redirection() => Err(CoreError::auth(format!(
                "{PROVIDER}: the web session was rejected"
            ))),
            _ => Err(errors::from_status("profile check", &response)),
        }
    }

    /// The direct link of a file through the web download form (X9).
    pub async fn web_download_link(
        &self,
        session: &WebSession,
        link: &FshareLink,
    ) -> Result<String, CoreError> {
        let page_url = link.page_url(&self.endpoints.web)?;
        let page = self
            .web_get(&page_url, session.cookies.expose(), "file page")
            .await?;
        if page.status() == StatusCode::NOT_FOUND {
            return Err(errors::file_gone());
        }
        let cookies = merge_cookies(session.cookies.expose(), &set_cookies(&page));
        let html = page.text().await.unwrap_or_default();
        let csrf = csrf_token(&html).unwrap_or_else(|| session.csrf.expose().to_owned());
        let mut form = vec![
            ("_csrf-app", csrf.as_str()),
            ("linkcode", link.code.as_str()),
            ("ushare", ""),
            ("withFcode5", "0"),
            ("password", ""),
        ];
        if let Some(des) = &link.des {
            form.push(("des", des.as_str()));
        }
        let response = self
            .web
            .post(self.web_url("/download/get")?)
            .timeout(self.timeouts.web_download)
            .header(header::COOKIE, cookies)
            .header(header::REFERER, page_url.as_str())
            .header(header::ORIGIN, origin(&self.endpoints.web))
            .header("X-Requested-With", "XMLHttpRequest")
            .form(&form)
            .send()
            .await
            .map_err(|error| transport_error(PROVIDER, "web download request", &error))?;
        link_from_response(response).await
    }

    async fn web_get(&self, url: &Url, cookies: &str, action: &str) -> Result<Response, CoreError> {
        let mut request = self.web.get(url.clone()).timeout(self.timeouts.web);
        if !cookies.is_empty() {
            request = request.header(header::COOKIE, cookies);
        }
        request
            .send()
            .await
            .map_err(|error| transport_error(PROVIDER, action, &error))
    }
}

/// The link from a 3xx `Location`, else from JSON `url`, `location`, `download`
/// or `link`, else from the first `https://download` link in the body.
async fn link_from_response(response: Response) -> Result<String, CoreError> {
    let status = response.status();
    if status.is_redirection() {
        if let Some(location) = response.headers().get(header::LOCATION) {
            return location
                .to_str()
                .map(str::to_owned)
                .map_err(|_| errors::unexpected("the web download request"));
        }
    }
    if status == StatusCode::NOT_FOUND {
        return Err(errors::file_gone());
    }
    if !status.is_success() {
        return Err(errors::from_status("web download request", &response));
    }
    let body = response.text().await.unwrap_or_default();
    if let Ok(data) = serde_json::from_str::<Value>(&body) {
        let found = ["url", "location", "download", "link"]
            .iter()
            .find_map(|key| data[*key].as_str().filter(|value| !value.is_empty()));
        if let Some(url) = found {
            return Ok(url.to_owned());
        }
    }
    html_download_link(&body).ok_or_else(|| errors::unexpected("the web download request"))
}

/// The first `https://download…` link in a page, up to the closing quote.
pub fn html_download_link(body: &str) -> Option<String> {
    let start = body.find("https://download")?;
    let rest = body.get(start..)?;
    let end = rest.find(['"', '\''])?;
    Some(rest.get(..end)?.to_owned())
}

/// The value of `<meta name="csrf-token" content="…">`.
pub fn csrf_token(html: &str) -> Option<String> {
    let marker = "name=\"csrf-token\" content=\"";
    let start = html.find(marker)? + marker.len();
    let rest = html.get(start..)?;
    let end = rest.find('"')?;
    Some(rest.get(..end)?.to_owned()).filter(|token| !token.is_empty())
}

/// `name=value` pairs of every `Set-Cookie` header, joined with `; `.
fn set_cookies(response: &Response) -> String {
    response
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .filter_map(|cookie| cookie.split(';').next())
        .map(str::trim)
        .filter(|pair| pair.contains('='))
        .collect::<Vec<_>>()
        .join("; ")
}

/// Merges cookie strings by name; the newer value wins. Sorted by name, so the
/// result is stable.
pub fn merge_cookies(existing: &str, newer: &str) -> String {
    let mut by_name = std::collections::BTreeMap::new();
    for pair in existing.split(';').chain(newer.split(';')) {
        let pair = pair.trim();
        if let Some((name, _)) = pair.split_once('=') {
            by_name.insert(name.trim().to_owned(), pair.to_owned());
        }
    }
    by_name.into_values().collect::<Vec<_>>().join("; ")
}

fn origin(url: &Url) -> String {
    url.origin().ascii_serialization()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csrf_tokens_and_links_are_found_in_markup() {
        let html = r#"<head><meta name="csrf-token" content="abc==">"#;
        assert_eq!(csrf_token(html).as_deref(), Some("abc=="));
        assert_eq!(csrf_token("<head></head>"), None);
        let page = r#"<a href="https://download023.fshare.vn/dl/x/file.mkv">go</a>"#;
        assert_eq!(
            html_download_link(page).as_deref(),
            Some("https://download023.fshare.vn/dl/x/file.mkv")
        );
        assert_eq!(html_download_link("nothing"), None);
    }

    #[test]
    fn cookies_merge_by_name_and_newest_wins() {
        let merged = merge_cookies("a=1; b=2", "b=3; c=4");
        assert_eq!(merged, "a=1; b=3; c=4");
        assert_eq!(merge_cookies("", "x=1"), "x=1");
    }
}
