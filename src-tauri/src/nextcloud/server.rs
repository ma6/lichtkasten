//! What Lichtkasten asks a Nextcloud server (#117): signing in, finding a
//! file, its public link. Nothing is ever uploaded.

use std::time::Duration;

use percent_encoding::percent_decode_str;
use quick_xml::events::Event;
use reqwest::{Client, Method, RequestBuilder, Response, StatusCode, redirect};
use serde::Deserialize;
use serde_json::Value;
use tauri::Url;

use super::NextcloudError;

type Result<T> = std::result::Result<T, NextcloudError>;

/// Shares may be looked at, nothing else (Nextcloud's permission bits).
const READ: u64 = 1;
const UPDATE_CREATE_DELETE: u64 = 2 | 4 | 8;
const PUBLIC_LINK: u64 = 3;

/// A file or folder on the server; `path` starts with "/", is decoded and
/// relative to the user's files.
#[derive(Clone, Debug, PartialEq)]
pub struct Remote {
    pub path: String,
    pub folder: bool,
    pub size: Option<u64>,
}

pub struct Credentials {
    /// The name to sign in with.
    pub login: String,
    pub password: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Granted {
    pub login_name: String,
    pub app_password: String,
}

/// A sign-in under way: the page to open and where to ask for its result.
pub struct SignIn {
    pub page: Url,
    endpoint: Url,
    token: String,
}

/// "cloud.example.com/" or a full address as the server's address. Only
/// https: the app password must not cross the network in the clear.
pub fn address(typed: &str) -> Option<Url> {
    let typed = typed.trim().trim_end_matches('/');
    let full = if typed.contains("://") { typed.to_owned() } else { format!("https://{typed}") };
    let mut url = Url::parse(&full).ok()?;
    if url.scheme() != "https" || !url.has_host() || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    url.set_query(None);
    url.set_fragment(None);
    Some(url)
}

fn client() -> Client {
    // The updater leaves the choice to the app as well; an error only says
    // that one is installed already. `ring` as there: the other one would
    // need a C build of its own.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    Client::builder()
        // The name the app password gets in Nextcloud's security settings.
        .user_agent("Lichtkasten")
        .timeout(Duration::from_secs(20))
        // An answer from elsewhere is not the server that was meant.
        .redirect(redirect::Policy::custom(|attempt| {
            let from = attempt.previous().last().cloned();
            let same = from.is_some_and(|f| f.host_str() == attempt.url().host_str() && f.scheme() == attempt.url().scheme());
            if same && attempt.previous().len() < 5 { attempt.follow() } else { attempt.stop() }
        }))
        .build()
        .expect("an HTTP client without special options")
}

async fn send(request: RequestBuilder) -> Result<Response> {
    let response = request.send().await.map_err(|_| NextcloudError::Unreachable)?;
    match response.status() {
        StatusCode::UNAUTHORIZED => Err(NextcloudError::SignedOut),
        s if s.is_server_error() => Err(NextcloudError::Unreachable),
        _ => Ok(response),
    }
}

/// Starts Nextcloud's own sign-in in the browser (Login Flow v2).
pub async fn begin(server: &Url) -> Result<SignIn> {
    #[derive(Deserialize)]
    struct Poll {
        token: String,
        endpoint: Url,
    }
    #[derive(Deserialize)]
    struct Start {
        poll: Poll,
        login: Url,
    }
    let response = send(client().post(join(server, "index.php/login/v2"))).await?;
    if !response.status().is_success() {
        return Err(NextcloudError::NoNextcloud);
    }
    let start: Start = response.json().await.map_err(|_| NextcloudError::NoNextcloud)?;
    // The password arrives at the endpoint: only from the server asked.
    let same = |url: &Url| url.host_str() == server.host_str() && url.scheme() == server.scheme();
    if !same(&start.login) || !same(&start.poll.endpoint) {
        return Err(NextcloudError::NoNextcloud);
    }
    Ok(SignIn { page: start.login, endpoint: start.poll.endpoint, token: start.poll.token })
}

/// The result of the sign-in, or None while it is still open.
pub async fn poll(sign_in: &SignIn) -> Result<Option<Granted>> {
    let body = Url::parse_with_params("https://x/", [("token", &sign_in.token)]).ok().and_then(|u| u.query().map(str::to_owned));
    let response = send(
        client()
            .post(sign_in.endpoint.clone())
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(body.unwrap_or_default()),
    )
    .await?;
    if response.status() == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    response.json().await.map(Some).map_err(|_| NextcloudError::Unreachable)
}

fn join(server: &Url, path: &str) -> Url {
    let mut url = server.clone();
    if let Ok(mut segments) = url.path_segments_mut() {
        segments.pop_if_empty().extend(path.split('/').filter(|s| !s.is_empty()));
    }
    url
}

fn escaped(text: &str) -> String {
    quick_xml::escape::escape(text).into_owned()
}

/// A server with someone signed in.
pub struct Server {
    client: Client,
    base: Url,
    who: Credentials,
}

impl Server {
    pub fn new(base: Url, who: Credentials) -> Self {
        Self { client: client(), base, who }
    }

    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        self.client
            .request(method, join(&self.base, path))
            .basic_auth(&self.who.login, Some(&self.who.password))
            .header("OCS-APIRequest", "true")
            .header("Accept", "application/json")
    }

    async fn ocs(&self, request: RequestBuilder) -> Result<(StatusCode, Value)> {
        let response = send(request).await?;
        let status = response.status();
        let body: Value = response.json().await.map_err(|_| NextcloudError::Unreachable)?;
        Ok((status, body["ocs"]["data"].clone()))
    }

    /// The user's id, which names their files and can differ from the login.
    pub async fn user_id(&self) -> Result<String> {
        let (_, data) = self.ocs(self.request(Method::GET, "ocs/v2.php/cloud/user")).await?;
        data["id"].as_str().map(str::to_owned).ok_or(NextcloudError::Unreachable)
    }

    async fn dav(&self, method: &str, path: &str, user: &str, depth: &str, body: String) -> Result<Option<Vec<Remote>>> {
        let method = Method::from_bytes(method.as_bytes()).expect("a valid method name");
        let request = self.request(method, path).header("Depth", depth).header("Content-Type", "text/xml").body(body);
        let response = send(request).await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if response.status() != StatusCode::MULTI_STATUS {
            return Err(NextcloudError::Unreachable);
        }
        let text = response.text().await.map_err(|_| NextcloudError::Unreachable)?;
        parse_multistatus(&text, user).map(Some).ok_or(NextcloudError::Unreachable)
    }

    const PROPS: &str = "<d:prop><d:getcontentlength/><d:resourcetype/></d:prop>";

    /// The file or folder at `path`; None if there is none.
    pub async fn stat(&self, user: &str, path: &str) -> Result<Option<Remote>> {
        Ok(self.propfind(user, path, "0").await?.and_then(|list| list.into_iter().next()))
    }

    /// What is in the folder at `path`; None if there is none.
    pub async fn list(&self, user: &str, path: &str) -> Result<Option<Vec<Remote>>> {
        let own = path.trim_end_matches('/');
        Ok(self.propfind(user, path, "1").await?.map(|list| list.into_iter().filter(|r| r.path.trim_end_matches('/') != own).collect()))
    }

    async fn propfind(&self, user: &str, path: &str, depth: &str) -> Result<Option<Vec<Remote>>> {
        let body = format!(r#"<?xml version="1.0"?><d:propfind xmlns:d="DAV:">{}</d:propfind>"#, Self::PROPS);
        self.dav("PROPFIND", &format!("remote.php/dav/files/{user}/{path}"), user, depth, body).await
    }

    /// Everything called `name`, anywhere in the user's files.
    pub async fn search(&self, user: &str, name: &str) -> Result<Vec<Remote>> {
        // LIKE knows two wildcards; in a name they mean themselves.
        let name = name.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
        let body = format!(
            r#"<?xml version="1.0"?><d:searchrequest xmlns:d="DAV:"><d:basicsearch><d:select>{}</d:select><d:from><d:scope><d:href>/files/{}</d:href><d:depth>infinity</d:depth></d:scope></d:from><d:where><d:like><d:prop><d:displayname/></d:prop><d:literal>{}</d:literal></d:like></d:where><d:orderby/></d:basicsearch></d:searchrequest>"#,
            Self::PROPS,
            escaped(user),
            escaped(&name)
        );
        Ok(self.dav("SEARCH", "remote.php/dav", user, "0", body).await?.unwrap_or_default())
    }

    /// A public link to look at `path`: the one there is, else a new one.
    pub async fn link(&self, path: &str) -> Result<String> {
        const SHARES: &str = "ocs/v2.php/apps/files_sharing/api/v1/shares";
        let mut request = self.request(Method::GET, SHARES);
        request = request.query_pairs(&[("path", path)]);
        let (status, shares) = self.ocs(request).await?;
        if status.is_success() && let Some(url) = existing_link(&shares) {
            return Ok(url);
        }
        let body = serde_json::json!({ "path": path, "shareType": PUBLIC_LINK, "permissions": READ });
        let request = self.request(Method::POST, SHARES).header("Content-Type", "application/json").body(body.to_string());
        let (status, share) = self.ocs(request).await?;
        if status.is_success() {
            return share["url"].as_str().map(str::to_owned).ok_or(NextcloudError::Unreachable);
        }
        Err(self.why_not(status).await)
    }

    /// Why the server gave no link, from what it says it allows.
    async fn why_not(&self, status: StatusCode) -> NextcloudError {
        let sharing = match self.ocs(self.request(Method::GET, "ocs/v2.php/cloud/capabilities")).await {
            Ok((_, data)) => data["capabilities"]["files_sharing"].clone(),
            Err(error) => return error,
        };
        let public = &sharing["public"];
        if sharing["api_enabled"] == Value::Bool(false) || public["enabled"] != Value::Bool(true) {
            NextcloudError::NotAllowed
        } else if public["password"]["enforced"] == Value::Bool(true) {
            NextcloudError::PasswordRequired
        } else if status == StatusCode::NOT_FOUND {
            NextcloudError::NotSynced
        } else {
            NextcloudError::NotAllowed
        }
    }

    /// Ends the sign-in on the server: the app password stops working.
    pub async fn sign_out(&self) -> Result<()> {
        let response = send(self.request(Method::DELETE, "ocs/v2.php/core/apppassword")).await?;
        if response.status().is_success() { Ok(()) } else { Err(NextcloudError::Unreachable) }
    }
}

trait QueryPairs {
    fn query_pairs(self, pairs: &[(&str, &str)]) -> Self;
}

impl QueryPairs for RequestBuilder {
    /// reqwest's own `query` would need one more of its features.
    fn query_pairs(self, pairs: &[(&str, &str)]) -> Self {
        let (client, request) = self.build_split();
        match request {
            Ok(mut request) => {
                request.url_mut().query_pairs_mut().extend_pairs(pairs);
                RequestBuilder::from_parts(client, request)
            }
            Err(_) => unreachable!("the address was joined from a valid one"),
        }
    }
}

/// A public link that is there already and does no more than show: no
/// password, no uploading or changing.
fn existing_link(shares: &Value) -> Option<String> {
    shares
        .as_array()?
        .iter()
        .find(|s| {
            let permissions = s["permissions"].as_u64().unwrap_or(0);
            let open = |key: &str| s[key].is_null() || s[key] == "";
            s["share_type"].as_u64() == Some(PUBLIC_LINK)
                && permissions & READ != 0
                && permissions & UPDATE_CREATE_DELETE == 0
                && open("password")
                && open("share_with")
        })?["url"]
        .as_str()
        .map(str::to_owned)
}

/// The entries of a WebDAV answer below `/files/<user>`.
fn parse_multistatus(xml: &str, user: &str) -> Option<Vec<Remote>> {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut list = Vec::new();
    let mut entry = Remote { path: String::new(), folder: false, size: None };
    let mut text = String::new();
    loop {
        match reader.read_event().ok()? {
            Event::Start(e) => {
                text.clear();
                match e.local_name().as_ref() {
                    "response" => entry = Remote { path: String::new(), folder: false, size: None },
                    "collection" => entry.folder = true,
                    _ => {}
                }
            }
            Event::Empty(e) if e.local_name().as_ref() == "collection" => entry.folder = true,
            Event::Text(e) => text.push_str(&e),
            Event::GeneralRef(e) => {
                let name: &str = &e;
                text.push_str(&quick_xml::escape::unescape(&format!("&{name};")).ok()?);
            }
            Event::End(e) => match e.local_name().as_ref() {
                "href" => {
                    let path = percent_decode_str(text.trim()).decode_utf8().ok()?.into_owned();
                    let root = format!("/files/{user}/");
                    entry.path = path.find(&root).map(|i| path[i + root.len() - 1..].trim_end_matches('/').to_owned())?;
                }
                "getcontentlength" => entry.size = text.trim().parse().ok(),
                "response" => list.push(entry.clone()),
                _ => {}
            },
            Event::Eof => return Some(list),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nextcloud::tests::{fake_server, Answer};
    use tauri::async_runtime::block_on;

    fn server(base: Url) -> Server {
        Server::new(base, Credentials { login: "anna".into(), password: "secret".into() })
    }

    fn ocs(status: u16, data: &str) -> Answer {
        Answer::new(status, &format!(r#"{{"ocs":{{"meta":{{}},"data":{data}}}}}"#))
    }

    #[test]
    fn takes_only_https_addresses() {
        assert_eq!(address(" cloud.example.com/ ").unwrap().as_str(), "https://cloud.example.com/");
        assert_eq!(address("https://example.com/nextcloud/").unwrap().as_str(), "https://example.com/nextcloud");
        for bad in ["http://cloud.example.com", "", "ftp://x.y", "https://anna:pw@example.com"] {
            assert!(address(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn joins_and_encodes_paths() {
        let base = address("example.com/cloud").unwrap();
        assert_eq!(join(&base, "files/a b/ü#?.jpg").as_str(), "https://example.com/cloud/files/a%20b/%C3%BC%23%3F.jpg");
    }

    #[test]
    fn reads_a_webdav_answer() {
        let xml = r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:"><d:response><d:href>/cloud/remote.php/dav/files/anna/Fotos/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop></d:propstat></d:response><d:response><d:href>/cloud/remote.php/dav/files/anna/Fotos/A%20&amp;%20B.jpg</d:href><d:propstat><d:prop><d:getcontentlength>42</d:getcontentlength><d:resourcetype/></d:prop></d:propstat></d:response></d:multistatus>"#;
        assert_eq!(
            parse_multistatus(xml, "anna").unwrap(),
            [
                Remote { path: "/Fotos".into(), folder: true, size: None },
                Remote { path: "/Fotos/A & B.jpg".into(), folder: false, size: Some(42) },
            ]
        );
        assert!(parse_multistatus(xml, "ben").is_none(), "someone else's files");
    }

    #[test]
    fn reuses_a_plain_link_and_creates_none() {
        let (base, asked) = fake_server(vec![ocs(
            200,
            r#"[{"share_type":0,"permissions":1,"url":"no"},{"share_type":3,"permissions":31,"url":"upload"},{"share_type":3,"permissions":1,"password":"x","url":"locked"},{"share_type":3,"permissions":17,"password":null,"share_with":null,"url":"https://c/s/abc"}]"#,
        )]);
        assert_eq!(block_on(server(base).link("/a b.jpg")).unwrap(), "https://c/s/abc");
        let asked = asked.join().unwrap();
        assert_eq!(asked.len(), 1);
        assert!(asked[0].starts_with("GET /ocs/v2.php/apps/files_sharing/api/v1/shares?path=%2Fa+b.jpg "), "{}", asked[0]);
    }

    #[test]
    fn creates_a_link_that_only_shows() {
        let (base, asked) = fake_server(vec![ocs(200, "[]"), ocs(200, r#"{"url":"https://c/s/new"}"#)]);
        assert_eq!(block_on(server(base).link("/a.jpg")).unwrap(), "https://c/s/new");
        let asked = asked.join().unwrap();
        assert!(asked[1].starts_with("POST ") && asked[1].contains(r#""permissions":1"#) && asked[1].contains(r#""shareType":3"#));
    }

    #[test]
    fn says_why_there_is_no_link() {
        let allows = |public: &str| ocs(200, &format!(r#"{{"capabilities":{{"files_sharing":{{"api_enabled":true,"public":{public}}}}}}}"#));
        for (status, public, error) in [
            (403, r#"{"enabled":false}"#, NextcloudError::NotAllowed),
            (403, r#"{"enabled":true,"password":{"enforced":true}}"#, NextcloudError::PasswordRequired),
            (404, r#"{"enabled":true}"#, NextcloudError::NotSynced),
            (403, r#"{"enabled":true}"#, NextcloudError::NotAllowed),
        ] {
            let (base, _asked) = fake_server(vec![ocs(200, "[]"), ocs(status, "[]"), allows(public)]);
            assert_eq!(block_on(server(base).link("/a.jpg")), Err(error));
        }
        let (base, _asked) = fake_server(vec![ocs(401, "[]")]);
        assert_eq!(block_on(server(base).link("/a.jpg")), Err(NextcloudError::SignedOut));
    }

    #[test]
    fn signs_in_only_with_the_server_asked() {
        let (base, _asked) = fake_server(vec![Answer::new(
            200,
            r#"{"poll":{"token":"t","endpoint":"https://evil.example/poll"},"login":"https://evil.example/login"}"#,
        )]);
        assert_eq!(block_on(begin(&base)).err(), Some(NextcloudError::NoNextcloud));
    }

    #[test]
    fn waits_until_the_sign_in_is_granted() {
        let (base, asked) = fake_server(vec![
            Answer::new(404, "[]"),
            Answer::new(200, r#"{"server":"x","loginName":"anna","appPassword":"pw"}"#),
        ]);
        let sign_in = SignIn { page: base.clone(), endpoint: join(&base, "poll"), token: "a+b".into() };
        assert!(block_on(poll(&sign_in)).unwrap().is_none());
        let granted = block_on(poll(&sign_in)).unwrap().unwrap();
        assert_eq!((granted.login_name.as_str(), granted.app_password.as_str()), ("anna", "pw"));
        assert!(asked.join().unwrap()[0].ends_with("token=a%2Bb"));
    }
}
