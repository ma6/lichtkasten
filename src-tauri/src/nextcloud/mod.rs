//! "Copy Share Link" (#117) for photos and folders that a Nextcloud client
//! keeps in sync. The client on the Mac talks only to its own Finder
//! extension, so the link comes from the server itself: the user signs in
//! once per synced folder in the browser, the app password goes to the
//! keychain, the address and the name to `state.json`.
//!
//! The link must never be for another file than the one meant. Where the
//! synced folder sits on the server is worked out once by comparing what is
//! in it, and a photo must have the same size there.

mod server;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Url};
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_store::StoreExt;

use server::{Credentials, Remote, Server};

const STORE: &str = "state.json";
const KEY: &str = "nextcloudAccounts";
/// How long a sign-in in the browser may take; the server gives up later.
const SIGN_IN_FOR: Duration = Duration::from_secs(15 * 60);
const ASK_EVERY: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NextcloudError {
    /// Not in a synced folder, or gone.
    NotFound,
    /// The address is no https address.
    BadAddress,
    /// There is a server, but no Nextcloud.
    NoNextcloud,
    Unreachable,
    /// Nobody is signed in for this folder, or the app password was revoked.
    SignedOut,
    /// The server does not have the file yet, or another version of it.
    NotSynced,
    /// Public links are switched off.
    NotAllowed,
    /// The server wants a password for every public link.
    PasswordRequired,
    Cancelled,
    /// The keychain or the clipboard refused.
    Other,
}

/// Someone signed in for one synced folder.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    /// The synced folder on the Mac.
    pub root: String,
    pub server: String,
    pub login: String,
    /// Names the user's files on the server.
    pub user: String,
    /// Where `root` is on the server: "" for all files, else "/Fotos".
    pub prefix: String,
}

// --- The synced folder ------------------------------------------------------

/// The folder in sync that `path` is in: one macOS keeps for the client
/// under CloudStorage, or one with the client's database in it.
fn root_of(path: &Path, cloud_storage: Option<&Path>) -> Option<PathBuf> {
    if let Some(cloud) = cloud_storage
        && let Ok(rest) = path.strip_prefix(cloud)
    {
        let first = rest.components().next()?.as_os_str().to_str()?;
        return first.to_lowercase().starts_with("nextcloud").then(|| cloud.join(first));
    }
    path.ancestors()
        .filter(|dir| dir.parent().is_some())
        .find(|dir| {
            std::fs::read_dir(dir).is_ok_and(|mut entries| {
                entries.any(|e| e.is_ok_and(|e| e.file_name().to_str().is_some_and(is_sync_database)))
            })
        })
        .map(Path::to_path_buf)
}

/// `.sync_0123456789ab.db`, or `._sync_….db` from older clients.
fn is_sync_database(name: &str) -> bool {
    (name.starts_with(".sync_") || name.starts_with("._sync_")) && name.ends_with(".db")
}

fn cloud_storage() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| Path::new(&home).join("Library/CloudStorage"))
}

/// "Nextcloud-cloud.example.com-Anna" says which server it is; "" if not.
fn guessed_server(root: &Path) -> String {
    let name = root.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    name.split('-')
        .skip(1)
        .scan(String::new(), |host, part| {
            // A host may have hyphens: up to the first part that ends it.
            if !host.is_empty() {
                host.push('-');
            }
            host.push_str(part);
            Some(host.clone())
        })
        .find(|host| {
            let end = host.rsplit('.').next().unwrap_or_default();
            host.contains('.') && !host.contains(' ') && end.len() >= 2 && end.chars().all(|c| c.is_ascii_alphabetic())
        })
        .unwrap_or_default()
}

/// Names as the server writes them (composed): "ü" is one character there.
fn composed(name: &str) -> String {
    #[cfg(target_os = "macos")]
    {
        objc2_foundation::NSString::from_str(name).precomposedStringWithCanonicalMapping().to_string()
    }
    #[cfg(not(target_os = "macos"))]
    {
        name.to_owned()
    }
}

/// `path` below `root` as the server writes it: "/Fotos/a.jpg", "" for the root.
fn relative(path: &Path, root: &Path) -> Option<String> {
    let rest = path.strip_prefix(root).ok()?;
    let mut out = String::new();
    for part in rest.components() {
        out.push('/');
        out.push_str(&composed(part.as_os_str().to_str()?));
    }
    Some(out)
}

// --- Where it is on the server -----------------------------------------------

/// Names in the synced folder with whether each is a folder, without what
/// is hidden and so perhaps not in sync.
fn names_in(root: &Path) -> Vec<(String, bool)> {
    let Ok(entries) = std::fs::read_dir(root) else { return Vec::new() };
    entries
        .filter_map(|e| {
            let e = e.ok()?;
            let name = composed(e.file_name().to_str()?);
            (!name.starts_with('.')).then(|| (name, e.path().is_dir()))
        })
        .take(500)
        .collect()
}

/// How much of `local` is in `remote`, from 0 to 1.
fn likeness(local: &[(String, bool)], remote: &[Remote]) -> f64 {
    if local.is_empty() {
        return 0.0;
    }
    let there: std::collections::HashSet<(&str, bool)> =
        remote.iter().map(|r| (r.path.rsplit('/').next().unwrap_or_default(), r.folder)).collect();
    local.iter().filter(|(name, folder)| there.contains(&(name.as_str(), *folder))).count() as f64 / local.len() as f64
}

/// The folder on the server that `root` is in sync with. Any subfolder can
/// be; the one that holds what `root` holds is it, if only one does.
async fn find_prefix(server: &Server, user: &str, root: &Path) -> Result<String, NextcloudError> {
    let dir = root.to_path_buf();
    let local = crate::blocking(move || names_in(&dir)).await;
    let Some((probe, _)) = local.iter().find(|(_, folder)| *folder).or(local.first()) else {
        return Err(NextcloudError::NotSynced);
    };
    let mut candidates = vec![String::new()];
    for found in server.search(user, probe).await? {
        let parent = found.path.rsplit_once('/').map(|(p, _)| p.to_owned()).unwrap_or_default();
        if !candidates.contains(&parent) {
            candidates.push(parent);
        }
    }
    let mut scores = Vec::new();
    // A common name may be found in many places; the shortest paths first.
    candidates.sort_by_key(String::len);
    for prefix in candidates.into_iter().take(12) {
        if let Some(list) = server.list(user, &prefix).await? {
            scores.push((likeness(&local, &list), prefix));
        }
    }
    best(scores).ok_or(NextcloudError::NotSynced)
}

/// The one clearly alike: at least half, and no other just as much.
fn best(mut scores: Vec<(f64, String)>) -> Option<String> {
    scores.sort_by(|a, b| b.0.total_cmp(&a.0));
    match scores.as_slice() {
        [(first, _), (second, _), ..] if first == second => None,
        [(first, prefix), ..] if *first >= 0.5 => Some(prefix.clone()),
        _ => None,
    }
}

/// The path on the server, if what is there is what is here.
async fn checked(server: &Server, account: &Account, path: &Path) -> Result<(String, bool), NextcloudError> {
    let here = std::fs::metadata(path).map_err(|_| NextcloudError::NotFound)?;
    let rel = relative(path, Path::new(&account.root)).ok_or(NextcloudError::NotFound)?;
    let remote = format!("{}{rel}", account.prefix);
    let there = server.stat(&account.user, &remote).await?.ok_or(NextcloudError::NotSynced)?;
    if there.folder != here.is_dir() || (!there.folder && there.size != Some(here.len())) {
        return Err(NextcloudError::NotSynced);
    }
    // The root of all files cannot be shared.
    if remote.is_empty() {
        return Err(NextcloudError::NotAllowed);
    }
    Ok((remote, there.folder))
}

// --- Accounts and the keychain -------------------------------------------------

fn load(app: &AppHandle) -> Vec<Account> {
    app.store(STORE)
        .ok()
        .and_then(|store| store.get(KEY))
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default()
}

fn save(app: &AppHandle, accounts: &[Account]) {
    if let Ok(store) = app.store(STORE) {
        store.set(KEY, serde_json::json!(accounts));
        let _ = store.save();
    }
}

fn service(app: &AppHandle) -> String {
    format!("{}.nextcloud", app.config().identifier)
}

#[cfg(target_os = "macos")]
mod keychain {
    use security_framework::passwords::{delete_generic_password, get_generic_password, set_generic_password};

    pub fn get(service: &str, root: &str) -> Option<String> {
        String::from_utf8(get_generic_password(service, root).ok()?).ok()
    }

    pub fn set(service: &str, root: &str, password: &str) -> bool {
        set_generic_password(service, root, password.as_bytes()).is_ok()
    }

    pub fn delete(service: &str, root: &str) {
        let _ = delete_generic_password(service, root);
    }
}

#[cfg(not(target_os = "macos"))]
mod keychain {
    pub fn get(_service: &str, _root: &str) -> Option<String> {
        None
    }

    pub fn set(_service: &str, _root: &str, _password: &str) -> bool {
        false
    }

    pub fn delete(_service: &str, _root: &str) {}
}

/// The server with the account's app password from the keychain.
async fn signed_in(app: &AppHandle, account: &Account) -> Result<Server, NextcloudError> {
    let (service, root) = (service(app), account.root.clone());
    let password = crate::blocking(move || keychain::get(&service, &root)).await.ok_or(NextcloudError::SignedOut)?;
    let base = Url::parse(&account.server).map_err(|_| NextcloudError::SignedOut)?;
    Ok(Server::new(base, Credentials { login: account.login.clone(), password }))
}

// --- Commands -------------------------------------------------------------------

async fn root_for(path: &str) -> Option<PathBuf> {
    let path = PathBuf::from(path);
    crate::blocking(move || root_of(&path, cloud_storage().as_deref())).await
}

/// Whether "Copy Share Link" is offered for a photo or folder.
#[tauri::command]
pub async fn nextcloud_covers(path: String) -> bool {
    // Not for the synced folder itself: mostly it is all files, which
    // Nextcloud cannot share.
    cfg!(target_os = "macos") && root_for(&path).await.is_some_and(|root| root != Path::new(&path))
}

/// The address to start the sign-in with, as far as the folder tells.
#[tauri::command]
pub async fn nextcloud_guess(app: AppHandle, path: String) -> String {
    let Some(root) = root_for(&path).await else { return String::new() };
    let known = load(&app).into_iter().find(|a| Path::new(&a.root) == root).map(|a| a.server);
    known.unwrap_or_else(|| guessed_server(&root))
}

/// Counts sign-ins: a new one or a cancel ends the one before.
static SIGN_IN: AtomicU64 = AtomicU64::new(0);

#[tauri::command]
pub fn nextcloud_cancel() {
    SIGN_IN.fetch_add(1, Ordering::SeqCst);
}

/// Signs in for the synced folder `path` is in: opens the server's own page
/// in the browser and waits until access is granted there.
#[tauri::command]
pub async fn nextcloud_connect(app: AppHandle, path: String, server: String) -> Result<(), NextcloudError> {
    let mine = SIGN_IN.fetch_add(1, Ordering::SeqCst) + 1;
    let root = root_for(&path).await.ok_or(NextcloudError::NotFound)?;
    let base = server::address(&server).ok_or(NextcloudError::BadAddress)?;
    let sign_in = server::begin(&base).await?;
    app.opener().open_url(sign_in.page.as_str(), None::<&str>).map_err(|_| NextcloudError::Other)?;

    let started = Instant::now();
    let granted = loop {
        tokio::time::sleep(ASK_EVERY).await;
        if SIGN_IN.load(Ordering::SeqCst) != mine || started.elapsed() > SIGN_IN_FOR {
            return Err(NextcloudError::Cancelled);
        }
        match server::poll(&sign_in).await {
            Ok(Some(granted)) => break granted,
            // One lost answer, as when the Mac slept, does not end it.
            Ok(None) | Err(NextcloudError::Unreachable) => {}
            Err(error) => return Err(error),
        }
    };

    let who = Credentials { login: granted.login_name.clone(), password: granted.app_password.clone() };
    let server = Server::new(base.clone(), who);
    let account = async {
        let user = server.user_id().await?;
        // macOS keeps all files of the account under CloudStorage.
        let all = cloud_storage().is_some_and(|c| root.starts_with(c));
        let prefix = if all { String::new() } else { find_prefix(&server, &user, &root).await? };
        let root = root.to_string_lossy().into_owned();
        Ok(Account { root, server: base.to_string(), login: granted.login_name, user, prefix })
    }
    .await;
    let account = match account {
        Ok(account) if SIGN_IN.load(Ordering::SeqCst) == mine => account,
        other => {
            // Nothing is kept, so no app password stays behind either.
            let _ = server.sign_out().await;
            return Err(other.err().unwrap_or(NextcloudError::Cancelled));
        }
    };
    let (service, root) = (service(&app), account.root.clone());
    if !crate::blocking(move || keychain::set(&service, &root, &granted.app_password)).await {
        let _ = server.sign_out().await;
        return Err(NextcloudError::Other);
    }
    let mut accounts = load(&app);
    accounts.retain(|a| a.root != account.root);
    accounts.push(account);
    save(&app, &accounts);
    Ok(())
}

/// Puts the public link of a photo or folder on the clipboard. Returns
/// whether it is a folder.
#[tauri::command]
pub async fn nextcloud_link(app: AppHandle, path: String) -> Result<bool, NextcloudError> {
    let root = root_for(&path).await.ok_or(NextcloudError::NotFound)?;
    let account = load(&app).into_iter().find(|a| Path::new(&a.root) == root).ok_or(NextcloudError::SignedOut)?;
    let server = signed_in(&app, &account).await?;
    let (remote, folder) = checked(&server, &account, Path::new(&path)).await?;
    let link = server.link(&remote).await?;
    crate::handover::copy_link(&app, link).await.map_err(|_| NextcloudError::Other)?;
    Ok(folder)
}

/// Who is signed in, for Settings › Privacy.
#[tauri::command]
pub fn nextcloud_accounts(app: AppHandle) -> Vec<Account> {
    load(&app)
}

/// Forgets a sign-in. Returns whether the server took the app password
/// back; if not, it stays valid until it is deleted there.
#[tauri::command]
pub async fn nextcloud_disconnect(app: AppHandle, root: String) -> bool {
    let mut accounts = load(&app);
    let Some(at) = accounts.iter().position(|a| a.root == root) else { return true };
    let account = accounts.remove(at);
    let revoked = match signed_in(&app, &account).await {
        // Signed out there already is as good.
        Ok(server) => matches!(server.sign_out().await, Ok(()) | Err(NextcloudError::SignedOut)),
        Err(_) => false,
    };
    let service = service(&app);
    crate::blocking(move || keychain::delete(&service, &root)).await;
    save(&app, &accounts);
    revoked
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread::JoinHandle;

    use tauri::async_runtime::block_on;

    use super::*;

    pub struct Answer {
        status: u16,
        body: String,
    }

    impl Answer {
        pub fn new(status: u16, body: &str) -> Self {
            Self { status, body: body.to_owned() }
        }
    }

    /// Gives these answers, one per request; the handle returns the requests.
    pub fn fake_server(answers: Vec<Answer>) -> (Url, JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
        let handle = std::thread::spawn(move || {
            let mut asked = Vec::new();
            for answer in answers {
                let (mut stream, _) = listener.accept().unwrap();
                stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut request = Vec::new();
                let mut buffer = [0; 4096];
                loop {
                    let n = stream.read(&mut buffer).unwrap();
                    request.extend_from_slice(&buffer[..n]);
                    let text = String::from_utf8_lossy(&request).into_owned();
                    if let Some((head, body)) = text.split_once("\r\n\r\n") {
                        let length = head
                            .lines()
                            .find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap()))
                            .unwrap_or(0);
                        if body.len() >= length {
                            asked.push(text);
                            break;
                        }
                    }
                    assert!(n > 0, "the request ended early");
                }
                write!(
                    stream,
                    "HTTP/1.1 {} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    answer.status,
                    answer.body.len(),
                    answer.body
                )
                .unwrap();
            }
            asked
        });
        (url, handle)
    }

    fn dav(entries: &[(&str, Option<u64>)]) -> Answer {
        let list: String = entries
            .iter()
            .map(|(path, size)| {
                let kind = match size {
                    Some(n) => format!("<d:getcontentlength>{n}</d:getcontentlength><d:resourcetype/>"),
                    None => "<d:resourcetype><d:collection/></d:resourcetype>".into(),
                };
                format!("<d:response><d:href>/remote.php/dav/files/anna{path}</d:href><d:propstat><d:prop>{kind}</d:prop></d:propstat></d:response>")
            })
            .collect();
        Answer::new(207, &format!(r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:">{list}</d:multistatus>"#))
    }

    fn anna(url: Url) -> Server {
        Server::new(url, Credentials { login: "anna".into(), password: "secret".into() })
    }

    #[test]
    fn finds_the_synced_folder() {
        let dir = tempfile::tempdir().unwrap();
        let cloud = dir.path().join("CloudStorage");
        let own = cloud.join("Nextcloud-cloud.example.com-Anna");
        assert_eq!(root_of(&own.join("Fotos/a.jpg"), Some(&cloud)), Some(own));
        assert_eq!(root_of(&cloud.join("OneDrive-Personal/a.jpg"), Some(&cloud)), None);

        let sync = dir.path().join("Nextcloud");
        std::fs::create_dir_all(sync.join("Fotos/2026")).unwrap();
        assert_eq!(root_of(&sync.join("Fotos/2026"), Some(&cloud)), None);
        std::fs::write(sync.join(".sync_f41e8b1efefe.db"), b"").unwrap();
        assert_eq!(root_of(&sync.join("Fotos/2026/a.jpg"), Some(&cloud)), Some(sync));
    }

    #[test]
    fn guesses_the_server_from_the_folder() {
        let guess = |name: &str| guessed_server(Path::new(name));
        assert_eq!(guess("Nextcloud-cloud.example.com-Anna"), "cloud.example.com");
        assert_eq!(guess("Nextcloud-my-cloud.example.com-Anna (22.12.26 08:09)"), "my-cloud.example.com");
        assert_eq!(guess("Nextcloud"), "");
        assert_eq!(guess("Nextcloud-Anna"), "");
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn writes_names_as_the_server_does() {
        assert_eq!(relative(Path::new("/n/Fru\u{308}hling/a.jpg"), Path::new("/n")).unwrap(), "/Fr\u{fc}hling/a.jpg");
        assert_eq!(relative(Path::new("/n"), Path::new("/n")).unwrap(), "");
    }

    #[test]
    fn takes_only_a_clear_match() {
        let s = |list: &[(f64, &str)]| best(list.iter().map(|(n, p)| (*n, p.to_string())).collect());
        assert_eq!(s(&[(0.1, ""), (1.0, "/Fotos")]).as_deref(), Some("/Fotos"));
        assert_eq!(s(&[(1.0, ""), (1.0, "/Archiv")]), None, "two alike");
        assert_eq!(s(&[(0.4, "")]), None, "too little");
        assert_eq!(s(&[]), None);
    }

    #[test]
    fn finds_where_the_folder_is_on_the_server() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("2026")).unwrap();
        std::fs::write(dir.path().join("a.jpg"), b"x").unwrap();
        let (url, _asked) = fake_server(vec![
            dav(&[("/Fotos/2026", None), ("/Akten/2026", None)]),
            dav(&[("/", None), ("/Fotos", None), ("/Akten", None)]),
            dav(&[("/Fotos", None), ("/Fotos/2026", None), ("/Fotos/a.jpg", Some(1))]),
            dav(&[("/Akten", None), ("/Akten/2026", None), ("/Akten/b.pdf", Some(3))]),
        ]);
        // Paths of the same length are looked at in the order found.
        let found = block_on(find_prefix(&anna(url), "anna", dir.path()));
        assert_eq!(found.as_deref(), Ok("/Fotos"));
    }

    #[test]
    fn links_only_what_is_the_same_there() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("a.jpg");
        std::fs::write(&photo, b"four").unwrap();
        let account = Account {
            root: dir.path().to_string_lossy().into_owned(),
            server: String::new(),
            login: "anna".into(),
            user: "anna".into(),
            prefix: "/Fotos".into(),
        };
        for (answer, expected) in [
            (dav(&[("/Fotos/a.jpg", Some(4))]), Ok(("/Fotos/a.jpg".to_owned(), false))),
            (dav(&[("/Fotos/a.jpg", Some(5))]), Err(NextcloudError::NotSynced)),
            (dav(&[("/Fotos/a.jpg", None)]), Err(NextcloudError::NotSynced)),
            (Answer::new(404, ""), Err(NextcloudError::NotSynced)),
        ] {
            let (url, _asked) = fake_server(vec![answer]);
            assert_eq!(block_on(checked(&anna(url), &account, &photo)), expected);
        }
    }
}
