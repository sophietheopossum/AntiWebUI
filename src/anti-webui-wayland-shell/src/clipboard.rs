//! The clipboard of the whole desktop, whoever owns it, and what was on it before
//! (`wlr_data_control`); and a way to put things on it that reads nothing.

use crate::conn::{State as Conn, link};
use anti_webui_core::shared::{SharedSignal, shared_signal};
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::sync::{Arc, Mutex, OnceLock};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, event_created_child};
use wayland_protocols_wlr::data_control::v1::client::{
    zwlr_data_control_device_v1 as device, zwlr_data_control_manager_v1 as manager,
    zwlr_data_control_offer_v1 as offer, zwlr_data_control_source_v1 as source,
};

/// Text, in the order of preference.
const TEXT: [&str; 5] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    "TEXT",
    "STRING",
];
/// What password managers put next to what shouldn't be kept.
const SECRET: &str = "x-kde-passwordManagerHint";

/// The clipboard. Cheap to copy; reading tracks, on any thread.
#[derive(Clone, Copy, Debug)]
pub struct Clipboard(Option<&'static Link>);

#[derive(Debug)]
struct Link {
    device: device::ZwlrDataControlDeviceV1,
    shared: Arc<Shared>,
}

#[derive(Debug)]
pub(crate) struct Shared {
    text: SharedSignal<Option<String>>,
    primary: SharedSignal<Option<String>>,
    history: SharedSignal<Vec<String>>,
    limit: Mutex<usize>,
}

impl Shared {
    fn took(&self, primary: bool, text: String, keep: bool) {
        if primary {
            self.primary.set(Some(text));
            return;
        }
        if keep && !text.trim().is_empty() {
            let limit = self.limit.lock().map(|l| *l).unwrap_or(50);
            self.history.update(|h| {
                h.retain(|t| *t != text);
                h.insert(0, text.clone());
                h.truncate(limit);
            });
        }
        self.text.set(Some(text));
    }
}

static MANAGER: OnceLock<Option<manager::ZwlrDataControlManagerV1>> = OnceLock::new();

/// The data control manager, bound the first time, for the watcher and the writer alike.
fn manager() -> Option<&'static manager::ZwlrDataControlManagerV1> {
    MANAGER.get_or_init(|| link()?.bind(2, ())).as_ref()
}

static LINK: OnceLock<Option<Link>> = OnceLock::new();

/// The clipboard. It starts watching the first time.
pub fn clipboard() -> Clipboard {
    Clipboard(
        LINK.get_or_init(|| {
            let link = link()?;
            let seat = link.seat.as_ref()?;
            let shared = Arc::new(Shared {
                text: shared_signal(None),
                primary: shared_signal(None),
                history: shared_signal(Vec::new()),
                limit: Mutex::new(50),
            });
            let device = manager()?.get_data_device(seat, &link.qh, shared.clone());
            link.sync();
            Some(Link { device, shared })
        })
        .as_ref(),
    )
}

impl Clipboard {
    pub fn available(&self) -> bool {
        self.0.is_some()
    }

    /// The text on the clipboard, if it has some.
    pub fn text(&self) -> Option<String> {
        self.0.and_then(|l| l.shared.text.get())
    }

    /// The text selected last, which a middle click pastes.
    pub fn primary(&self) -> Option<String> {
        self.0.and_then(|l| l.shared.primary.get())
    }

    /// What was copied since this started watching, the latest first, each once. What a password
    /// manager marks as secret is left out.
    pub fn history(&self) -> Vec<String> {
        self.0.map(|l| l.shared.history.get()).unwrap_or_default()
    }

    pub fn clear_history(&self) {
        if let Some(l) = self.0 {
            l.shared.history.set(Vec::new());
        }
    }

    /// How much of it is kept; 50 at first.
    pub fn set_history_limit(&self, limit: usize) {
        if let Some(l) = self.0 {
            if let Ok(mut n) = l.shared.limit.lock() {
                *n = limit;
            }
            l.shared.history.update(|h| h.truncate(limit));
        }
    }

    /// Puts text on the clipboard, for every program.
    pub fn set_text(&self, text: impl Into<String>) {
        if let Some(l) = self.0 {
            put(&l.device, &TEXT, text.into().into_bytes());
        }
    }
}

/// Puts things on the clipboard and reads nothing from it, not even what is on it: for a program
/// that only copies, like a screenshot tool, which has no business seeing what else is copied.
/// Cheap to copy, on any thread.
#[derive(Clone, Copy, Debug)]
pub struct ClipboardWriter(Option<&'static device::ZwlrDataControlDeviceV1>);

static WRITER: OnceLock<Option<device::ZwlrDataControlDeviceV1>> = OnceLock::new();

/// The clipboard, to write to only. Its device is made the first time, without waiting.
pub fn clipboard_writer() -> ClipboardWriter {
    ClipboardWriter(
        WRITER
            .get_or_init(|| {
                let link = link()?;
                let seat = link.seat.as_ref()?;
                let device = manager()?.get_data_device(seat, &link.qh, WriteOnly);
                link.flush();
                Some(device)
            })
            .as_ref(),
    )
}

impl ClipboardWriter {
    pub fn available(&self) -> bool {
        self.0.is_some()
    }

    /// Puts text on the clipboard, for every program.
    pub fn set_text(&self, text: impl Into<String>) {
        if let Some(device) = self.0 {
            put(device, &TEXT, text.into().into_bytes());
        }
    }

    /// Puts data of one type on the clipboard, for every program: a picture as `image/png`, say.
    /// The shell's connection gives it to whoever asks, from its own thread, for as long as it is
    /// what is on the clipboard: after the windows of the process have closed too, until it ends.
    pub fn set_data(&self, mime: &str, data: impl Into<Vec<u8>>) {
        if let Some(device) = self.0 {
            put(device, &[mime], data.into());
        }
    }
}

/// Puts `data` on the clipboard through `device`, as each of `mimes`. Its source serves it until
/// something else takes its place.
fn put(device: &device::ZwlrDataControlDeviceV1, mimes: &[&str], data: Vec<u8>) {
    let (Some(manager), Some(conn)) = (manager(), link()) else {
        return;
    };
    let s = manager.create_data_source(&conn.qh, Arc::new(data));
    for mime in mimes {
        s.offer((*mime).to_owned());
    }
    device.set_selection(Some(&s));
    conn.flush();
}

/// The offers going on, which go when another takes their place.
#[derive(Default)]
pub(crate) struct State {
    selection: Option<offer::ZwlrDataControlOfferV1>,
    primary: Option<offer::ZwlrDataControlOfferV1>,
}

type Mimes = Arc<Mutex<Vec<String>>>;

impl Dispatch<device::ZwlrDataControlDeviceV1, Arc<Shared>> for Conn {
    fn event(
        conn: &mut Self,
        _: &device::ZwlrDataControlDeviceV1,
        event: device::Event,
        shared: &Arc<Shared>,
        wl: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let (new, primary) = match event {
            device::Event::Selection { id } => (id, false),
            device::Event::PrimarySelection { id } => (id, true),
            _ => return,
        };
        let slot = if primary {
            &mut conn.clipboard.primary
        } else {
            &mut conn.clipboard.selection
        };
        if let Some(old) = std::mem::replace(slot, new.clone()) {
            old.destroy();
        }
        let Some(new) = new else {
            return;
        };
        let mimes = new
            .data::<Mimes>()
            .and_then(|m| m.lock().ok().map(|m| m.clone()))
            .unwrap_or_default();
        let Some(mime) = TEXT.iter().find(|t| mimes.iter().any(|m| m == *t)) else {
            return;
        };
        let keep = !mimes.iter().any(|m| m == SECRET);
        let Ok((read, write)) = rustix::pipe::pipe_with(rustix::pipe::PipeFlags::CLOEXEC) else {
            return;
        };
        new.receive(mime.to_string(), write.as_fd());
        let _ = wl.flush();
        drop(write);
        let shared = shared.clone();
        // Whoever owns it may take its time writing; this thread doesn't wait.
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            if std::fs::File::from(read).read_to_end(&mut buf).is_ok() {
                let text = String::from_utf8_lossy(&buf).replace("\r\n", "\n");
                shared.took(primary, text, keep);
            }
        });
    }

    event_created_child!(Conn, device::ZwlrDataControlDeviceV1, [
        device::EVT_DATA_OFFER_OPCODE => (offer::ZwlrDataControlOfferV1, Mimes::default()),
    ]);
}

impl Dispatch<offer::ZwlrDataControlOfferV1, Mimes> for Conn {
    fn event(
        _: &mut Self,
        _: &offer::ZwlrDataControlOfferV1,
        event: offer::Event,
        mimes: &Mimes,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let offer::Event::Offer { mime_type } = event
            && let Ok(mut m) = mimes.lock()
        {
            m.push(mime_type);
        }
    }
}

/// The user data of the writer's device: what it is sent is never read.
struct WriteOnly;

impl Dispatch<device::ZwlrDataControlDeviceV1, WriteOnly> for Conn {
    fn event(
        _: &mut Self,
        _: &device::ZwlrDataControlDeviceV1,
        event: device::Event,
        _: &WriteOnly,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // Every selection comes as an offer, this program's own and the primary one included.
        // Destroyed unread at once, they don't pile up over a session of copies.
        if let device::Event::Selection { id: Some(offer) }
        | device::Event::PrimarySelection { id: Some(offer) } = event
        {
            offer.destroy();
        }
    }

    event_created_child!(Conn, device::ZwlrDataControlDeviceV1, [
        device::EVT_DATA_OFFER_OPCODE => (offer::ZwlrDataControlOfferV1, ()),
    ]);
}

// The writer's offers: not even the types they come in are kept.
wayland_client::delegate_noop!(Conn: ignore offer::ZwlrDataControlOfferV1);

impl Dispatch<source::ZwlrDataControlSourceV1, Arc<Vec<u8>>> for Conn {
    fn event(
        _: &mut Self,
        source: &source::ZwlrDataControlSourceV1,
        event: source::Event,
        data: &Arc<Vec<u8>>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            source::Event::Send { fd, .. } => serve(fd, data.clone()),
            source::Event::Cancelled => source.destroy(),
            _ => {}
        }
    }
}

/// Writes all of `data` to whoever asked for it, on a thread of its own: a reader that is slow, or
/// a picture bigger than a pipe holds, doesn't stop the connection's thread.
fn serve(fd: impl Into<std::fs::File>, data: Arc<Vec<u8>>) {
    let file = fd.into();
    std::thread::spawn(move || {
        let mut file = file;
        // A reader may hand over a pipe that doesn't block (smithay's XWM does), and `write_all`
        // would stop where it is first full. This end is ours: the reader's keeps its own.
        let _ = rustix::io::ioctl_fionbio(&file, false);
        let _ = file.write_all(&data);
    });
}

wayland_client::delegate_noop!(Conn: ignore manager::ZwlrDataControlManagerV1);

#[cfg(test)]
mod tests {
    use super::*;

    /// What is served is all of it: more than a pipe holds at once, through a pipe that doesn't
    /// block, as smithay's XWM hands over for an X11 paste, to a reader that starts late.
    #[test]
    fn data_is_served_whole() {
        use rustix::pipe::{PipeFlags, pipe_with};
        let data: Vec<u8> = (0..3 << 20).map(|i: u32| (i % 251) as u8).collect();
        let (read, write) = pipe_with(PipeFlags::CLOEXEC | PipeFlags::NONBLOCK).expect("a pipe");
        serve(write, Arc::new(data.clone()));
        std::thread::sleep(std::time::Duration::from_millis(100));
        // The reader's end of its own blocks, so it reads to the end.
        rustix::io::ioctl_fionbio(&read, false).expect("a blocking read end");
        let mut got = Vec::new();
        std::fs::File::from(read)
            .read_to_end(&mut got)
            .expect("what was served");
        assert!(got == data, "{} bytes of {}", got.len(), data.len());
    }

    /// The writer's device asks no offer for what is in it, and destroys every one, the primary
    /// selection's too. The compositor is the other end of a socket, written by hand.
    #[test]
    fn the_writer_reads_nothing_and_keeps_no_offer() {
        use std::os::unix::net::UnixStream;
        use wayland_client::protocol::wl_seat::WlSeat;

        let (client, mut server) = UnixStream::pair().expect("a socket pair");
        // The globals on the registry (2), then the end of the roundtrip (callback 3).
        let registry = [
            message(
                2,
                0,
                [uint(1), string("zwlr_data_control_manager_v1"), uint(2)],
            ),
            message(2, 0, [uint(2), string("wl_seat"), uint(7)]),
            message(3, 0, [uint(0)]),
        ];
        server
            .write_all(&registry.concat())
            .expect("the globals sent");
        let conn = Connection::from_socket(client).expect("a connection");
        let (globals, mut queue) =
            wayland_client::globals::registry_queue_init::<Conn>(&conn).expect("the globals");
        let qh = queue.handle();
        let manager: manager::ZwlrDataControlManagerV1 =
            globals.bind(&qh, 2..=2, ()).expect("a manager");
        let seat: WlSeat = globals.bind(&qh, 1..=7, ()).expect("a seat");
        let device = manager.get_data_device(&seat, &qh, WriteOnly);
        let d = device.id().protocol_id();

        // Text on the clipboard, then in the primary selection, each in an offer of its own.
        let offers = [0xff00_0000, 0xff00_0001];
        let mut said = Vec::new();
        for (offer, selection) in offers.into_iter().zip([1, 3]) {
            said.push(message(d, 0, [uint(offer)]));
            said.push(message(offer, 0, [string("text/plain;charset=utf-8")]));
            said.push(message(d, selection, [uint(offer)]));
        }
        server.write_all(&said.concat()).expect("the offers sent");
        queue
            .blocking_dispatch(&mut Conn::empty())
            .expect("the offers");
        conn.flush().expect("the answer");

        server
            .set_nonblocking(true)
            .expect("a socket that doesn't wait");
        let mut asked = Vec::new();
        let _ = server.read_to_end(&mut asked);
        let asked = requests(&asked);
        for offer in offers {
            // An offer's requests: receive (0) and destroy (1).
            assert!(
                !asked.contains(&(offer, 0)),
                "offer {offer:#x} read: {asked:?}"
            );
            assert!(
                asked.contains(&(offer, 1)),
                "offer {offer:#x} kept: {asked:?}"
            );
        }
    }

    /// A message on the wire: the object, its size and opcode, then the arguments.
    fn message<const N: usize>(object: u32, opcode: u32, args: [Vec<u8>; N]) -> Vec<u8> {
        let args = args.concat();
        let size = (8 + args.len()) as u32;
        [uint(object), uint(size << 16 | opcode), args].concat()
    }

    fn uint(n: u32) -> Vec<u8> {
        n.to_ne_bytes().to_vec()
    }

    /// Its length with the nul, then it, padded to 4 bytes.
    fn string(s: &str) -> Vec<u8> {
        let mut out = uint(s.len() as u32 + 1);
        out.extend(s.as_bytes());
        out.resize(4 + (s.len() + 1).next_multiple_of(4), 0);
        out
    }

    /// The messages in `bytes`, as their object and opcode.
    fn requests(mut bytes: &[u8]) -> Vec<(u32, u32)> {
        let mut out = Vec::new();
        while bytes.len() >= 8 {
            let word = |at: usize| u32::from_ne_bytes(bytes[at..at + 4].try_into().expect("4"));
            let (object, head) = (word(0), word(4));
            let size = (head >> 16) as usize;
            if size < 8 || size > bytes.len() {
                break;
            }
            out.push((object, head & 0xffff));
            bytes = &bytes[size..];
        }
        out
    }
}
