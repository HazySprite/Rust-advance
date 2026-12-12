// บทที่ 07: Zero-Copy Parsing, `Cow<'a, T>` และ `Borrow` / `AsRef`
//
// จุดแข็งสำคัญที่ทำให้โปรแกรม Rust เร็วและประหยัด RAM มาก คือการหลีกเลี่ยง
// การคัดลอกข้อมูลและ heap allocation ที่ไม่จำเป็น (Zero-Copy Design)
//
// ในบทนี้เราจะได้เรียนรู้:
// 1. Zero-Copy HTTP Request Line + Header Parser — คืน `&'a str` ชี้ตรงเข้าไปใน buffer เดิม (0 allocation!)
// 2. `Cow<'a, str>` (Clone-on-Write) — ยืมถ้าไม่ต้องแก้, allocate ใหม่เฉพาะตอนจำเป็นต้องแก้จริง ๆ
// 3. `Borrow<T>` vs `AsRef<T>` — ทำไม `HashMap<String, V>` ถึงค้นหาด้วย `&str` ได้โดยไม่ต้องสร้าง String!
// 4. Composite Key Lookup แบบ Zero-Allocation ด้วย trait `Borrow`

use std::borrow::{Borrow, Cow};
use std::collections::HashMap;
use std::path::Path;

fn main() {
    println!("=== 1. Zero-Copy HTTP Header Parser ===");
    zero_copy_parser_demo();

    println!("\n=== 2. Cow<'a, str> (Clone-on-Write) ===");
    cow_demo();

    println!("\n=== 3. AsRef vs Borrow (Zero-Allocation HashMap Lookup) ===");
    borrow_asref_demo();
}

// ---------------------------------------------------------------------------
// 1. Zero-Copy Parser (ชี้ slice ตรงไปยัง input buffer เดิม)
// ---------------------------------------------------------------------------
// แทนที่จะเก็บ `method: String, path: String` (alloc หลายรอบ)
// เราเก็บ `&'a str` ที่ยืมตรงจาก raw request buffer!

#[derive(Debug, PartialEq)]
struct HttpRequest<'a> {
    method: &'a str,
    path: &'a str,
    version: &'a str,
    headers: Vec<(&'a str, &'a str)>,
    body: &'a str,
}

fn parse_http_request(raw: &str) -> Result<HttpRequest<'_>, &'static str> {
    let (head, body) = raw
        .split_once("\r\n\r\n")
        .or_else(|| raw.split_once("\n\n"))
        .ok_or("ไม่พบตัวแบ่งระหว่าง header กับ body")?;

    let mut lines = head.lines();
    let request_line = lines.next().ok_or("request ว่างเปล่า")?;

    let mut parts = request_line.split_whitespace();
    let method = parts.next().ok_or("ไม่มี HTTP method")?;
    let path = parts.next().ok_or("ไม่มี path")?;
    let version = parts.next().ok_or("ไม่มี HTTP version")?;

    let mut headers = Vec::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim(), value.trim()));
        }
    }

    Ok(HttpRequest {
        method,
        path,
        version,
        headers,
        body,
    })
}

fn zero_copy_parser_demo() {
    let raw = "POST /api/v1/orders HTTP/1.1\r\nHost: shop.local\r\nContent-Type: application/json\r\n\r\n{\"id\":42}";
    let req = parse_http_request(raw).expect("parse ต้องสำเร็จ");

    // ตรวจสอบว่า address ของ `req.path` อยู่ในช่วง memory ของ `raw` จริง ๆ (Zero-Copy!)
    let raw_start = raw.as_ptr() as usize;
    let raw_end = raw_start + raw.len();
    let path_ptr = req.path.as_ptr() as usize;
    assert!(path_ptr >= raw_start && path_ptr < raw_end);

    println!("Parsed request (zero-copy): {req:?}");
    println!("ยืนยัน: req.path ชี้ตรงเข้าไปใน buffer ของ raw โดยไม่คัดลอก string เลย!");
}

// ---------------------------------------------------------------------------
// 2. `Cow<'a, str>` — Clone-on-Write
// ---------------------------------------------------------------------------
// หลายครั้ง 95% ของ input ไม่จำเป็นต้องแก้ไข (เช่น HTML escaping หรือ percent-decoding)
// ถ้าคืน `String` เสมอ -> เสีย heap allocation ฟรี 95% ของเวลา!
// ถ้าคืน `Cow<'a, str>` -> คืน `Cow::Borrowed(input)` เมื่อไม่ต้องแก้ (0 alloc)
// และคืน `Cow::Owned(String)` เฉพาะ 5% ที่ต้องแก้จริง!

fn escape_html(input: &str) -> Cow<'_, str> {
    let needs_escape = input
        .bytes()
        .any(|b| matches!(b, b'<' | b'>' | b'&' | b'"'));

    if !needs_escape {
        // Fast path: 0 heap allocation!
        return Cow::Borrowed(input);
    }

    // Slow path: จอง capacity ล่วงหน้าแล้วสร้าง String ใหม่เฉพาะเมื่อมีอักขระพิเศษ
    let mut out = String::with_capacity(input.len() + 16);
    for ch in input.chars() {
        match ch {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    Cow::Owned(out)
}

fn cow_demo() {
    let clean = escape_html("สวัสดี Rust Advance");
    let dirty = escape_html("<script>alert(\"hi\")</script>");

    println!(
        "clean -> {:?} (borrowed? {})",
        clean,
        matches!(clean, Cow::Borrowed(_))
    );
    println!(
        "dirty -> {:?} (owned?    {})",
        dirty,
        matches!(dirty, Cow::Owned(_))
    );
}

// ---------------------------------------------------------------------------
// 3. `AsRef<T>` vs `Borrow<T>`
// ---------------------------------------------------------------------------
// ความต่างสำคัญมาก:
// - `AsRef<T>` = แปลง reference ราคาถูก (ไม่รับประกันเรื่อง Eq/Hash/Ord)
//   เหมาะกับ function parameter เช่น `fn open(p: impl AsRef<Path>)`
// - `Borrow<T>` = รับประกันสัญญาว่า `Hash`, `Eq`, และ `Ord` ของตัวที่ยืม
//   ต้องให้ผลลัพธ์ **เหมือนกันเป๊ะ** กับตัวเจ้าของ! จึงใช้ค้นหาใน `HashMap` / `BTreeMap` ได้!

fn describe_path(path: impl AsRef<Path>) -> String {
    let p = path.as_ref();
    format!("file_name = {:?}", p.file_name())
}

// Newtype สำหรับ key ใน HashMap ที่รองรับ zero-allocation lookup ด้วย `&str`
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Username(String);

impl Borrow<str> for Username {
    fn borrow(&self) -> &str {
        &self.0
    }
}

fn borrow_asref_demo() {
    println!("AsRef(&str):    {}", describe_path("src/main.rs"));
    println!(
        "AsRef(String):  {}",
        describe_path(String::from("Cargo.toml"))
    );

    let mut roles: HashMap<Username, &str> = HashMap::new();
    roles.insert(Username("alice".to_string()), "admin");
    roles.insert(Username("bob".to_string()), "editor");

    // ค้นหาด้วย `&str` ตรง ๆ ไม่ต้อง allocate `Username("alice".to_string())`!
    let role = roles.get("alice");
    println!("roles.get(\"alice\") (0 allocation) = {role:?}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_zero_copy_http_parser() {
        let raw = "GET /health HTTP/1.1\nHost: localhost\n\nok";
        let req = parse_http_request(raw).unwrap();
        assert_eq!(req.method, "GET");
        assert_eq!(req.path, "/health");
        assert_eq!(req.headers, vec![("Host", "localhost")]);
        assert_eq!(req.body, "ok");
    }

    #[test]
    fn test_cow_borrows_when_unchanged() {
        assert!(matches!(
            escape_html("plain text"),
            Cow::Borrowed("plain text")
        ));
        assert_eq!(
            escape_html("a < b & c"),
            Cow::<str>::Owned("a &lt; b &amp; c".into())
        );
    }

    #[test]
    fn test_borrow_zero_alloc_lookup() {
        let mut map = HashMap::new();
        map.insert(Username("root".into()), 1);
        assert_eq!(map.get("root"), Some(&1));
        assert_eq!(map.get("guest"), None);
    }
}
