use engine::server::GsiServer;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    time::Duration,
};
const WAIT: Duration = Duration::from_secs(3);

fn connect(server: &GsiServer) -> BufReader<TcpStream> {
    let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, server.port())).unwrap();
    stream.set_read_timeout(Some(WAIT)).unwrap();
    stream.set_nodelay(true).unwrap();
    BufReader::new(stream)
}

fn response(reader: &mut BufReader<TcpStream>, code: u16) -> String {
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    assert!(line.starts_with(&format!("HTTP/1.1 {code} ")));
    let mut length = None;
    loop {
        line.clear();
        assert!(reader.read_line(&mut line).unwrap() > 0);
        if line == "\r\n" {
            break;
        }
        if let Some(n) = line.strip_prefix("Content-Length: ") {
            length = Some(n.trim().parse::<usize>().unwrap());
        }
    }
    let mut body = vec![0; length.unwrap()];
    reader.read_exact(&mut body).unwrap();
    String::from_utf8(body).unwrap()
}

fn post(reader: &mut BufReader<TcpStream>, body: &str, code: u16) -> String {
    let request = format!(
        "POST / HTTP/1.1\r\nContent-Type: application/json\r\ncontent-length: {}\r\n\r\n{body}",
        body.len()
    );
    reader.get_mut().write_all(request.as_bytes()).unwrap();
    response(reader, code)
}

#[test]
fn r11_bounded_keep_alive() {
    let server = GsiServer::start(0).unwrap();
    let mut client = connect(&server);
    assert!(post(&mut client, "[]", 400).contains("JSON object required"));
    assert!(post(&mut client, "{}", 200).contains("success"));
    assert!(server.recv_timeout(Duration::ZERO).is_none());
    for i in 0..102 {
        post(&mut client, &format!(r#"{{"index":{i}}}"#), 200);
    }
    for i in 2..102 {
        assert_eq!(server.recv_timeout(WAIT).unwrap().json["index"], i);
    }
    assert!(server.recv_timeout(Duration::from_millis(2)).is_none());
}

#[test]
fn r12_bound_port_and_shutdown() {
    let busy = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let preferred = busy.local_addr().unwrap().port();
    if preferred == u16::MAX {
        return;
    }
    let server = GsiServer::start(preferred).unwrap();
    assert!(server.port() > preferred);
    let mut partial = connect(&server);
    partial.get_mut().write_all(b"POST / HTTP/1.1\r\n").unwrap();
    let mut client = connect(&server);
    post(&mut client, r#"{"auth":{"token":"dummy"}}"#, 200);
    assert!(server.recv_timeout(WAIT).is_some());
    let before = std::time::Instant::now();
    drop(server);
    assert!(before.elapsed() < Duration::from_secs(2));
    assert!(!matches!(partial.read(&mut [0; 1]), Ok(1)));
    assert!(!matches!(client.read(&mut [0; 1]), Ok(1)));
}

#[test]
fn malformed_requests_are_isolated() {
    let server = GsiServer::start(0).unwrap();
    for (head, status) in [
        ("POST /bad HTTP/1.1".to_string(), 404),
        ("GET / HTTP/1.1".into(), 405),
        ("POST / HTTP/1.1\r\nContent-Length: 1048577".into(), 413),
        (
            "POST / HTTP/1.1\r\nContent-Length: 1\r\nContent-Length: 2".into(),
            400,
        ),
        (format!("POST / HTTP/1.1\r\nX: {}", "a".repeat(16384)), 431),
    ] {
        let mut client = connect(&server);
        write!(client.get_mut(), "{head}\r\n\r\n").unwrap();
        response(&mut client, status);
    }
    post(&mut connect(&server), r#"{"ok":true}"#, 200);
    assert_eq!(server.recv_timeout(WAIT).unwrap().json["ok"], true);
}
