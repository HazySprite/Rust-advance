use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::thread;

use capstone_kv_server::server::start_server;

fn roundtrip(addr: std::net::SocketAddr, cmds: &[&str]) -> Vec<String> {
    let stream = TcpStream::connect(addr).expect("connect to KV server");
    let mut writer = stream.try_clone().unwrap();
    let mut reader = BufReader::new(stream);

    cmds.iter()
        .map(|cmd| {
            writer.write_all(cmd.as_bytes()).unwrap();
            writer.write_all(b"\n").unwrap();
            writer.flush().unwrap();
            let mut resp = String::new();
            reader.read_line(&mut resp).unwrap();
            resp.trim_end().to_string()
        })
        .collect()
}

#[test]
fn integration_concurrent_clients_and_commands() {
    let server = start_server("127.0.0.1:0", 4).expect("start server");
    let addr = server.addr();

    // ทดสอบหลาย client ยิง SET + GET พร้อมกัน
    let handles: Vec<_> = (0..6)
        .map(|i| {
            thread::spawn(move || {
                let set_cmd = format!("SET k{i} v{i}");
                let get_cmd = format!("GET k{i}");
                let out = roundtrip(addr, &["PING", &set_cmd, &get_cmd, "QUIT"]);
                assert_eq!(
                    out,
                    vec![
                        "PONG".to_string(),
                        "OK".to_string(),
                        format!("VALUE v{i}"),
                        "BYE".to_string(),
                    ]
                );
            })
        })
        .collect();

    for h in handles {
        h.join().unwrap();
    }

    // ทดสอบ KEYS, DEL, missing key และ error handling
    let check = roundtrip(
        addr,
        &["KEYS", "DEL k0", "GET k0", "UNKNOWN_CMD", "STATS", "QUIT"],
    );
    assert_eq!(check[0], "KEYS k0,k1,k2,k3,k4,k5");
    assert_eq!(check[1], "DELETED 1");
    assert_eq!(check[2], "NIL");
    assert!(check[3].starts_with("ERR protocol error"));
    assert!(check[4].starts_with("STATS gets=7 sets=6 dels=1 hits=6 misses=1"));
    assert_eq!(check[5], "BYE");

    server.shutdown();
}
