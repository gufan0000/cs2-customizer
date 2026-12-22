use super::*;
use std::{
    cell::RefCell,
    io::{BufRead, BufReader},
    net::TcpListener,
    thread,
};

struct Dir(PathBuf);
impl Dir {
    fn new() -> Self {
        static ID: AtomicUsize = AtomicUsize::new(0);
        let d = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join(format!(
                "songs-test-{}-{}",
                std::process::id(),
                ID.fetch_add(1, Ordering::Relaxed)
            ));
        fs::create_dir(&d).unwrap();
        Self(d)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap()
    }
}
fn server(paths: &[&'static str]) -> String {
    let paths = paths.to_vec();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for path in paths {
            let (mut s, _) = listener.accept().unwrap();
            let mut lines = BufReader::new(&s).lines().map_while(Result::ok);
            assert_eq!(lines.next().unwrap().split_whitespace().nth(1), Some(path));
            let headers = lines.take_while(|l| !l.is_empty()).collect::<Vec<_>>();
            let mut wav=b"RIFF\x24\x00\x02\x00WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\0\0\x02\0".to_vec();
            wav.resize(131116, 0);
            let mut len = wav.len();
            match path {
                "/s" => {
                    write!(s,"HTTP/1.1 302 Found\r\nLocation: /real\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                    continue;
                }
                "/real" => {
                    wav.clear();
                    len = 0
                }
                "/big.mp3" => {
                    wav.clear();
                    len = LIMIT as usize + 1
                }
                "/html.mp3" => {
                    wav = b"<html>no</html>".to_vec();
                    len = wav.len()
                }
                "/lost.mp3" => wav.truncate(200),
                "/unknown" => {
                    write!(s, "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n12345").unwrap();
                    continue;
                }
                "/visitor" => {
                    write!(s,"HTTP/1.1 302 Found\r\nSet-Cookie: who=1; Path=/\r\nLocation: /real\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                    continue;
                }
                "/known.mp3" => {
                    assert!(headers
                        .iter()
                        .any(|s| s.eq_ignore_ascii_case("cookie: who=1")))
                }
                "/refused" => {
                    write!(
                        s,
                        "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                    .unwrap();
                    continue;
                }
                "/header" => assert!(headers.iter().any(|s| s == "Referer: test")),
                _ => (),
            }
            let _=write!(s,"HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nContent-Disposition: attachment; filename*=UTF-8''%E6%AD%8C.mp3\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n");
            let _ = s.write_all(&wav);
        }
    });
    base
}
#[test]
fn share_reuse_and_collision() {
    let d = Dir::new();
    let base = server(&["/a.mp3", "/b.mp3"]);
    let stop = AtomicBool::new(false);
    let events = RefCell::new(vec![]);
    let get = |text: &str| fetch(&d.0, text, &[], &stop, &|p| events.borrow_mut().push(p)).unwrap();
    let a = get(&format!("分享《歌》{base}/a.mp3，来听 https://example.org"));
    assert_eq!(a.title, "歌");
    assert_eq!(a.file, d.0.join("歌.wav"));
    assert_eq!(events.borrow().last(), Some(&100));
    assert!(events.borrow().windows(2).all(|v| v[0] < v[1]));
    assert_eq!(get(&a.link).file, a.file);
    assert_eq!(get(&format!("{base}/b.mp3")).file, d.0.join("歌 (2).wav"));
}
#[test]
fn rejected_and_cancelled_leave_nothing() {
    let d = Dir::new();
    for (path, expected) in [
        ("/html.mp3", NotAudio),
        ("/big.mp3", TooBig),
        ("/lost.mp3", Network),
        ("/stop.mp3", Stopped),
    ] {
        let base = server(&[path]);
        let stop = AtomicBool::new(false);
        let res = fetch(&d.0, &format!("{base}{path}"), &[], &stop, &|p| {
            if p > 0 && expected == Stopped {
                stop.store(true, Ordering::Relaxed)
            }
        });
        assert_eq!(res.err(), Some(expected));
        assert_eq!(fs::read_dir(&d.0).unwrap().count(), 0);
    }
}
#[test]
fn short_redirect_and_headers() {
    let base = server(&["/s", "/real", "/header"]);
    let stop = AtomicBool::new(false);
    let c = net::Client::loopback(&stop);
    assert_eq!(
        c.resolve(&format!("{base}/s")).unwrap(),
        format!("{base}/real")
    );
    c.get(
        &format!("{base}/header"),
        LIMIT,
        false,
        &[("Referer", "test".into())],
        |_, _| Ok::<_, Why>(()),
    )
    .unwrap();
}
/// 先去一趟首页，再给两个地址，头一个不让下
struct Visit(String);
impl Site for Visit {
    fn name(&self) -> Option<&'static str> {
        None
    }
    fn find(&self, _: &str, net: &net::Client) -> Option<Result<Source, Why>> {
        net.resolve(&format!("{}/visitor", self.0)).unwrap();
        Some(Ok(Source {
            urls: ["/refused", "/known.mp3"]
                .map(|p| format!("{}{p}", self.0))
                .into(),
            headers: vec![],
            title: "歌".into(),
            artist: "人".into(),
            seconds: 1,
        }))
    }
}
#[test]
fn visitor_cookie_and_second_address() {
    let d = Dir::new();
    let base = server(&["/visitor", "/real", "/refused", "/known.mp3"]);
    let sites: [Box<dyn Site>; 1] = [Box::new(Visit(base))];
    let stop = AtomicBool::new(false);
    let got = fetch(&d.0, "https://example.org/x", &sites, &stop, &|_| ()).unwrap();
    assert_eq!(got.file, d.0.join("人 - 歌.wav"));
    assert_eq!(fs::read_dir(&d.0).unwrap().count(), 2);
}
#[test]
fn windows_names() {
    assert_eq!(names::stem("", "CON."), "_CON");
    assert_eq!(names::stem("a:b", "x?*"), "ab - x");
    assert!(
        names::stem(&"😀".repeat(500), &"歌".repeat(500))
            .encode_utf16()
            .count()
            < 230
    );
    assert_eq!(
        names::title("https://example.org/%E6%AD%8C%20a.mp3?q", None),
        "歌 a"
    );
}

#[test]
fn actual_size_without_length() {
    let base = server(&["/unknown"]);
    let stop = AtomicBool::new(false);
    let result =
        net::Client::loopback(&stop).get(&format!("{base}/unknown"), 4, false, &[], |_, _| {
            Ok::<_, Why>(())
        });
    assert_eq!(result.err(), Some(TooBig));
}
