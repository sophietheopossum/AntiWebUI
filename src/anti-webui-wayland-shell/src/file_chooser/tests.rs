//! The chooser against a fake portal on a bus of the test's own: a `dbus-daemon` started by the
//! test in a directory of its own, with no service directory at all, so that nothing can ever be
//! started on it, and gone with the test. No test here reaches the session bus: each connects to
//! its own daemon's address and calls `ask` with that connection.

use super::*;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zbus::message::Header;

/// A `dbus-daemon` of the test's own, killed and its directory removed when this is dropped.
struct Bus {
    child: Child,
    dir: PathBuf,
    address: String,
}

impl Bus {
    fn start(name: &str) -> Bus {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "awfc-{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&dir).expect("a directory for the bus");
        let config = dir.join("bus.conf");
        // No <servicedir>, <standard_session_servicedirs/> or <includedir>: nothing is activated.
        std::fs::write(
            &config,
            format!(
                r#"<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-BUS Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:path={}</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
"#,
                dir.join("socket").display()
            ),
        )
        .expect("the bus's configuration");
        let mut child = Command::new("/usr/sbin/dbus-daemon")
            .arg("--nofork")
            .arg("--print-address")
            .arg(format!("--config-file={}", config.display()))
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon to start");
        let mut line = String::new();
        BufReader::new(child.stdout.take().expect("its output"))
            .read_line(&mut line)
            .expect("its address");
        Bus {
            child,
            dir,
            address: line.trim().to_owned(),
        }
    }

    /// A connection to it, which may own `name` and serve `portal` at the portal's path.
    fn connect(&self, name: Option<&str>, portal: Option<FakePortal>) -> Connection {
        zbus::block_on(async {
            let mut b = zbus::connection::Builder::address(self.address.as_str()).unwrap();
            if let Some(name) = name {
                b = b.name(name.to_owned()).unwrap();
            }
            if let Some(portal) = portal {
                b = b.serve_at(PORTAL_PATH, portal).unwrap();
            }
            b.build().await.unwrap()
        })
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// What the fake portal does with a call.
#[derive(Clone, Debug)]
enum Then {
    /// Answers `code` with `uris`, after its reply to the method, or before it.
    Answer {
        code: u32,
        uris: Vec<String>,
        before_reply: bool,
    },
    /// Answers nothing.
    Nothing,
    /// Does not even reply to the method: the call stays in its hand.
    Mute,
}

/// A call the fake portal was made.
#[derive(Debug)]
struct Call {
    method: &'static str,
    parent_window: String,
    title: String,
    options: HashMap<String, OwnedValue>,
    /// Where it put the request: the caller's unique name and the token, as the real portal does.
    request: String,
}

#[derive(Clone)]
struct FakePortal {
    then: Then,
    calls: Arc<Mutex<Vec<Call>>>,
    /// Another connection of the bus, which sends a `Response` of its own to each request before
    /// the portal has replied to the method.
    impostor: Option<Connection>,
}

impl FakePortal {
    async fn take(
        &self,
        method: &'static str,
        header: Header<'_>,
        conn: &Connection,
        parent_window: String,
        title: String,
        options: HashMap<String, OwnedValue>,
    ) -> OwnedObjectPath {
        let sender = header.sender().expect("a sender").to_string();
        let token = options
            .get("handle_token")
            .and_then(|v| String::try_from(v.try_clone().ok()?).ok())
            .unwrap_or_default();
        let request = request_path(&sender, &token);
        self.calls.lock().unwrap().push(Call {
            method,
            parent_window,
            title,
            options,
            request: request.clone(),
        });
        if matches!(self.then, Then::Mute) {
            return futures_lite::future::pending().await;
        }
        if let Some(impostor) = &self.impostor {
            let results = HashMap::from([("uris", Value::from(vec!["file:///tmp/forged.csv"]))]);
            impostor
                .emit_signal(
                    Some(sender.as_str()),
                    request.as_str(),
                    REQUEST,
                    "Response",
                    &(0u32, results),
                )
                .await
                .unwrap();
        }
        if let Then::Answer {
            code,
            uris,
            before_reply,
        } = self.then.clone()
        {
            let (sending, path) = (conn.clone(), request.clone());
            // To the caller alone, as xdg-desktop-portal sends it.
            let respond = async move {
                let results = HashMap::from([("uris", Value::from(uris))]);
                sending
                    .emit_signal(
                        Some(sender.as_str()),
                        path.as_str(),
                        REQUEST,
                        "Response",
                        &(code, results),
                    )
                    .await
                    .unwrap();
            };
            if before_reply {
                respond.await;
            } else {
                conn.executor().spawn(respond, "response").detach();
            }
        }
        OwnedObjectPath::try_from(request).unwrap()
    }
}

#[zbus::interface(name = "org.freedesktop.portal.FileChooser")]
impl FakePortal {
    async fn open_file(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &Connection,
        parent_window: String,
        title: String,
        options: HashMap<String, OwnedValue>,
    ) -> OwnedObjectPath {
        self.take("OpenFile", header, conn, parent_window, title, options)
            .await
    }

    async fn save_file(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &Connection,
        parent_window: String,
        title: String,
        options: HashMap<String, OwnedValue>,
    ) -> OwnedObjectPath {
        self.take("SaveFile", header, conn, parent_window, title, options)
            .await
    }
}

/// A bus with a fake portal on it that does `then` with each call, and a connection to it for the
/// chooser. The portal's connection is the third, to be dropped to make it leave.
fn with_portal(name: &str, then: Then) -> (Bus, Arc<Mutex<Vec<Call>>>, Connection, Connection) {
    let bus = Bus::start(name);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let portal = bus.connect(
        Some(PORTAL),
        Some(FakePortal {
            then,
            calls: calls.clone(),
            impostor: None,
        }),
    );
    let me = bus.connect(None, None);
    (bus, calls, me, portal)
}

fn answering(code: u32, uris: &[&str]) -> Then {
    Then::Answer {
        code,
        uris: uris.iter().map(|u| u.to_string()).collect(),
        before_reply: false,
    }
}

/// Asks through `conn` on the D-Bus thread, as `open` and `save` do, and waits for the answer on
/// this one, 5 s at most.
fn asked_on(conn: &Connection, asked: Asked) -> Result<Chosen, ServiceError> {
    answer_of(asking(conn, asked))
}

/// Asks through `conn` on the D-Bus thread, as `open` and `save` do.
fn asking(conn: &Connection, asked: Asked) -> Task<Result<Chosen, ServiceError>> {
    let conn = conn.clone();
    dbus::run(async move { ask(&conn, &asked).await })
}

/// What `task` comes to, waited for on this thread, 5 s at most.
fn answer_of(task: Task<Result<Chosen, ServiceError>>) -> Result<Chosen, ServiceError> {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        anti_webui_core::channel::pump();
        if let Some(answer) = task.get() {
            return answer;
        }
        assert!(Instant::now() < end, "no answer in 5 s");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Waits, 5 s at most, until `what` is so.
fn until(what: &str, done: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(Instant::now() < end, "{what}: not in 5 s");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn value(v: impl Into<Value<'static>>) -> OwnedValue {
    OwnedValue::try_from(v.into()).unwrap()
}

/// What the fake portal was sent, but the token, which is checked against the request's path.
fn sent(call: &Call) -> HashMap<String, OwnedValue> {
    let token = String::try_from(call.options["handle_token"].try_clone().unwrap()).unwrap();
    assert!(
        call.request.ends_with(&format!("/{token}")),
        "{}",
        call.request
    );
    assert!(
        token.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
        "{token}"
    );
    let mut options: HashMap<String, OwnedValue> = call
        .options
        .iter()
        .map(|(k, v)| (k.clone(), v.try_clone().unwrap()))
        .collect();
    options.remove("handle_token");
    options
}

/// A folder with a space and letters that are not ASCII in it.
const FOLDER: &str = "/home/someone/Bank statements/été";

#[test]
fn open_sends_its_options_exactly_and_answers_the_path_of_the_uri() {
    let (_bus, calls, me, _portal) = with_portal(
        "open",
        answering(
            0,
            &["file:///home/someone/Bank%20statements/%C3%A9t%C3%A9/march%2B.csv"],
        ),
    );
    let asked = Open::new("Choose a statement")
        .filter(Filter::new("CSV").glob("*.csv").mime("text/csv"))
        .filter(Filter::new("All files").glob("*"))
        .folder(FOLDER)
        .accept_label("Import");
    let answer = asked_on(&me, Asked::Open(asked));
    assert_eq!(
        answer,
        Ok(Chosen::File(PathBuf::from(
            "/home/someone/Bank statements/été/march+.csv"
        )))
    );
    let calls = calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    let call = &calls[0];
    assert_eq!(call.method, "OpenFile");
    assert_eq!(call.parent_window, "");
    assert_eq!(call.title, "Choose a statement");
    let mut folder = FOLDER.as_bytes().to_vec();
    folder.push(0);
    let filters: Vec<(String, Vec<(u32, String)>)> = vec![
        (
            "CSV".into(),
            vec![(0, "*.csv".into()), (1, "text/csv".into())],
        ),
        ("All files".into(), vec![(0, "*".into())]),
    ];
    assert_eq!(
        sent(call),
        HashMap::from([
            ("modal".to_owned(), value(true)),
            ("filters".to_owned(), value(filters)),
            ("current_folder".to_owned(), value(folder)),
            ("accept_label".to_owned(), value("Import")),
        ])
    );
    // Its request is under the caller's unique name, as the portal makes it.
    let unique = me
        .unique_name()
        .unwrap()
        .as_str()
        .trim_start_matches(':')
        .replace('.', "_");
    assert!(
        call.request.starts_with(&format!(
            "/org/freedesktop/portal/desktop/request/{unique}/"
        )),
        "{}",
        call.request
    );
}

#[test]
fn save_sends_its_options_exactly_and_answers_the_path_of_the_uri() {
    let (_bus, calls, me, _portal) = with_portal(
        "save",
        answering(
            0,
            &[
                "file://localhost/home/someone/Bank%20statements/%C3%A9t%C3%A9/minka-ledger-2026-12-11.db",
            ],
        ),
    );
    let asked = Save::new("Where to write the backup")
        .filter(Filter::new("SQLite book").glob("*.db"))
        .filter(Filter::new("All files").glob("*"))
        .name("minka-ledger-2026-12-11.db")
        .folder(FOLDER);
    let answer = asked_on(&me, Asked::Save(asked));
    assert_eq!(
        answer,
        Ok(Chosen::File(PathBuf::from(
            "/home/someone/Bank statements/été/minka-ledger-2026-12-11.db"
        )))
    );
    let calls = calls.lock().unwrap();
    let call = &calls[0];
    assert_eq!(call.method, "SaveFile");
    assert_eq!(call.parent_window, "");
    assert_eq!(call.title, "Where to write the backup");
    let mut folder = FOLDER.as_bytes().to_vec();
    folder.push(0);
    let filters: Vec<(String, Vec<(u32, String)>)> = vec![
        ("SQLite book".into(), vec![(0, "*.db".into())]),
        ("All files".into(), vec![(0, "*".into())]),
    ];
    assert_eq!(
        sent(call),
        HashMap::from([
            ("modal".to_owned(), value(true)),
            ("filters".to_owned(), value(filters)),
            ("current_folder".to_owned(), value(folder)),
            (
                "current_name".to_owned(),
                value("minka-ledger-2026-12-11.db")
            ),
        ])
    );
}

#[test]
fn what_is_not_given_is_not_sent() {
    let (_bus, calls, me, _portal) = with_portal("bare", answering(1, &[]));
    assert_eq!(
        asked_on(&me, Asked::Open(Open::new("Open"))),
        Ok(Chosen::Cancelled)
    );
    assert_eq!(
        asked_on(&me, Asked::Save(Save::new("Save"))),
        Ok(Chosen::Cancelled)
    );
    let calls = calls.lock().unwrap();
    for call in calls.iter() {
        assert_eq!(
            sent(call),
            HashMap::from([("modal".to_owned(), value(true))]),
            "{}",
            call.method
        );
    }
    // Two requests, two tokens.
    assert_ne!(calls[0].request, calls[1].request);
}

#[test]
fn a_cancel_answers_cancelled_for_both() {
    let (_bus, _calls, me, _portal) = with_portal("cancel", answering(1, &[]));
    assert_eq!(
        asked_on(&me, Asked::Open(Open::new("Open"))),
        Ok(Chosen::Cancelled)
    );
    assert_eq!(
        asked_on(&me, Asked::Save(Save::new("Save"))),
        Ok(Chosen::Cancelled)
    );
}

#[test]
fn an_interaction_that_ended_otherwise_is_an_error_for_both() {
    let (_bus, _calls, me, _portal) = with_portal("other", answering(2, &[]));
    let ended = Err(ServiceError::Failed(
        "the file chooser ended without a choice".into(),
    ));
    assert_eq!(asked_on(&me, Asked::Open(Open::new("Open"))), ended);
    assert_eq!(asked_on(&me, Asked::Save(Save::new("Save"))), ended);
}

#[test]
fn a_uri_that_is_no_local_file_is_an_error_for_both() {
    for (name, uri) in [
        ("web", "https://example.org/statement.csv"),
        ("host", "file://elsewhere/home/someone/statement.csv"),
    ] {
        let (_bus, _calls, me, _portal) = with_portal(name, answering(0, &[uri]));
        let refused = Err(ServiceError::Failed(format!(
            "the file chooser gave {uri}, which is not a local file"
        )));
        assert_eq!(asked_on(&me, Asked::Open(Open::new("Open"))), refused);
        assert_eq!(asked_on(&me, Asked::Save(Save::new("Save"))), refused);
    }
}

#[test]
fn a_response_sent_before_the_methods_own_reply_is_heard() {
    let (_bus, calls, me, _portal) = with_portal(
        "early",
        Then::Answer {
            code: 0,
            uris: vec!["file:///tmp/early.csv".into()],
            before_reply: true,
        },
    );
    assert_eq!(
        asked_on(&me, Asked::Open(Open::new("Open"))),
        Ok(Chosen::File("/tmp/early.csv".into()))
    );
    assert_eq!(
        asked_on(&me, Asked::Save(Save::new("Save"))),
        Ok(Chosen::File("/tmp/early.csv".into()))
    );
    assert_eq!(calls.lock().unwrap().len(), 2);
}

#[test]
fn with_no_portal_on_the_bus_the_chooser_is_unavailable() {
    let bus = Bus::start("none");
    let me = bus.connect(None, None);
    assert_eq!(
        asked_on(&me, Asked::Open(Open::new("Open"))),
        Err(ServiceError::Unavailable)
    );
    assert_eq!(
        asked_on(&me, Asked::Save(Save::new("Save"))),
        Err(ServiceError::Unavailable)
    );
}

/// Another of the portal's interfaces, with no file chooser beside it.
struct Settings;

#[zbus::interface(name = "org.freedesktop.portal.Settings")]
impl Settings {
    fn read_one(&self, _namespace: String, _key: String) -> u32 {
        0
    }
}

/// A file chooser with neither method.
struct Bare;

#[zbus::interface(name = "org.freedesktop.portal.FileChooser")]
impl Bare {
    #[zbus(property)]
    fn version(&self) -> u32 {
        4
    }
}

/// A connection that owns the portal's name and serves `iface` at `path`.
fn portal_serving<I: zbus::object_server::Interface>(
    bus: &Bus,
    path: &str,
    iface: I,
) -> Connection {
    zbus::block_on(async {
        zbus::connection::Builder::address(bus.address.as_str())
            .unwrap()
            .name(PORTAL)
            .unwrap()
            .serve_at(path, iface)
            .unwrap()
            .build()
            .await
            .unwrap()
    })
}

#[test]
fn a_portal_with_no_file_chooser_is_unsupported() {
    // Nothing at the portal's path (UnknownObject), no FileChooser there (UnknownInterface), and
    // a FileChooser with neither method (UnknownMethod).
    let bus = Bus::start("no-object");
    let _portal = portal_serving(&bus, "/elsewhere", Settings);
    let me = bus.connect(None, None);
    assert_eq!(
        asked_on(&me, Asked::Open(Open::new("Open"))),
        Err(ServiceError::Unsupported)
    );
    assert_eq!(
        asked_on(&me, Asked::Save(Save::new("Save"))),
        Err(ServiceError::Unsupported)
    );
    let bus = Bus::start("no-interface");
    let _portal = portal_serving(&bus, PORTAL_PATH, Settings);
    let me = bus.connect(None, None);
    assert_eq!(
        asked_on(&me, Asked::Open(Open::new("Open"))),
        Err(ServiceError::Unsupported)
    );
    assert_eq!(
        asked_on(&me, Asked::Save(Save::new("Save"))),
        Err(ServiceError::Unsupported)
    );
    let bus = Bus::start("no-method");
    let _portal = portal_serving(&bus, PORTAL_PATH, Bare);
    let me = bus.connect(None, None);
    assert_eq!(
        asked_on(&me, Asked::Open(Open::new("Open"))),
        Err(ServiceError::Unsupported)
    );
    assert_eq!(
        asked_on(&me, Asked::Save(Save::new("Save"))),
        Err(ServiceError::Unsupported)
    );
}

#[test]
fn a_response_from_another_connection_is_not_the_answer() {
    let bus = Bus::start("impostor");
    let impostor = bus.connect(None, None);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let _portal = bus.connect(
        Some(PORTAL),
        Some(FakePortal {
            then: answering(0, &["file:///home/someone/chosen.csv"]),
            calls: calls.clone(),
            impostor: Some(impostor),
        }),
    );
    let me = bus.connect(None, None);
    // The impostor's comes first, and is passed over for the portal's.
    assert_eq!(
        asked_on(&me, Asked::Open(Open::new("Open"))),
        Ok(Chosen::File("/home/someone/chosen.csv".into()))
    );
    assert_eq!(
        asked_on(&me, Asked::Save(Save::new("Save"))),
        Ok(Chosen::File("/home/someone/chosen.csv".into()))
    );
    assert_eq!(calls.lock().unwrap().len(), 2);
}

/// What a chooser comes to when its portal leaves the bus before it answers.
fn went_away() -> Result<Chosen, ServiceError> {
    Err(ServiceError::Failed(
        "the file chooser's portal went away before it answered".into(),
    ))
}

#[test]
fn a_portal_that_leaves_after_its_reply_and_before_it_answers_is_an_error() {
    let (_bus, _calls, me, portal) = with_portal("leaves", Then::Nothing);
    // Every message the chooser's connection is sent, heard from before it asks.
    let mut heard = MessageStream::from(&me);
    let task = asking(&me, Asked::Save(Save::new("Save")));
    // The portal leaves once its reply to the method has reached the chooser.
    let from = portal.unique_name().expect("the portal's name").to_string();
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        let next = futures_lite::future::block_on(futures_lite::future::poll_once(heard.next()));
        if let Some(Some(Ok(message))) = next
            && message.message_type() == zbus::message::Type::MethodReturn
            && message
                .header()
                .sender()
                .is_some_and(|s| s.as_str() == from)
        {
            break;
        }
        assert!(Instant::now() < end, "the portal's reply was not heard");
        std::thread::sleep(Duration::from_millis(1));
    }
    drop(heard);
    zbus::block_on(portal.close()).unwrap();
    assert_eq!(answer_of(task), went_away());
}

#[test]
fn a_portal_that_leaves_with_the_call_in_hand_is_the_same_error() {
    // The bus answers for it with NoReply, which is the same as leaving after the reply.
    let (_bus, calls, me, portal) = with_portal("mute", Then::Mute);
    let task = asking(&me, Asked::Open(Open::new("Open")));
    until("the portal is called", || !calls.lock().unwrap().is_empty());
    zbus::block_on(portal.close()).unwrap();
    assert_eq!(answer_of(task), went_away());
}

#[test]
fn a_choice_with_no_file_is_an_error() {
    assert_eq!(
        answered(0, &HashMap::new()),
        Err(ServiceError::Failed(
            "the file chooser chose no file".into()
        ))
    );
    assert_eq!(
        answered(3, &HashMap::new()),
        Err(ServiceError::Failed(
            "the file chooser answered 3, which means nothing known".into()
        ))
    );
}

#[test]
fn a_file_uri_is_read_byte_by_byte() {
    let path = |uri: &str| local_path(uri).map(|p| p.into_os_string().into_vec());
    assert_eq!(path("file:///tmp/a%20b.csv"), Ok(b"/tmp/a b.csv".to_vec()));
    // Two bytes of UTF-8, as letters that are not ASCII are written.
    assert_eq!(
        path("file:///tmp/%C3%A9t%C3%A9.db"),
        Ok("/tmp/été.db".as_bytes().to_vec())
    );
    // Letters left as they are, and lower case hex.
    assert_eq!(
        path("file:///tmp/été%e2%82%ac"),
        Ok("/tmp/été€".as_bytes().to_vec())
    );
    // A name that is not UTF-8 is still a name.
    assert_eq!(path("file:///tmp/%FF.db"), Ok(b"/tmp/\xff.db".to_vec()));
    assert_eq!(path("file://localhost/tmp/x"), Ok(b"/tmp/x".to_vec()));
    assert_eq!(path("file://LOCALHOST/tmp/x"), Ok(b"/tmp/x".to_vec()));
    assert_eq!(path("file:///"), Ok(b"/".to_vec()));
    for refused in [
        "/tmp/x",
        "file:/tmp/x",
        "http:///tmp/x",
        "file://server/tmp/x",
        "file://",
        "file:///tmp/a%2Fb",
        "file:///tmp/a%2fb",
        "file:///tmp/a%00b",
        "file:///tmp/a%zzb",
        "file:///tmp/a%2",
        "file:///tmp/a%",
        "file:///tmp/a?b",
        "file:///tmp/a#b",
    ] {
        assert!(local_path(refused).is_err(), "{refused}");
    }
}

#[test]
fn a_request_is_put_under_the_callers_name_without_its_colon_and_dots() {
    assert_eq!(
        request_path(":1.42", "anti_webui_7"),
        "/org/freedesktop/portal/desktop/request/1_42/anti_webui_7"
    );
    assert_ne!(token(), token());
    assert_eq!(nul_terminated(Path::new("/a b")), b"/a b\0".to_vec());
}
