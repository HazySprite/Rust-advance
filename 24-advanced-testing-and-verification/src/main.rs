use advanced_testing_and_verification::{AuthToken, check_property_bytes, rle_decode, rle_encode};

fn main() {
    println!("=== 1. Type-State + compile_fail Doctest ===");
    let verified = AuthToken::from_raw("rust-2024")
        .verify("rust-2024")
        .expect("token ถูกต้อง");
    println!("เข้าถึงความลับได้หลัง verify: {}", verified.access_secret());
    println!("(ลองรัน `cargo test --doc` เพื่อดู compile_fail doctest ทำงานจริง!)");

    println!("\n=== 2. Property-Based Testing (Round-trip Invariant 500 เคส) ===");
    check_property_bytes(1337, 500, 40, |s| rle_decode(&rle_encode(s)) == s)
        .expect("RLE round-trip ต้องผ่านทุกเคส");
    println!("ผ่าน 500 random property cases สำหรับ rle_encode/rle_decode!");

    println!("\n=== 3. ตัวอย่าง Shrinking (ย่อ Input ที่พังให้สั้นที่สุด) ===");
    let minimal =
        check_property_bytes(42, 200, 30, |s| !s.windows(2).any(|w| w == b"cc")).unwrap_err();
    println!(
        "Property 'ห้ามมี cc ติดกัน' พัง -> shrink เหลือ counterexample สั้นที่สุด: {:?}",
        String::from_utf8_lossy(&minimal)
    );
}
