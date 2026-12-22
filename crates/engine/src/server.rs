//! Local GSI endpoint. Only Content-Length framed POST requests are supported.
use serde_json::Value;
use std::{
    collections::VecDeque,
    io::{self, BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const MAX_HEADER: u64 = 16 * 1024;
const MAX_BODY: usize = 1024 * 1024;
const CAPACITY: usize = 100;

pub struct Packet {
    pub received: Instant,
    pub json: Value,
}

#[derive(Default)]
struct Inbox {
    queue: Mutex<VecDeque<Packet>>,
    ready: Condvar,
    stop: AtomicBool,
}

pub struct GsiServer {
    port: u16,
    inbox: Arc<Inbox>,
    listener: Option<JoinHandle<()>>,
}

impl GsiServer {
    pub fn start(preferred: u16) -> io::Result<Self> {
        let mut port = preferred;
        let socket = loop {
            match TcpListener::bind((Ipv4Addr::LOCALHOST, port)) {
                Ok(s) => break s,
                Err(e)
                    if port != 0
                        && port != u16::MAX
                        && matches!(
                            e.kind(),
                            io::ErrorKind::AddrInUse | io::ErrorKind::PermissionDenied
                        ) =>
                {
                    port += 1
                }
                Err(e) => return Err(e),
            }
        };
        let port = socket.local_addr()?.port();
        let inbox = Arc::new(Inbox::default());
        let shared = inbox.clone();
        let listener = thread::Builder::new().spawn(move || listen(socket, shared))?;
        Ok(Self {
            port,
            inbox,
            listener: Some(listener),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn recv_timeout(&self, d: Duration) -> Option<Packet> {
        let q = self.inbox.queue.lock().unwrap();
        let (mut q, _) = self
            .inbox
            .ready
            .wait_timeout_while(q, d, |q| q.is_empty())
            .unwrap();
        q.pop_front()
    }
}

impl Drop for GsiServer {
    fn drop(&mut self) {
        self.inbox.stop.store(true, Ordering::Release);
        if let Some(handle) = self.listener.take() {
            // 连自己一下，把它从等连接里叫醒
            if TcpStream::connect((Ipv4Addr::LOCALHOST, self.port)).is_ok() {
                let _ = handle.join();
            }
        }
    }
}

fn listen(socket: TcpListener, inbox: Arc<Inbox>) {
    let mut clients: Vec<JoinHandle<()>> = Vec::new();
    while !inbox.stop.load(Ordering::Acquire) {
        let Ok((stream, _)) = socket.accept() else {
            thread::sleep(Duration::from_millis(100));
            continue;
        };
        if inbox.stop.load(Ordering::Acquire) {
            break;
        }
        for i in (0..clients.len()).rev() {
            if clients[i].is_finished() {
                let _ = clients.swap_remove(i).join();
            }
        }
        if clients.len() >= 16 {
            continue;
        }
        let shared = inbox.clone();
        if let Ok(worker) = thread::Builder::new().spawn(move || {
            let _ = serve(stream, &shared);
        }) {
            clients.push(worker);
        }
    }
    for worker in clients {
        let _ = worker.join();
    }
}

fn header(bytes: &[u8]) -> Result<(usize, bool), u16> {
    let mut lines = std::str::from_utf8(bytes).map_err(|_| 400u16)?.lines();
    let mut request = lines.next().ok_or(400u16)?.split_ascii_whitespace();
    if request.next() != Some("POST") {
        return Err(405);
    }
    if request.next().and_then(|p| p.split('?').next()) != Some("/") {
        return Err(404);
    }
    let mut keep = match request.next() {
        Some("HTTP/1.1") => true,
        Some("HTTP/1.0") => false,
        _ => return Err(400),
    };
    if request.next().is_some() {
        return Err(400);
    }
    let mut length = None;
    for line in lines.take_while(|l| !l.is_empty()) {
        let (name, value) = line.split_once(':').ok_or(400u16)?;
        let value = value.trim();
        if name.trim() != name || name.eq_ignore_ascii_case("transfer-encoding") {
            return Err(400);
        }
        if name.eq_ignore_ascii_case("content-length") {
            if length.is_some() || !value.bytes().all(|b| b.is_ascii_digit()) {
                return Err(400);
            }
            let n = value.parse::<usize>().map_err(|_| 400u16)?;
            if n > MAX_BODY {
                return Err(413);
            }
            length = Some(n);
        } else if name.eq_ignore_ascii_case("connection") {
            keep = value.eq_ignore_ascii_case("keep-alive");
        }
    }
    Ok((length.ok_or(400u16)?, keep))
}

fn reply(stream: &mut TcpStream, status: u16, keep: bool) -> io::Result<()> {
    let (code, body) = match status {
        200 => ("200 OK", r#"{"status":"success"}"#),
        413 => (
            "413 Payload Too Large",
            r#"{"status":"error","error":"payload too large"}"#,
        ),
        404 => ("404 Not Found", ""),
        405 => ("405 Method Not Allowed", ""),
        431 => ("431 Request Header Fields Too Large", ""),
        _ => (
            "400 Bad Request",
            r#"{"status":"error","error":"JSON object required"}"#,
        ),
    };
    let connection = if keep { "keep-alive" } else { "close" };
    let response = format!("HTTP/1.1 {code}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: {connection}\r\n\r\n{body}",body.len());
    stream.write_all(response.as_bytes())
}

// On Windows shutdown on a cloned socket may leave a synchronous read blocked.
// Poll for cancellation while allowing a full heartbeat between requests.
struct Connection<'a> {
    stream: TcpStream,
    stop: &'a AtomicBool,
}

impl Read for Connection<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let start = Instant::now();
        while !self.stop.load(Ordering::Acquire) {
            match self.stream.read(buf) {
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                    ) && start.elapsed() < Duration::from_secs(20) =>
                {
                    continue
                }
                result => return result,
            }
        }
        Ok(0)
    }
}

fn serve(stream: TcpStream, inbox: &Inbox) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_millis(100)))?;
    stream.set_write_timeout(Some(Duration::from_millis(250)))?;
    stream.set_nodelay(true)?;
    let mut reader = BufReader::new(Connection {
        stream,
        stop: &inbox.stop,
    });
    let mut bytes = Vec::new();
    while !inbox.stop.load(Ordering::Acquire) {
        bytes.clear();
        let mut limited = (&mut reader).take(MAX_HEADER);
        while !bytes.ends_with(b"\r\n\r\n") {
            if limited.limit() == 0 {
                return reply(&mut reader.get_mut().stream, 431, false);
            }
            if limited.read_until(b'\n', &mut bytes)? == 0 {
                return Ok(());
            }
        }
        let (length, keep) = match header(&bytes) {
            Ok(h) => h,
            Err(code) => return reply(&mut reader.get_mut().stream, code, false),
        };
        bytes.resize(length, 0);
        reader.read_exact(&mut bytes)?;
        // Legacy clients may send auth.token, but the local endpoint never requires one.
        let status = match serde_json::from_slice::<Value>(&bytes) {
            Ok(json @ Value::Object(_)) => {
                if !json.as_object().unwrap().is_empty() {
                    let mut queue = inbox.queue.lock().unwrap();
                    if queue.len() == CAPACITY {
                        queue.pop_front();
                    }
                    queue.push_back(Packet {
                        received: Instant::now(),
                        json,
                    });
                    inbox.ready.notify_one();
                }
                200
            }
            _ => 400,
        };
        reply(&mut reader.get_mut().stream, status, keep)?;
        if !keep {
            break;
        }
    }
    Ok(())
}
