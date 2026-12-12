// แบบฝึกหัด Rust Advance 12 ข้อ
//
// วิธีทำ: แทนที่ `todo!()` ด้วยโค้ดของคุณ แล้วรัน `cargo test` ในโฟลเดอร์ `exercises/`
// ถ้าผ่านทุก test = สำเร็จ! ถ้าติดค่อยดู SOLUTIONS.md ภายหลัง

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::atomic::AtomicU64;
use std::task::{Context, Poll};

// ============================================================
// ข้อ 1 - Zero-Copy Key-Value Split (Lifetimes & Borrowing)
// บท: 01, 07
// ใบ้: แยก "key = value" ด้วย `split_once('=')`, trim ทั้งสองฝั่ง
//      ถ้าไม่มี '=' หรือ key ว่างหลัง trim ให้คืน None
//      ห้าม allocate String ใหม่ (คืน slice ที่ยืมจาก `line` ตรง ๆ)
// ============================================================
pub fn ex01_split_kv(line: &str) -> Option<(&str, &str)> {
    let _ = line;
    todo!("ใช้ split_once('=') + trim() แบบ zero-copy")
}

// ============================================================
// ข้อ 2 - Generic Associated Types (GATs)
// บท: 02
// ใบ้: implement `WindowLender` ให้ `PairWindows<'data, T>`
//      คืนทีละคู่ `&'a [T]` ขนาด 2 ตัวแบบเลื่อนทีละ 1 ช่อง:
//      [1, 2, 3, 4] -> [1, 2], [2, 3], [3, 4], None
// ============================================================
pub trait WindowLender {
    type Window<'a>
    where
        Self: 'a;

    fn next_window(&mut self) -> Option<Self::Window<'_>>;
}

pub struct PairWindows<'data, T> {
    data: &'data [T],
    pos: usize,
}

impl<'data, T> PairWindows<'data, T> {
    pub fn new(data: &'data [T]) -> Self {
        Self { data, pos: 0 }
    }
}

impl<T> WindowLender for PairWindows<'_, T> {
    type Window<'a>
        = &'a [T]
    where
        Self: 'a;

    fn next_window(&mut self) -> Option<Self::Window<'_>> {
        let _ = (self.data.len(), self.pos);
        todo!("คืน slice ขนาด 2 ตัวตั้งแต่ pos..pos+2 แล้วเลื่อน pos ทีละ 1")
    }
}

// ============================================================
// ข้อ 3 - Type-State Pattern (Compile-Time State Machine)
// บท: 03
// ใบ้: - `Document<Draft>::new(title)` สร้างเอกสารสถานะ Draft
//      - `Document<Draft>::set_body(&mut self, body)` แก้เนื้อหาได้
//      - `Document<Draft>::publish(self)` เปลี่ยนเป็น `Document<Published>`
//        (คืน Err ถ้า title หรือ body ว่างหลัง trim)
//      - `Document<Published>::render(&self)` คืน "# {title}\n{body}"
// ============================================================
pub struct Draft;
pub struct Published;

pub struct Document<State> {
    title: String,
    body: String,
    _state: PhantomData<State>,
}

impl Document<Draft> {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            body: String::new(),
            _state: PhantomData,
        }
    }

    pub fn set_body(&mut self, body: impl Into<String>) {
        self.body = body.into();
    }

    pub fn publish(self) -> Result<Document<Published>, &'static str> {
        let _ = (&self.title, &self.body);
        todo!("ตรวจว่า title และ body ไม่ว่าง แล้วคืน Ok(Document<Published>)")
    }
}

impl Document<Published> {
    pub fn render(&self) -> String {
        let _ = (&self.title, &self.body);
        todo!("คืน format!(\"# {{}}\\n{{}}\", self.title, self.body)")
    }
}

// ============================================================
// ข้อ 4 - Const Generics: Stack-Allocated FixedStack<T, N>
// บท: 04
// ใบ้: เก็บข้อมูลบน stack ด้วย `[Option<T>; N]` และ `len: usize`
//      - `push`: ถ้าเต็มคืน `Err(val)` ถ้าไม่เต็มเก็บที่ `buf[len]` แล้วเพิ่ม `len`
//      - `pop`: ถ้าว่างคืน `None` ถ้าไม่ว่างลด `len` แล้ว `.take()` ค่าออกมา
// ============================================================
pub struct FixedStack<T, const N: usize> {
    buf: [Option<T>; N],
    len: usize,
}

impl<T, const N: usize> FixedStack<T, N> {
    pub fn new() -> Self {
        Self {
            buf: std::array::from_fn(|_| None),
            len: 0,
        }
    }

    pub fn push(&mut self, value: T) -> Result<(), T> {
        let _ = (&mut self.buf, self.len, &value);
        todo!("push ลง stack หรือคืน Err(value) ถ้าเต็ม")
    }

    pub fn pop(&mut self) -> Option<T> {
        let _ = (&mut self.buf, self.len);
        todo!("pop ค่าบนสุดออกด้วย Option::take()")
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl<T, const N: usize> Default for FixedStack<T, N> {
    fn default() -> Self {
        Self::new()
    }
}

// ============================================================
// ข้อ 5 - Higher-Order Closure Combinator (`compose`)
// บท: 05
// ใบ้: คืน closure ใหม่ที่เรียก `f(x)` ก่อน แล้วส่งผลลัพธ์เข้า `g(...)`
//      ต้องใช้ `move` เพื่อโอน ownership ของ f และ g เข้าไปใน closure ที่คืน
// ============================================================
pub fn ex05_compose<A, B, C, F, G>(f: F, g: G) -> impl Fn(A) -> C
where
    F: Fn(A) -> B,
    G: Fn(B) -> C,
{
    let _ = (f, g);
    move |_x: A| todo!("เรียก g(f(x))")
}

// ============================================================
// ข้อ 6 - Custom Iterator (`Fibonacci`)
// บท: 06
// ใบ้: คืนลำดับ 0, 1, 1, 2, 3, 5, 8, ...
//      ใช้ `checked_add` เพื่อหยุดคืน `None` อย่างปลอดภัยเมื่อใกล้ overflow u64
// ============================================================
pub struct Fibonacci {
    curr: Option<u64>,
    next: Option<u64>,
}

impl Fibonacci {
    pub fn new() -> Self {
        Self {
            curr: Some(0),
            next: Some(1),
        }
    }
}

impl Default for Fibonacci {
    fn default() -> Self {
        Self::new()
    }
}

impl Iterator for Fibonacci {
    type Item = u64;

    fn next(&mut self) -> Option<Self::Item> {
        let _ = (self.curr, self.next);
        todo!("คืนค่า curr แล้วเลื่อน (curr, next) -> (next, curr.checked_add(next))")
    }
}

// ============================================================
// ข้อ 7 - `Cow<'a, str>` Zero-Copy Sanitizer
// บท: 07
// ใบ้: แปลงช่องว่างติดกันหลายตัว ("  ") ให้เหลือช่องว่างเดียว (" ")
//      สำคัญมาก: ถ้า `input` **ไม่มี** ช่องว่างซ้ำเลย (`!input.contains("  ")`)
//      ต้องคืน `Cow::Borrowed(input)` (0 heap allocation!)
//      ถ้ามีช่องว่างซ้ำ ค่อยสร้าง String ใหม่แล้วคืน `Cow::Owned(...)`
// ============================================================
pub fn ex07_collapse_spaces(input: &str) -> Cow<'_, str> {
    let _ = input;
    todo!("ตรวจ fast path คืน Cow::Borrowed ถ้าไม่มีช่องว่างซ้ำ")
}

// ============================================================
// ข้อ 8 - Interior Mutability Memoization (`RefCell` + `Cell`)
// บท: 09
// ใบ้: `square(&self, n: i32) -> i32` รับ `&self` (immutable!)
//      - ถ้า `n` มีอยู่ใน cache แล้ว -> เพิ่ม `hits` ขึ้น 1 แล้วคืนค่าจาก cache
//      - ถ้ายังไม่มี -> คำนวณ `n * n`, เก็บลง cache, แล้วคืนค่า
// ============================================================
pub struct MemoSquare {
    cache: RefCell<HashMap<i32, i32>>,
    hits: Cell<usize>,
}

impl MemoSquare {
    pub fn new() -> Self {
        Self {
            cache: RefCell::new(HashMap::new()),
            hits: Cell::new(0),
        }
    }

    pub fn square(&self, n: i32) -> i32 {
        let _ = (&self.cache, &self.hits, n);
        todo!("ตรวจ cache ด้วย borrow()/borrow_mut() และอัปเดต hits")
    }

    pub fn hits(&self) -> usize {
        self.hits.get()
    }
}

impl Default for MemoSquare {
    fn default() -> Self {
        Self::new()
    }
}

// ============================================================
// ข้อ 9 - Safe Wrapper over Raw Pointers (`ex09_swap_pair`)
// บท: 10
// ใบ้: สลับสมาชิกที่ตำแหน่ง `i` และ `j` ของ `slice` โดยใช้ `std::ptr::swap`
//      - ถ้า `i >= slice.len()` หรือ `j >= slice.len()` ให้คืน `Err("index out of bounds")`
//      - ถ้า `i == j` ไม่ต้องทำอะไร คืน `Ok(())` ทันที
//      - ใช้ `unsafe { std::ptr::swap(ptr.add(i), ptr.add(j)) }` พร้อมเขียน `// SAFETY:`
// ============================================================
pub fn ex09_swap_pair<T>(slice: &mut [T], i: usize, j: usize) -> Result<(), &'static str> {
    let _ = (slice, i, j);
    todo!("ตรวจขอบเขตและใช้ ptr::swap อย่างปลอดภัย")
}

// ============================================================
// ข้อ 10 - Scoped Threads Parallel Sum (`std::thread::scope`)
// บท: 14
// ใบ้: แบ่ง `nums` ออกเป็นส่วน ๆ ตาม `workers` (ขั้นต่ำ 1) ด้วย `.chunks(...)`
//      แล้วใช้ `std::thread::scope` ให้แต่ละ thread หาผลรวมย่อยแล้วนำมารวมกัน
//      (ไม่ต้อง clone Vec และไม่ต้องใช้ Arc!)
// ============================================================
pub fn ex10_parallel_sum(nums: &[i64], workers: usize) -> i64 {
    let _ = (nums, workers);
    todo!("ใช้ std::thread::scope + chunks หาผลรวมแบบ parallel")
}

// ============================================================
// ข้อ 11 - Lock-Free `AtomicMax` (Atomics & CAS)
// บท: 15
// ใบ้: อัปเดตค่าสูงสุดใน `AtomicU64` แบบ lock-free ด้วย `fetch_max` หรือ CAS loop
//      - `observe(&self, value: u64)` อัปเดตถ้า `value` มากกว่าค่าปัจจุบัน
//      - `get(&self) -> u64` อ่านค่าสูงสุดปัจจุบัน (ใช้ `Ordering::Acquire` หรือ `Relaxed`)
// ============================================================
pub struct AtomicMax {
    max: AtomicU64,
}

impl AtomicMax {
    pub const fn new(initial: u64) -> Self {
        Self {
            max: AtomicU64::new(initial),
        }
    }

    pub fn observe(&self, value: u64) {
        let _ = (&self.max, value);
        todo!("อัปเดตค่าสูงสุดแบบ atomic ด้วย fetch_max หรือ compare_exchange_weak")
    }

    pub fn get(&self) -> u64 {
        let _ = &self.max;
        todo!("โหลดค่าจาก self.max")
    }
}

// ============================================================
// ข้อ 12 - Custom `Future` + `Waker` (`CountdownFuture`)
// บท: 18
// ใบ้: Future นี้จะคืน `Poll::Pending` เป็นจำนวน `remaining` ครั้งแรก
//      (ทุกครั้งที่คืน Pending ต้องลด `remaining` ลง 1 และเรียก `cx.waker().wake_by_ref()`!)
//      เมื่อ `remaining == 0` ให้คืน `Poll::Ready(self.output)`
// ============================================================
pub struct CountdownFuture {
    remaining: usize,
    output: i32,
}

impl CountdownFuture {
    pub fn new(remaining_polls: usize, output: i32) -> Self {
        Self {
            remaining: remaining_polls,
            output,
        }
    }
}

impl Future for CountdownFuture {
    type Output = i32;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let _ = (self.remaining, self.output, cx);
        todo!(
            "ถ้า remaining == 0 คืน Poll::Ready(output) มิฉะนั้นลด remaining, wake_by_ref แล้วคืน Pending"
        )
    }
}
