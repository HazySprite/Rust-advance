use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::thread;

use capstone_kv_server::error::ServerError;
use capstone_kv_server::server::start_server;

fn send_commands(
    addr: std::net::SocketAddr,
    commands: &[&str],
) -> Result<Vec<String>, ServerError> {
    let stream = TcpStream::connect(addr)?;
    let mut writer = stream.try_clone()?;
    let mut reader = BufReader::new(stream);

    let mut responses = Vec::with_capacity(commands.len());
    for cmd in commands {
        writer.write_all(cmd.as_bytes())?;
        writer.write_all(b"\n")?;
        writer.flush()?;

        let mut line = String::new();
        reader.read_line(&mut line)?;
        responses.push(line.trim_end().to_string());
    }
    Ok(responses)
}

fn run_demo() -> Result<(), ServerError> {
    println!("=== Capstone Project: Mini Concurrent Sharded KV Server ===");
    let handle = start_server("127.0.0.1:0", 4)?;
    let addr = handle.addr();
    println!("สตาร์ท KV Server แล้วที่ {addr} (4 worker threads, 16 RwLock shards)\n");

    // จำลอง Client 3 ตัวเชื่อมต่อพร้อมกันผ่าน TCP จริง!
    let mut client_handles = Vec::new();
    for client_id in 1..=3 {
        client_handles.push(thread::spawn(move || {
            let key = format!("user:{client_id}");
            let set_cmd = format!("SET {key} member_{client_id} EX 60");
            let get_cmd = format!("GET {key}");
            let cmds = ["PING", &set_cmd, &get_cmd, "QUIT"];
            let replies = send_commands(addr, &cmds).expect("client TCP exchange");
            (client_id, replies)
        }));
    }

    for h in client_handles {
        let (id, replies) = h.join().unwrap();
        println!("Client #{id} ได้รับคำตอบ: {replies:?}");
    }

    // ตรวจสอบ KEYS, DEL และ STATS จาก client หลัก
    let summary = send_commands(addr, &["KEYS", "DEL user:2", "GET user:2", "STATS", "QUIT"])?;
    println!("\nAdmin Client summary:");
    for line in summary {
        println!("  -> {line}");
    }

    println!(
        "\nSnapshot metrics จาก Lock-Free Atomic: {:?}",
        handle.store().metrics()
    );
    handle.shutdown();
    println!("Graceful shutdown เสร็จสมบูรณ์!");
    Ok(())
}

fn main() -> Result<(), ServerError> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--serve") {
        let bind = args.get(2).map(String::as_str).unwrap_or("127.0.0.1:6379");
        let handle = start_server(bind, 4)?;
        println!(
            "KV Server กำลังรับการเชื่อมต่อที่ {} (ทดสอบด้วย `nc {}` หรือกด Enter เพื่อปิด)",
            handle.addr(),
            handle.addr()
        );
        let mut input = String::new();
        let _ = std::io::stdin().read_line(&mut input);
        handle.shutdown();
        println!("ปิด Server เรียบร้อยแล้ว");
        Ok(())
    } else {
        run_demo()
    }
}
