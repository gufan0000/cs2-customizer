use super::*;
use std::{
    io::{BufRead, BufReader},
    net::{TcpListener, TcpStream},
    sync::atomic::AtomicUsize,
};

const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
struct Fixture {
    dir: PathBuf,
    base: String,
    events: mpsc::Receiver<Info>,
    updater: Option<Updater>,
    server: Option<thread::JoinHandle<()>>,
}
impl Fixture {
    fn new(handle: impl Fn(&str, &str, &mut TcpStream) + Send + 'static) -> Self {
        static ID: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join(format!(
                "update-test-{}-{}",
                std::process::id(),
                ID.fetch_add(1, Ordering::Relaxed)
            ));
        fs::create_dir(&dir).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let addr = base.clone();
        let server = thread::spawn(move || {
            for stream in listener.incoming() {
                let mut s = stream.unwrap();
                s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
                let mut lines = BufReader::new(&s).lines().map_while(Result::ok);
                let Some(request) = lines.next() else { break };
                let headers = lines.take_while(|s| !s.is_empty()).collect::<Vec<_>>();
                assert!(headers.iter().any(|s| s == "User-Agent: FanPai/1"));
                assert!(request.starts_with("GET "));
                handle(&addr, request.split_whitespace().nth(1).unwrap(), &mut s);
            }
        });
        let (tx, events) = mpsc::channel();
        let updater = Updater::start(
            [format!("{base}/a"), format!("{base}/b")],
            "1",
            &dir,
            move |i| tx.send(i).unwrap(),
        )
        .unwrap();
        updater.check();
        Self {
            dir,
            base,
            events,
            updater: Some(updater),
            server: Some(server),
        }
    }
    fn up(&self) -> &Updater {
        self.updater.as_ref().unwrap()
    }
    fn until(&self, step: Step) -> Info {
        let mut last = None;
        loop {
            let i = self.events.recv_timeout(Duration::from_secs(4)).unwrap();
            if let Step::Getting { percent } = i.step {
                assert!(last.is_none_or(|n| percent > n));
                last = Some(percent);
            }
            if i.step == step {
                return i;
            }
            assert!(
                !matches!(
                    i.step,
                    Step::Failed(_) | Step::Got | Step::Ready | Step::Idle
                ),
                "{i:?} expected {step:?}"
            );
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        drop(self.updater.take());
        let _ = TcpStream::connect(self.base.trim_start_matches("http://"));
        let result = self.server.take().unwrap().join();
        fs::remove_dir_all(&self.dir).unwrap();
        if !thread::panicking() {
            result.unwrap()
        }
    }
}
fn ok(s: &mut TcpStream, body: &str) {
    write!(
        s,
        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
}
fn installer(base: &str, s: &mut TcpStream) {
    ok(s,&json!({"data":{"latest_version":"2","download_links":[{"label":"x","url":format!("{base}/x.exe"),"sha256":ABC}]}}).to_string())
}
#[test]
fn fallback_cache_and_expiry() {
    let hits = AtomicUsize::new(0);
    let f = Fixture::new(move |_, path, s| {
        if hits.fetch_add(1, Ordering::Relaxed) == 1 {
            assert_eq!(path, "/b");
            ok(
                s,
                "\u{feff}{\"data\":{\"current_release\":{\"version\":\"3\",\"mandatory\":true}}}",
            );
        } else {
            ok(s, "[]")
        }
    });
    let i = f.until(Step::Ready);
    assert!(i.must);
    f.up().check();
    assert_eq!(i, f.until(Step::Ready));
    let dir = f.dir.join("update");
    assert!(cached(&dir, "1", now() + WEEK + 2).is_none());
    assert!(!cached(&dir, "3", now()).unwrap().0.must);
}
#[test]
fn oversized() {
    let f = Fixture::new(|_, _, s| {
        let _ = write!(
            s,
            "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{}",
            format_args!("{{\"data\":{{}}}}{}", " ".repeat(JSON_LIMIT as usize + 1))
        );
    });
    f.until(Step::Failed(Why::Server));
}
#[test]
fn downgrade() {
    let visited = Arc::new(AtomicUsize::new(0));
    let hits = visited.clone();
    let f = Fixture::new(move |_, path, s| {
        let target = match path {
            "/a" | "/b" => "/next",
            "/next" => {
                hits.fetch_add(1, Ordering::Relaxed);
                "http://localhost/x"
            }
            _ => panic!(),
        };
        write!(s,"HTTP/1.1 302 Found\r\nLocation: {target}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
    });
    f.until(Step::Failed(Why::Server));
    assert_eq!(visited.load(Ordering::Relaxed), 2);
    for url in [
        "http://example.org",
        "https://localhost",
        "https://a.local:89",
        "https://127.1",
        "https://0x7f.0.0.1",
        "https://[::ffff:127.0.0.1]",
        "https://10.1.2.3",
        "https://example.org:0",
        "https://x@example.org",
        "https://example.org:65536",
    ] {
        assert!(http::Target::parse(url).is_err(), "{url}");
    }
}
#[test]
fn retry_and_verify() {
    let hits = AtomicUsize::new(0);
    let f = Fixture::new(move |base, path, s| {
        if path == "/a" {
            installer(base, s);
            return;
        }
        assert_eq!(path, "/x.exe");
        match hits.fetch_add(1, Ordering::Relaxed) {
            0 => ok(s, "bad"),
            1 => write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nabc"
            )
            .unwrap(),
            2 => write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Length: 838860801\r\nConnection: close\r\n\r\n"
            )
            .unwrap(),
            _ => ok(s, "abc"),
        }
    });
    f.until(Step::Ready);
    for e in [Why::Checksum, Why::Network, Why::Server] {
        f.up().download();
        f.until(Step::Failed(e));
        assert!(!f.dir.join("update/fanpai-setup.exe.part").exists());
        assert!(!f.dir.join("update/fanpai-setup.exe").exists());
    }
    f.up().download();
    f.until(Step::Got);
    let path = f.up().package().unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"abc");
    fs::write(path, b"tampered").unwrap();
    assert_eq!(f.up().package(), Err(Why::Checksum));
    f.up().download();
    f.until(Step::Got);
    assert!(f.up().package().is_ok());
}
#[test]
fn transient_and_version_change() {
    let hits = AtomicUsize::new(0);
    let f = Fixture::new(
        move |base, path, s| match hits.fetch_add(1, Ordering::Relaxed) {
            0 => write!(
                s,
                "HTTP/1.1 503 Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            )
            .unwrap(),
            1 => {
                assert_eq!(path, "/a");
                installer(base, s)
            }
            2 => ok(s, "abc"),
            _ => ok(s, r#"{"data":{"latest_version":"4"}}"#),
        },
    );
    f.until(Step::Ready);
    f.up().download();
    f.until(Step::Got);
    let path = f.up().package().unwrap();
    let dir = f.dir.join("update");
    fs::write(dir.join("mine.exe"), b"abc").unwrap();
    fs::write(dir.join("fanpai-setup.exe.part"), b"x").unwrap();
    f.up().check();
    assert_eq!(f.until(Step::Ready).version.as_deref(), Some("4"));
    assert!(!path.exists() && !dir.join("fanpai-setup.exe.part").exists());
    assert!(dir.join("mine.exe").exists());
}

#[test]
fn drop_stalled_download() {
    let mut f = Fixture::new(|base, path, s| {
        if path == "/a" {
            installer(base, s);
            return;
        }
        write!(
            s,
            "HTTP/1.1 200 OK\r\nContent-Length: 131072\r\nConnection: close\r\n\r\n{}",
            "a".repeat(65536)
        )
        .unwrap();
        let _ = s.read(&mut [0u8; 1]);
    });
    f.until(Step::Ready);
    f.up().download();
    f.until(Step::Getting { percent: 50 });
    let start = Instant::now();
    drop(f.updater.take());
    assert!(start.elapsed() < Duration::from_secs(1));
    assert!(!f.dir.join("update/fanpai-setup.exe.part").exists());
}
