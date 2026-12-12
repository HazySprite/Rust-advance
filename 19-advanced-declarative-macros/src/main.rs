// บทที่ 19: Advanced Declarative Macros (`macro_rules!`) — TT Muncher, Internal Rules & DSL
//
// ใน Rust-101 เราเห็น `macro_rules!` แบบง่าย ๆ ไปแล้ว
// ในระดับ Advance เราใช้เทคนิคจาก "The Little Book of Rust Macros" เพื่อสร้าง DSL
// ที่ตรวจสอบ syntax ตอน compile และ generate โค้ด zero-cost ได้จริง:
// 1. **Internal Rules (`@helper`)** — ซ่อน arm ภายในไว้ใน macro เดียวกันไม่ให้ pollute namespace
// 2. **TT Muncher (Token Tree Muncher)** — ค่อย ๆ "เคี้ยว" token ทีละชิ้นแบบ recursive
// 3. **Compile-Time Counting** — นับจำนวนสมาชิกตอน compile เพื่อจอง `with_capacity` พอดีเป๊ะ!
// 4. **DSL Builder (`json! { ... }`)** — สร้างโครงสร้างข้อมูล nested JSON ด้วย syntax ที่อ่านสวยเหมือน JS
// 5. **Macro Hygiene** — ทำไมตัวแปรใน macro ถึงไม่ชนกับตัวแปรของผู้เรียก (และเมื่อไหร่ที่ควรรับ `$ident`)

use std::collections::BTreeMap;

fn main() {
    println!("=== 1. Compile-Time Counting & Pre-sized HashMap Macro ===");
    counting_and_map_demo();

    println!("\n=== 2. TT Muncher — คำนวณ/สร้าง Pipeline ทีละ Token ===");
    tt_muncher_demo();

    println!("\n=== 3. Nested JSON DSL ด้วย Recursive macro_rules! ===");
    json_dsl_demo();

    println!("\n=== 4. Macro Hygiene (ตัวแปรไม่ชนกัน) ===");
    hygiene_demo();
}

// ---------------------------------------------------------------------------
// 1. Compile-Time Counting (`@count`) + `btreemap!` Macro
// ---------------------------------------------------------------------------
// แปลงแต่ละ element เป็น `()` แล้วใส่ใน slice `&[ ... ].len()` -> compiler ประเมินเป็น `const usize`!

macro_rules! count_exprs {
    () => { 0usize };
    ($($x:expr),+ $(,)?) => {
        <[()]>::len(&[ $( count_exprs!(@unit $x) ),+ ])
    };
    (@unit $x:expr) => { () };
}

macro_rules! vec_with_exact_cap {
    ($($elem:expr),* $(,)?) => {{
        const CAP: usize = count_exprs!($($elem),*);
        let mut v = Vec::with_capacity(CAP);
        $( v.push($elem); )*
        v
    }};
}

fn counting_and_map_demo() {
    let v = vec_with_exact_cap![10, 20, 30, 40,];
    println!(
        "vec_with_exact_cap! -> len={}, cap={}, data={v:?}",
        v.len(),
        v.capacity()
    );
    assert_eq!(v.len(), v.capacity());
}

// ---------------------------------------------------------------------------
// 2. TT Muncher + Internal Rules (`@step`)
// ---------------------------------------------------------------------------
// Pattern นี้ทรงพลังมากเมื่อ syntax มีความหลากหลาย (เช่น keyword ผสม expression)
// ตัวอย่าง: `pipeline!(value => + 5 => * 2 => - 3)` แปลงเป็น expression ที่คำนวณทีละขั้น!

macro_rules! pipeline {
    // Entry point: รับค่าเริ่มต้นแล้วส่งต่อไปยัง @step พร้อม token ที่เหลือทั้งหมด
    ($init:expr $( => $($rest:tt)+ )?) => {{
        let val = $init;
        pipeline!(@step val $( => $($rest)+ )?)
    }};

    // Base case: ไม่เหลือ token แล้ว คืนค่าสุดท้าย
    (@step $acc:ident) => { $acc };

    // เคี้ยวทีละ operation (`+ rhs`, `* rhs`, `- rhs`, หรือเรียกฟังก์ชัน `fn_name`)
    (@step $acc:ident => + $rhs:expr $( => $($rest:tt)+ )?) => {{
        let $acc = $acc + $rhs;
        pipeline!(@step $acc $( => $($rest)+ )?)
    }};
    (@step $acc:ident => - $rhs:expr $( => $($rest:tt)+ )?) => {{
        let $acc = $acc - $rhs;
        pipeline!(@step $acc $( => $($rest)+ )?)
    }};
    (@step $acc:ident => * $rhs:expr $( => $($rest:tt)+ )?) => {{
        let $acc = $acc * $rhs;
        pipeline!(@step $acc $( => $($rest)+ )?)
    }};
    (@step $acc:ident => call $func:path $( => $($rest:tt)+ )?) => {{
        let $acc = $func($acc);
        pipeline!(@step $acc $( => $($rest)+ )?)
    }};
}

fn square(x: i32) -> i32 {
    x * x
}

fn tt_muncher_demo() {
    let result = pipeline!(3 => + 2 => call square => * 2 => - 10);
    // (3 + 2) = 5 -> square(5) = 25 -> 25 * 2 = 50 -> 50 - 10 = 40
    println!("pipeline!(3 => + 2 => call square => * 2 => - 10) = {result}");
}

// ---------------------------------------------------------------------------
// 3. Mini `json!` DSL (แรงบันดาลใจจาก `serde_json::json!`)
// ---------------------------------------------------------------------------

#[derive(Debug, PartialEq)]
enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    Str(String),
    Array(Vec<JsonValue>),
    Object(BTreeMap<String, JsonValue>),
}

impl From<bool> for JsonValue {
    fn from(b: bool) -> Self {
        JsonValue::Bool(b)
    }
}
impl From<i32> for JsonValue {
    fn from(n: i32) -> Self {
        JsonValue::Number(f64::from(n))
    }
}
impl From<f64> for JsonValue {
    fn from(n: f64) -> Self {
        JsonValue::Number(n)
    }
}
impl From<&str> for JsonValue {
    fn from(s: &str) -> Self {
        JsonValue::Str(s.to_string())
    }
}
impl From<String> for JsonValue {
    fn from(s: String) -> Self {
        JsonValue::Str(s)
    }
}

macro_rules! json {
    (null) => {
        JsonValue::Null
    };
    ([ $($elem:tt),* $(,)? ]) => {
        JsonValue::Array(vec![ $( json!($elem) ),* ])
    };
    ({ $($key:literal : $val:tt),* $(,)? }) => {{
        let mut map = BTreeMap::new();
        $( map.insert($key.to_string(), json!($val)); )*
        JsonValue::Object(map)
    }};
    ($other:expr) => {
        JsonValue::from($other)
    };
}

fn json_dsl_demo() {
    let version = 2024;
    let doc = json!({
        "language": "Rust",
        "edition": version,
        "safe": true,
        "null_field": null,
        "topics": ["lifetimes", "gats", "macros"],
        "meta": {
            "level": "advance",
            "zero_deps": true,
        }
    });
    println!("json! DSL output:\n{doc:#?}");
}

// ---------------------------------------------------------------------------
// 4. Macro Hygiene (ความสะอาดของชื่อตัวแปร)
// ---------------------------------------------------------------------------
// ตัวแปร `x` ที่ประกาศ *ภายใน* macro จะไม่ไปทับหรือชนกับ `x` ของผู้เรียก!

macro_rules! add_with_internal_temp {
    ($input:expr) => {{
        let x = 100; // `x` นี้อยู่ใน syntax context ของ macro ไม่ชนกับ `x` ของผู้เรียก!
        $input + x
    }};
}

fn hygiene_demo() {
    let x = 7;
    // `$input` หมายถึง `x` ของผู้เรียก (= 7) ส่วน `x` ข้างใน macro (= 100) แยกกันชัดเจน!
    let res = add_with_internal_temp!(x);
    println!("ผู้เรียกมี x = {x}, ผลจาก macro = {res} (hygiene แยกชื่อไม่ชนกัน!)");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_count_and_exact_cap() {
        assert_eq!(count_exprs!(), 0);
        assert_eq!(count_exprs!(1, 2, 3), 3);
        let v = vec_with_exact_cap!["a", "b", "c"];
        assert_eq!(v.len(), 3);
        assert_eq!(v.capacity(), 3);
    }

    #[test]
    fn test_pipeline_tt_muncher() {
        assert_eq!(pipeline!(10 => - 3 => * 4 => + 2), 30);
        assert_eq!(pipeline!(4 => call square), 16);
    }

    #[test]
    fn test_json_dsl() {
        let j = json!({
            "ok": true,
            "nums": [1, 2],
            "empty": null
        });
        match j {
            JsonValue::Object(map) => {
                assert_eq!(map.get("ok"), Some(&JsonValue::Bool(true)));
                assert_eq!(map.get("empty"), Some(&JsonValue::Null));
                assert_eq!(
                    map.get("nums"),
                    Some(&JsonValue::Array(vec![
                        JsonValue::Number(1.0),
                        JsonValue::Number(2.0),
                    ]))
                );
            }
            _ => panic!("expected JsonValue::Object"),
        }
    }

    #[test]
    fn test_macro_hygiene() {
        let x = 5;
        assert_eq!(add_with_internal_temp!(x), 105);
        assert_eq!(x, 5);
    }
}
