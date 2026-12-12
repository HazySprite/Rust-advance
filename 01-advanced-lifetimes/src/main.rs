// บทที่ 01: Advanced Lifetimes — Subtyping, Variance, HRTB และ Precise Capturing
//
// ใน Rust-101 เราเรียนแค่ `'a` พื้นฐาน แต่ในโค้ดระดับ production และ library
// เรามักเจอปัญหา lifetime ที่ซับซ้อนขึ้น เช่น:
// 1. Lifetime Subtyping (`'long: 'short` อ่านว่า `'long` outlives `'short`)
// 2. Variance (Covariant, Invariant, Contravariant) — ทำไม `&'a mut T` ถึงเข้มงวดกว่า `&'a T`
// 3. Higher-Rank Trait Bounds (HRTB: `for<'a>`) — closure ที่รับ reference ของ *ทุก* lifetime
// 4. Multiple Lifetimes ใน struct (หลีกเลี่ยงการบังคับ lifetime เดียวกันโดยไม่จำเป็น)
// 5. Edition 2024 Precise Capturing (`impl Trait + use<'a>`)

fn main() {
    println!("=== 1. Lifetime Subtyping ('a: 'b) ===");
    subtyping_demo();

    println!("\n=== 2. Multiple Lifetimes ใน Struct (Parser Pattern) ===");
    multiple_lifetimes_demo();

    println!("\n=== 3. Variance (Covariant vs Invariant) ===");
    variance_demo();

    println!("\n=== 4. Higher-Rank Trait Bounds (HRTB: for<'a>) ===");
    hrtb_demo();

    println!("\n=== 5. Precise Capturing ใน Edition 2024 (use<...>) ===");
    precise_capturing_demo();
}

// ---------------------------------------------------------------------------
// 1. Lifetime Subtyping ('long: 'short)
// ---------------------------------------------------------------------------
// `'long: 'short` แปลว่า `'long` มีอายุอย่างน้อยนานเท่ากับ `'short`
// ดังนั้นเราสามารถส่ง `&'long str` ไปแทนที่ `&'short str` ได้ (shrink lifetime)

fn choose_with_fallback<'long: 'short, 'short>(
    primary: Option<&'short str>,
    fallback: &'long str,
) -> &'short str {
    // fallback มีอายุ 'long ซึ่งยาวกว่า 'short จึงลดรูปเป็น &'short str ได้อย่างปลอดภัย
    primary.unwrap_or(fallback)
}

fn subtyping_demo() {
    let static_fallback: &'static str = "ค่าเริ่มต้น (static)";
    let result = {
        let local = String::from("ค่าชั่วคราวใน scope");
        // 'static: 'local เสมอ เพราะ 'static อยู่นานตลอดโปรแกรม
        let chosen = choose_with_fallback(Some(local.as_str()), static_fallback);
        chosen.to_string()
    };
    println!("ผลลัพธ์ (มี primary): {result}");

    let chosen_fallback = choose_with_fallback(None, static_fallback);
    println!("ผลลัพธ์ (ใช้ fallback): {chosen_fallback}");
}

// ---------------------------------------------------------------------------
// 2. Multiple Lifetimes ใน Struct
// ---------------------------------------------------------------------------
// กับดักคลาสสิก: ถ้าใส่ `'a` ตัวเดียวให้ทั้ง context และ reference ที่ชี้ไปหา context
// จะทำให้ borrow ของ context ถูกล็อกไว้ยาวเกินจำเป็น
// วิธีแก้: แยก `'s` (lifetime ของ input string) กับ `'c` (lifetime ของ Context เอง)

struct Context<'s>(&'s str);

struct Parser<'c, 's: 'c> {
    context: &'c Context<'s>,
}

impl<'c, 's> Parser<'c, 's> {
    // คืน &'s str (ผูกกับข้อความต้นฉบับ ไม่ใช่ผูกกับ &'c Context)
    fn parse_first_word(&self) -> Result<&'s str, &'s str> {
        let input = self.context.0;
        match input.split_whitespace().next() {
            Some(word) if !word.is_empty() => Ok(word),
            _ => Err(input),
        }
    }
}

fn parse_context<'s>(context: &Context<'s>) -> Result<&'s str, &'s str> {
    // Parser ถูกสร้างและ drop ภายในฟังก์ชันนี้
    // แต่เราคืน &str ที่ยืมมาจาก context.0 ได้ เพราะมันมี lifetime 's ไม่ใช่ 'c!
    Parser { context }.parse_first_word()
}

fn multiple_lifetimes_demo() {
    let text = String::from("rust-advance สุดยอดมาก");
    let ctx = Context(&text);
    let first = parse_context(&ctx).expect("ต้องมีคำแรก");
    println!("คำแรกที่ parse ได้: {first}");
}

// ---------------------------------------------------------------------------
// 3. Variance (ความแปรผันของ Type)
// ---------------------------------------------------------------------------
// - `&'a T` เป็น Covariant ทั้ง `'a` และ `T` (ย่อ lifetime จาก `'static` -> `'short` ได้)
// - `&'a mut T` เป็น Covariant ใน `'a` แต่ **Invariant** ใน `T`!
//   ทำไม? เพราะถ้า `&mut &'static str` แปลงเป็น `&mut &'short str` ได้
//   ผู้เรียกอาจเขียน reference สั้น ๆ ทับลงในตัวแปรที่คาดหวัง `'static` -> dangling pointer!
// - `fn(T) -> U` เป็น Contravariant ใน `T` และ Covariant ใน `U`

fn assign_short<'a>(slot: &mut &'a str, val: &'a str) {
    *slot = val;
}

fn variance_demo() {
    // Covariant: &'static str ใช้แทน &'a str ได้เสมอ
    let s_static: &'static str = "static string";
    let mut target: &str = s_static; // target มี lifetime ยืดหยุ่นตาม local scope

    {
        let local = String::from("local string");
        // กรณีนี้ผ่านเพราะ target ถูก infer เป็น lifetime ของ block นี้ ไม่ใช่ &'static str
        assign_short(&mut target, &local);
        println!("ภายใน block: {target}");
    }
    // ถ้าพยายามใช้ `target` ตรงนี้หลัง local ถูก drop -> compile error!
    // และถ้าประกาศ `let mut target: &'static str = s_static;` แล้วเรียก
    // `assign_short(&mut target, &local)` -> compile error เพราะ &mut T เป็น Invariant ใน T!
    println!("(Variance ป้องกันไม่ให้เขียน &'short str ลงใน &'static str ได้ตั้งแต่ compile time)");
}

// ---------------------------------------------------------------------------
// 4. Higher-Rank Trait Bounds (HRTB: `for<'a>`)
// ---------------------------------------------------------------------------
// ใช้เมื่อฟังก์ชันต้องการรับ closure ที่ทำงานได้กับ reference ที่สร้างขึ้น *ภายใน* ฟังก์ชันนั้นเอง
// ถ้าเขียน `fn apply<'a, F: Fn(&'a str) -> usize>` จะผิด เพราะ `'a` ถูกเลือกโดย *ผู้เรียก*
// แต่ข้อมูล local ถูกสร้างภายในฟังก์ชัน! จึงต้องใช้ `for<'a> Fn(&'a str)` แทน

fn run_with_temp_buffer<F>(f: F) -> usize
where
    F: for<'a> Fn(&'a str) -> usize,
{
    let temp = String::from("สร้างขึ้นภายในฟังก์ชัน (local lifetime)");
    f(&temp)
}

// ตัวอย่างที่เจอบ่อยใน Library จริง: filter ด้วย closure ที่รับ `&str` ของทุก lifetime
fn filter_with_inspector<F>(items: &[String], predicate: F) -> Vec<String>
where
    F: for<'a> Fn(&'a str) -> bool,
{
    items
        .iter()
        .filter(|s| predicate(s.as_str()))
        .cloned()
        .collect()
}

fn hrtb_demo() {
    let byte_len = run_with_temp_buffer(|s| s.len());
    println!("ความยาว temp buffer (bytes): {byte_len}");

    let words = vec!["rust".to_string(), "go".to_string(), "systems".to_string()];
    let long_words = filter_with_inspector(&words, |s| s.len() >= 4);
    println!("คำที่ยาว >= 4 ตัวอักษร: {long_words:?}");
}

// ---------------------------------------------------------------------------
// 5. Precise Capturing ใน Edition 2024 (`+ use<...>`)
// ---------------------------------------------------------------------------
// ใน Rust Edition 2024 ค่า return แบบ `-> impl Trait` จะ capture *ทุก* generic
// และ lifetime parameters ใน scope โดยอัตโนมัติ (RPIT lifetime capture rules)
// แต่บางครั้งเราต้องการบอกว่า return value ยืมแค่บาง parameter เท่านั้น เพื่อปล่อย borrow ตัวอื่น!

fn prefix_lines<'a>(lines: &'a [&'a str], prefix: &str) -> impl Iterator<Item = String> + use<'a> {
    // แปลง prefix เป็น owned String ครั้งเดียว -> iterator ไม่ต้องถือ borrow ของ `prefix`!
    // การระบุ `+ use<'a>` บอก compiler ว่า iterator ที่คืนออกไปผูกกับ `'a` เท่านั้น
    let owned_prefix = prefix.to_string();
    lines
        .iter()
        .map(move |line| format!("{owned_prefix}{line}"))
}

fn precise_capturing_demo() {
    let data = ["บรรทัดหนึ่ง", "บรรทัดสอง"];
    let mut prefix = String::from("[INFO] ");

    let iter = prefix_lines(&data, &prefix);
    // แก้ไขหรือ drop `prefix` ได้ทันทีแม้ `iter` ยังไม่ถูก consume
    // เพราะ `+ use<'a>` รับรองว่า `iter` ไม่ได้ borrow `prefix` แล้ว!
    prefix.clear();
    prefix.push_str("[CHANGED] ");

    let output: Vec<String> = iter.collect();
    println!("ผลลัพธ์จาก iterator: {output:?}");
    println!("prefix ถูกเปลี่ยนไปแล้วเป็น: {prefix}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_subtyping_fallback() {
        let local = String::from("hello");
        assert_eq!(choose_with_fallback(Some(&local), "default"), "hello");
        assert_eq!(choose_with_fallback(None, "default"), "default");
    }

    #[test]
    fn test_multiple_lifetimes_parser() {
        let ctx = Context("alpha beta gamma");
        assert_eq!(parse_context(&ctx), Ok("alpha"));

        let empty = Context("   ");
        assert_eq!(parse_context(&empty), Err("   "));
    }

    #[test]
    fn test_hrtb_temp_buffer() {
        let count = run_with_temp_buffer(|s| s.chars().count());
        assert!(count > 0);
    }

    #[test]
    fn test_precise_capturing_allows_mutating_non_captured_input() {
        let lines = ["a", "b"];
        let mut p = String::from("> ");
        let iter = prefix_lines(&lines, &p);
        p.push_str("mutated");
        let collected: Vec<String> = iter.collect();
        assert_eq!(collected, vec!["> a", "> b"]);
        assert_eq!(p, "> mutated");
    }
}
