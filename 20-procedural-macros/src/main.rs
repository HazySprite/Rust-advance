// บทที่ 20: Procedural Macros — Derive, Attribute และ Function-Like Macros
//
// บทนี้เรียกใช้งาน crate `advance-macros` (อยู่ในโฟลเดอร์ `macros/` ที่มี `proc-macro = true`)
// ซึ่งทำงานตั้งแต่ตอน compile เพื่อสร้างโค้ด Rust ใหม่โดยอัตโนมัติ!
//
// ครบทั้ง 3 ประเภทของ Procedural Macros:
// 1. `#[derive(Describe)]`      — สร้าง `struct_name()` และ `field_names()` ให้ struct อัตโนมัติ
// 2. `#[trace_call]`            — แทรก tracing log เข้าไปในฟังก์ชันโดยไม่ต้องแก้ body เอง
// 3. `make_status_codes!(...)`  — สร้าง `const` + ฟังก์ชัน lookup จาก DSL ตอน compile time

use advance_macros::{Describe, make_status_codes, trace_call};

// 1) Derive Macro
#[derive(Debug, Describe)]
#[allow(dead_code)]
struct OrderRecord {
    pub order_id: u64,
    customer: String,
    total_thb: f64,
}

// 2) Attribute Macro
#[trace_call]
fn compute_discount(price: f64, percent: f64) -> f64 {
    price * (1.0 - percent / 100.0)
}

// 3) Function-Like Proc Macro
make_status_codes!(
    HTTP_OK = 200,
    HTTP_CREATED = 201,
    HTTP_NOT_FOUND = 404,
    HTTP_TEAPOT = 418,
);

fn main() {
    println!("=== 1. Custom Derive Macro: #[derive(Describe)] ===");
    println!("Struct name : {}", OrderRecord::struct_name());
    println!("Field names : {:?}", OrderRecord::field_names());

    println!("\n=== 2. Attribute Macro: #[trace_call] ===");
    let final_price = compute_discount(1_000.0, 15.0);
    println!("ราคาหลังลด 15% = {final_price:.2}");

    println!("\n=== 3. Function-Like Proc Macro: make_status_codes! ===");
    for code in [HTTP_OK, HTTP_CREATED, HTTP_NOT_FOUND, HTTP_TEAPOT, 500] {
        println!("code {code} -> {:?}", status_name(code));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_derive_describe() {
        assert_eq!(OrderRecord::struct_name(), "OrderRecord");
        assert_eq!(
            OrderRecord::field_names(),
            &["order_id", "customer", "total_thb"]
        );
    }

    #[test]
    fn test_attribute_trace_call() {
        let p = compute_discount(200.0, 25.0);
        assert!((p - 150.0).abs() < 1e-9);
    }

    #[test]
    fn test_function_like_status_codes() {
        assert_eq!(HTTP_OK, 200);
        assert_eq!(HTTP_TEAPOT, 418);
        assert_eq!(status_name(404), Some("HTTP_NOT_FOUND"));
        assert_eq!(status_name(999), None);
    }
}
