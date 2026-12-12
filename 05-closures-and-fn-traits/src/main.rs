// บทที่ 05: Closures, Fn Traits และ Function Pointers เชิงลึก
//
// เบื้องหลังของ closure ใน Rust ไม่ใช่เวทมนตร์ แต่คือ **anonymous struct**
// ที่ compiler สร้างขึ้นเพื่อเก็บตัวแปรที่ถูก capture แล้ว implement trait:
//   FnOnce  (supertrait — เรียกได้ครั้งเดียว, รับ self)
//     └── FnMut  (เรียกได้หลายครั้งและแก้ไข state ที่ capture, รับ &mut self)
//           └── Fn  (เรียกได้หลายครั้งโดยอ่านอย่างเดียว, รับ &self)
//
// ในบทนี้เราจะได้เรียนรู้:
// 1. ความแตกต่างระหว่าง `Fn`, `FnMut`, `FnOnce` และกฎการเลือกใช้ใน API
// 2. Disjoint Field Capturing (Rust 2021+) และ `move` closures
// 3. การคืน Closure จากฟังก์ชัน (`impl Fn` vs `Box<dyn Fn>`)
// 4. Function Pointers (`fn(T) -> U`) vs Closures
// 5. Higher-Order Combinators (Middleware / Pipeline Pattern)

fn main() {
    println!("=== 1. Fn vs FnMut vs FnOnce ===");
    fn_hierarchy_demo();

    println!("\n=== 2. Disjoint Field Capture & move ===");
    capture_modes_demo();

    println!("\n=== 3. Returning Closures (Static vs Dynamic) ===");
    returning_closures_demo();

    println!("\n=== 4. Function Pointers (fn) ===");
    fn_pointer_demo();

    println!("\n=== 5. Higher-Order Middleware Pipeline ===");
    middleware_demo();
}

// ---------------------------------------------------------------------------
// 1. ลำดับชั้น Fn -> FnMut -> FnOnce
// ---------------------------------------------------------------------------
// กฎการออกแบบ API:
// - ฝั่ง **รับ** closure: รับให้ *กว้าง* ที่สุดเท่าที่เป็นไปได้ (ถ้าเรียกครั้งเดียวรับ `FnOnce`,
//   ถ้าเรียกใน loop รับ `FnMut`, ถ้าต้องแชร์เรียกพร้อมกันหลาย thread รับ `Fn + Send + Sync`)
// - ฝั่ง **คืน** closure: คืนให้ *เจาะจง* ที่สุด (ถ้าไม่ mutate state คืน `impl Fn`)

fn call_once<F: FnOnce() -> String>(f: F) -> String {
    f()
}

fn call_twice<F: FnMut(i32) -> i32>(mut f: F, x: i32) -> i32 {
    let first = f(x);
    f(first)
}

fn call_shared<F: Fn(i32) -> i32>(f: &F, values: &[i32]) -> Vec<i32> {
    values.iter().map(|&v| f(v)).collect()
}

fn fn_hierarchy_demo() {
    // 1) FnOnce: consume ตัวแปร `owned` ออกไปข้างนอก -> เรียกได้แค่ครั้งเดียว!
    let owned = String::from("ย้าย ownership ออกไปแล้ว");
    let consume_closure = move || {
        // drop หรือ return owned ออกไป -> implement แค่ FnOnce เท่านั้น
        owned
    };
    println!("FnOnce  -> {}", call_once(consume_closure));

    // 2) FnMut: แก้ไขตัวแปรที่ capture -> implement FnMut + FnOnce (แต่ไม่ใช่ Fn)
    let mut running_offset = 0;
    let accum = |x: i32| {
        running_offset += 10;
        x + running_offset
    };
    let out = call_twice(accum, 5); // รอบแรก: 5+10=15, รอบสอง: 15+20=35
    println!("FnMut   -> {out}, final offset = {running_offset}");

    // 3) Fn: อ่านอย่างเดียว -> implement ทั้ง Fn, FnMut, และ FnOnce
    let factor = 3;
    let multiply = |x: i32| x * factor;
    println!("Fn      -> {:?}", call_shared(&multiply, &[1, 2, 3]));
    // สังเกตว่า closure ที่เป็น Fn สามารถส่งเข้า call_twice (FnMut) ได้ด้วย!
    println!("Fn as FnMut -> {}", call_twice(multiply, 2)); // (2*3)*3 = 18
}

// ---------------------------------------------------------------------------
// 2. Disjoint Field Capturing & `move`
// ---------------------------------------------------------------------------
// ตั้งแต่ Edition 2021+, closure จะ capture *เฉพาะ field ที่ใช้จริง* ไม่ใช่ทั้ง struct!

struct Config {
    host: String,
    retries: u32,
}

fn capture_modes_demo() {
    let mut cfg = Config {
        host: "localhost".to_string(),
        retries: 3,
    };

    // closure นี้ยืมเฉพาะ `cfg.retries` แบบ &mut ไม่ได้แตะ `cfg.host`!
    let mut bump_retries = || {
        cfg.retries += 1;
    };

    // เราจึงอ่าน `cfg.host` ได้พร้อมกับที่ `bump_retries` ถือ &mut cfg.retries อยู่!
    println!("host ระหว่างที่มี closure ยืม retries: {}", cfg.host);
    bump_retries();
    println!("retries หลังเรียก closure: {}", cfg.retries);
}

// ---------------------------------------------------------------------------
// 3. Returning Closures (`impl Fn` vs `Box<dyn Fn>`)
// ---------------------------------------------------------------------------
// แต่ละ closure ใน Rust มี anonymous type เฉพาะตัวที่ไม่ซ้ำกันเลย (แม้หน้าตาเหมือนกัน!)
// - ถ้าคืน closure รูปแบบเดียว: ใช้ `-> impl Fn(...)` (zero-cost, ไม่มี heap)
// - ถ้าต้องเลือกคืน closure หลายแบบตามเงื่อนไข if/else: ใช้ `Box<dyn Fn(...)>`

fn make_adder(delta: i32) -> impl Fn(i32) -> i32 {
    move |x| x + delta
}

fn make_operation(kind: &str) -> Box<dyn Fn(i32) -> i32> {
    match kind {
        "double" => Box::new(|x| x * 2),
        "square" => Box::new(|x| x * x),
        _ => Box::new(|x| x),
    }
}

fn returning_closures_demo() {
    let add_ten = make_adder(10);
    println!("add_ten(7) = {}", add_ten(7));

    let ops = [make_operation("double"), make_operation("square")];
    for (i, op) in ops.iter().enumerate() {
        println!("op[{i}](5) = {}", op(5));
    }
}

// ---------------------------------------------------------------------------
// 4. Function Pointers (`fn(T) -> U`)
// ---------------------------------------------------------------------------
// Closure ที่ **ไม่ capture ตัวแปรภายนอกเลย** สามารถ coerce เป็น `fn(...)` pointer ได้!
// ข้อดีของ `fn`: ขนาดคงที่ (1 pointer), Copy ได้, ไม่ต้อง monomorphize และส่งผ่าน FFI ได้

fn apply_fn_ptr(f: fn(i32) -> i32, x: i32) -> i32 {
    f(x)
}

fn fn_pointer_demo() {
    let non_capturing = |x: i32| x + 100;
    println!(
        "fn pointer from non-capturing closure: {}",
        apply_fn_ptr(non_capturing, 5)
    );

    // นอกจากนี้ tuple struct constructor และ enum variant ก็เป็น `fn` เช่นกัน!
    #[derive(Debug, PartialEq)]
    struct Wrapper(i32);
    let wrapped: Vec<Wrapper> = (1..=3).map(Wrapper).collect();
    println!("สร้าง Wrapper ด้วย constructor fn: {wrapped:?}");
}

// ---------------------------------------------------------------------------
// 5. Higher-Order Combinators (Middleware / Pipeline Pattern)
// ---------------------------------------------------------------------------
// การซ้อนฟังก์ชัน (function composition) แบบ zero-cost ด้วย generics

fn compose<A, B, C, F, G>(f: F, g: G) -> impl Fn(A) -> C
where
    F: Fn(A) -> B,
    G: Fn(B) -> C,
{
    move |x| g(f(x))
}

fn with_retry<T, E, F>(max_attempts: usize, mut operation: F) -> Result<T, E>
where
    F: FnMut(usize) -> Result<T, E>,
{
    assert!(max_attempts > 0);
    let mut attempt = 1;
    loop {
        match operation(attempt) {
            Ok(val) => return Ok(val),
            Err(err) if attempt >= max_attempts => return Err(err),
            Err(_) => attempt += 1,
        }
    }
}

fn middleware_demo() {
    let trim_and_len = compose(|s: &str| s.trim(), |s: &str| s.len());
    println!("trim_and_len('  rust  ') = {}", trim_and_len("  rust  "));

    let mut failures_left = 2;
    let res = with_retry(4, |attempt| {
        if failures_left > 0 {
            failures_left -= 1;
            println!("  attempt #{attempt} ล้มเหลว -> ลองใหม่");
            Err("temporary error")
        } else {
            Ok(format!("สำเร็จในครั้งที่ {attempt}"))
        }
    });
    println!("ผลลัพธ์ retry: {res:?}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compose() {
        let pipeline = compose(|x: i32| x + 1, |x: i32| x * 10);
        assert_eq!(pipeline(4), 50);
    }

    #[test]
    fn test_with_retry_succeeds_and_fails() {
        let ok: Result<usize, &str> = with_retry(3, |n| if n == 3 { Ok(n) } else { Err("nope") });
        assert_eq!(ok, Ok(3));

        let err: Result<usize, &str> = with_retry(2, |_| Err("always fail"));
        assert_eq!(err, Err("always fail"));
    }

    #[test]
    fn test_returning_closures() {
        let add5 = make_adder(5);
        assert_eq!(add5(10), 15);
        assert_eq!(make_operation("square")(6), 36);
    }
}
