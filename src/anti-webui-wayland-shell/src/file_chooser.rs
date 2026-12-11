//! Choosing a file to open, or one to save to, in the desktop's own file chooser (see
//! "ファイルの選択" in `docs/design/37-wayland-shell.md`): `org.freedesktop.portal.FileChooser`'s
//! `OpenFile` and `SaveFile`, on `org.freedesktop.portal.Desktop` on the session bus. The portal
//! shows the chooser its configuration names (GTK's, KDE's) as a window of its own.
//!
//! Each call is one of the portal's requests. The method answers at once with the path of an
//! `org.freedesktop.portal.Request` object, and the choice comes later, as that object's
//! `Response` signal. The path is known before the call, from this connection's unique name and
//! the `handle_token` sent with it, so the `Response` is listened for before the call is made: a
//! portal that answers before its reply to the method is heard. A portal older than
//! xdg-desktop-portal 0.9 answers with a path of its own, which is listened for once it is known.
//!
//! The chooser has no parent window: the toolkit exports no handle of its windows through
//! `xdg_foreign`, so `parent_window` is "", and the compositor places the chooser as it places any
//! window. It is asked to be modal, which a chooser can only be towards a parent.
//!
//! What comes back is a local path, read from the `file://` URI the portal gives, by hand; a
//! cancel; or why there was no choice: no portal (`ServiceError::Unavailable`), a portal with no
//! file chooser (`Unsupported`), a chooser that ended otherwise, a URI that is not a local file's,
//! or a portal that went away before it answered (`Failed`). Nothing is read or written here:
//! what to do with the path is the caller's.
//!
//! Only the portal's own `Response` is the answer: the one sent by the connection that replied to
//! the method. Another program on the session bus could send one to the same path.

use crate::ServiceError;
use crate::dbus;
use anti_webui_core::task::Task;
use futures_lite::StreamExt;
use std::collections::HashMap;
use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use zbus::fdo::DBusProxy;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::{Connection, MatchRule, MessageStream};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const FILE_CHOOSER: &str = "org.freedesktop.portal.FileChooser";
const REQUEST: &str = "org.freedesktop.portal.Request";

/// Why there is no answer when the portal left the bus before it gave one: after its reply to the
/// method, or with the call still in hand, which the bus answers for it with `NoReply`.
const GONE: &str = "the file chooser's portal went away before it answered";

/// What a filter lets the chooser show: files whose names match a glob (`*.csv`), or files of a
/// MIME type (`text/csv`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pattern {
    Glob(String),
    Mime(String),
}

/// One of the chooser's filters, by the name its list shows: "CSV" with `*.csv`, say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filter {
    pub name: String,
    pub patterns: Vec<Pattern>,
}

impl Filter {
    pub fn new(name: impl Into<String>) -> Filter {
        Filter {
            name: name.into(),
            patterns: Vec::new(),
        }
    }

    /// Shows files whose names match `glob`.
    pub fn glob(mut self, glob: impl Into<String>) -> Filter {
        self.patterns.push(Pattern::Glob(glob.into()));
        self
    }

    /// Shows files of the MIME type `mime`.
    pub fn mime(mut self, mime: impl Into<String>) -> Filter {
        self.patterns.push(Pattern::Mime(mime.into()));
        self
    }

    /// As the portal takes it: `(sa(us))`, 0 for a glob and 1 for a MIME type.
    fn wire(&self) -> (String, Vec<(u32, String)>) {
        let patterns = self
            .patterns
            .iter()
            .map(|p| match p {
                Pattern::Glob(glob) => (0, glob.clone()),
                Pattern::Mime(mime) => (1, mime.clone()),
            })
            .collect();
        (self.name.clone(), patterns)
    }
}

/// A file to open (`OpenFile`): one, not a folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Open {
    pub title: String,
    pub filters: Vec<Filter>,
    /// The folder the chooser starts in. Without it the chooser picks one.
    pub current_folder: Option<PathBuf>,
    /// What the button that chooses says, in place of the chooser's own word.
    pub accept_label: Option<String>,
}

impl Open {
    pub fn new(title: impl Into<String>) -> Open {
        Open {
            title: title.into(),
            ..Open::default()
        }
    }

    pub fn filter(mut self, filter: Filter) -> Open {
        self.filters.push(filter);
        self
    }

    pub fn folder(mut self, folder: impl Into<PathBuf>) -> Open {
        self.current_folder = Some(folder.into());
        self
    }

    pub fn accept_label(mut self, label: impl Into<String>) -> Open {
        self.accept_label = Some(label.into());
        self
    }
}

/// A file to save to (`SaveFile`). The chooser asks before it gives a file that is there already;
/// what is then done with it is the caller's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Save {
    pub title: String,
    pub filters: Vec<Filter>,
    /// The name the chooser suggests.
    pub current_name: Option<String>,
    /// The folder the chooser starts in. Without it the chooser picks one.
    pub current_folder: Option<PathBuf>,
}

impl Save {
    pub fn new(title: impl Into<String>) -> Save {
        Save {
            title: title.into(),
            ..Save::default()
        }
    }

    pub fn filter(mut self, filter: Filter) -> Save {
        self.filters.push(filter);
        self
    }

    pub fn name(mut self, name: impl Into<String>) -> Save {
        self.current_name = Some(name.into());
        self
    }

    pub fn folder(mut self, folder: impl Into<PathBuf>) -> Save {
        self.current_folder = Some(folder.into());
        self
    }
}

/// What the chooser came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Chosen {
    /// A local file, its path as the chooser gave it.
    File(PathBuf),
    /// The chooser was closed without a choice.
    Cancelled,
}

/// Shows the desktop's chooser for a file to open. The task ends when it is closed.
pub fn open(options: Open) -> Task<Result<Chosen, ServiceError>> {
    on_the_session_bus(Asked::Open(options))
}

/// Shows the desktop's chooser for a file to save to. The task ends when it is closed.
pub fn save(options: Save) -> Task<Result<Chosen, ServiceError>> {
    on_the_session_bus(Asked::Save(options))
}

fn on_the_session_bus(asked: Asked) -> Task<Result<Chosen, ServiceError>> {
    dbus::run(async move {
        let conn = dbus::session().await?;
        ask(&conn, &asked).await
    })
}

/// What a chooser is asked for.
#[derive(Clone, Debug)]
enum Asked {
    Open(Open),
    Save(Save),
}

impl Asked {
    fn method(&self) -> &'static str {
        match self {
            Asked::Open(_) => "OpenFile",
            Asked::Save(_) => "SaveFile",
        }
    }

    fn title(&self) -> &str {
        match self {
            Asked::Open(o) => &o.title,
            Asked::Save(s) => &s.title,
        }
    }

    /// The method's `options`: what is given and nothing else, so that the chooser's own
    /// defaults stand for the rest.
    fn options(&self, token: &str) -> HashMap<&'static str, Value<'static>> {
        let (filters, folder) = match self {
            Asked::Open(o) => (&o.filters, &o.current_folder),
            Asked::Save(s) => (&s.filters, &s.current_folder),
        };
        let mut options = HashMap::new();
        options.insert("handle_token", Value::from(token.to_owned()));
        options.insert("modal", Value::from(true));
        if !filters.is_empty() {
            let wire: Vec<(String, Vec<(u32, String)>)> =
                filters.iter().map(Filter::wire).collect();
            options.insert("filters", Value::from(wire));
        }
        if let Some(folder) = folder {
            options.insert("current_folder", Value::from(nul_terminated(folder)));
        }
        match self {
            Asked::Open(o) => {
                if let Some(label) = &o.accept_label {
                    options.insert("accept_label", Value::from(label.clone()));
                }
            }
            Asked::Save(s) => {
                if let Some(name) = &s.current_name {
                    options.insert("current_name", Value::from(name.clone()));
                }
            }
        }
        options
    }
}

/// A folder as the portal takes one: its bytes, ending in a NUL.
fn nul_terminated(folder: &std::path::Path) -> Vec<u8> {
    let mut bytes = folder.as_os_str().as_bytes().to_vec();
    bytes.push(0);
    bytes
}

/// A `handle_token` no other request of this process has had: letters, digits and `_`, as the
/// last element of an object path must be.
fn token() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    format!("anti_webui_{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Where the portal puts a request's object: under the caller's unique name, without its `:` and
/// with `_` for each `.`, then the token.
fn request_path(unique_name: &str, token: &str) -> String {
    let sender = unique_name.trim_start_matches(':').replace('.', "_");
    format!("{PORTAL_PATH}/request/{sender}/{token}")
}

/// Shows a chooser through the portal on `conn` and waits for what it comes to.
async fn ask(conn: &Connection, asked: &Asked) -> Result<Chosen, ServiceError> {
    let token = token();
    let me = conn
        .unique_name()
        .ok_or_else(|| ServiceError::Failed("no name of its own on the bus".into()))?;
    let expected = request_path(me.as_str(), &token);
    // Before the call, or a fast answer is lost.
    let mut responses = responses_at(conn, &expected).await?;
    let reply = conn
        .call_method(
            Some(PORTAL),
            PORTAL_PATH,
            Some(FILE_CHOOSER),
            asked.method(),
            &("", asked.title(), asked.options(&token)),
        )
        .await
        .map_err(refused)?;
    let handle: OwnedObjectPath = reply.body().deserialize().map_err(dbus::failed)?;
    if handle.as_str() != expected {
        responses = responses_at(conn, handle.as_str()).await?;
    }
    let portal = reply.header().sender().map(|s| s.to_string());
    let response = futures_lite::future::or(from(&mut responses, portal.as_deref()), async {
        if let Some(portal) = &portal {
            gone(conn, portal).await;
        } else {
            futures_lite::future::pending::<()>().await;
        }
        None
    })
    .await;
    let Some(Ok(message)) = response else {
        return Err(ServiceError::Failed(GONE.into()));
    };
    let (code, results): (u32, HashMap<String, OwnedValue>) =
        message.body().deserialize().map_err(dbus::failed)?;
    answered(code, &results)
}

/// The `Response` signals of the request at `path`.
async fn responses_at(conn: &Connection, path: &str) -> Result<MessageStream, ServiceError> {
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(REQUEST)
        .and_then(|b| b.member("Response"))
        .and_then(|b| b.path(path))
        .map_err(dbus::failed)?
        .build();
    MessageStream::for_match_rule(rule, conn, Some(8))
        .await
        .map_err(dbus::failed)
}

/// The first `Response` the portal sent, named `portal` on the bus by its reply to the method. Any
/// other connection of the bus can send a `Response` to the request's path too, and what it says is
/// not the chooser's answer. With no name to go by, as on a bus of two, the first is taken.
async fn from(
    responses: &mut MessageStream,
    portal: Option<&str>,
) -> Option<zbus::Result<zbus::Message>> {
    while let Some(message) = responses.next().await {
        let its = match (&message, portal) {
            (Ok(m), Some(portal)) => m.header().sender().is_some_and(|s| s.as_str() == portal),
            _ => true,
        };
        if its {
            return Some(message);
        }
    }
    None
}

/// Ends once the connection named `owner` has left the bus; never while it is there.
async fn gone(conn: &Connection, owner: &str) {
    let Ok(bus) = DBusProxy::new(conn).await else {
        return futures_lite::future::pending().await;
    };
    let Ok(mut changes) = bus
        .receive_name_owner_changed_with_args(&[(0, owner)])
        .await
    else {
        return futures_lite::future::pending().await;
    };
    // Asked after listening, so that leaving in between is not missed.
    let there = match owner.try_into() {
        Ok(name) => bus.name_has_owner(name).await.unwrap_or(true),
        Err(_) => true,
    };
    if !there {
        return;
    }
    while let Some(change) = changes.next().await {
        if change.args().is_ok_and(|a| a.new_owner().is_none()) {
            return;
        }
    }
    futures_lite::future::pending().await
}

/// Why the portal refused the call: as the other services tell it; an interface or object the
/// portal does not have (no file chooser configured) as unsupported; and the bus's `NoReply`, for
/// a portal that left with the call in hand, as a portal that left after its reply ([`GONE`]).
fn refused(e: zbus::Error) -> ServiceError {
    if let zbus::Error::MethodError(name, _, _) = &e {
        match name.as_str() {
            "org.freedesktop.DBus.Error.UnknownInterface"
            | "org.freedesktop.DBus.Error.UnknownObject" => return ServiceError::Unsupported,
            "org.freedesktop.DBus.Error.NoReply" => return ServiceError::Failed(GONE.into()),
            _ => {}
        }
    }
    dbus::failed(e)
}

/// What a `Response` comes to: 0 a choice, the first of its `uris`; 1 a cancel; 2, the
/// interaction ended some other way, and anything else, an error.
fn answered(code: u32, results: &HashMap<String, OwnedValue>) -> Result<Chosen, ServiceError> {
    match code {
        0 => {
            let uris: Vec<String> = results
                .get("uris")
                .and_then(|v| v.try_clone().ok())
                .and_then(|v| Vec::<String>::try_from(v).ok())
                .unwrap_or_default();
            let first = uris
                .first()
                .ok_or_else(|| ServiceError::Failed("the file chooser chose no file".into()))?;
            local_path(first).map(Chosen::File)
        }
        1 => Ok(Chosen::Cancelled),
        2 => Err(ServiceError::Failed(
            "the file chooser ended without a choice".into(),
        )),
        n => Err(ServiceError::Failed(format!(
            "the file chooser answered {n}, which means nothing known"
        ))),
    }
}

/// The local path a `file://` URI names: its host empty or `localhost`, its path percent-decoded
/// byte by byte, as GLib's `g_filename_from_uri` reads it. A URI of another scheme or host, one
/// with a query or a fragment, a broken escape, or an escaped `/` or NUL, which no file's name can
/// hold, names no local file.
fn local_path(uri: &str) -> Result<PathBuf, ServiceError> {
    let not_local = || {
        ServiceError::Failed(format!(
            "the file chooser gave {uri}, which is not a local file"
        ))
    };
    let rest = uri.strip_prefix("file://").ok_or_else(not_local)?;
    let slash = rest.find('/').ok_or_else(not_local)?;
    let (host, path) = rest.split_at(slash);
    if !(host.is_empty() || host.eq_ignore_ascii_case("localhost")) || path.contains(['?', '#']) {
        return Err(not_local());
    }
    let raw = path.as_bytes();
    let mut bytes = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] != b'%' {
            bytes.push(raw[i]);
            i += 1;
            continue;
        }
        let hex = |at: usize| raw.get(at).and_then(|b| (*b as char).to_digit(16));
        let (Some(high), Some(low)) = (hex(i + 1), hex(i + 2)) else {
            return Err(not_local());
        };
        let byte = (high * 16 + low) as u8;
        if byte == b'/' || byte == 0 {
            return Err(not_local());
        }
        bytes.push(byte);
        i += 3;
    }
    Ok(PathBuf::from(OsString::from_vec(bytes)))
}

#[cfg(test)]
mod tests;
