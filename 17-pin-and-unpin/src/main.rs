// บทที่ 17: `Pin<P>` และ `Unpin` — ทำไม Async Rust ถึงต้อง "ปักหมุด" หน่วยความจำ
//
// ปัญหาต้นตอ: ใน Rust การ move ค่า (เช่น `std::mem::swap`) คือการ `memcpy` ย้ายตำแหน่งใน RAM!
// ถ้า struct มี **self-reference** (field ชี้กลับไปหาอีก field หนึ่งในตัวมันเอง — ซึ่งเป็นสิ่งที่
// state machine ของ `async fn` สร้างขึ้นเมื่อคุณถือ `&local_var` ข้าม `.await`!)
// การ move struct นั้นจะทำให้ pointer ชี้ไปยัง address เก่าที่ตายไปแล้ว -> Dangling Pointer / UB!
//
// ทางออกของ Rust: **`Pin<P>`** + **`Unpin`**
// - `Pin<P>` ห่อ pointer (เช่น `Pin<&mut T>`, `Pin<Box<T>>`) เพื่อทำสัญญาว่า:
//   "ถ้า `T: !Unpin` จะไม่มีใครได้รับ `&mut T` ธรรมดาออกไปใช้ `mem::swap` / move ได้เลย จนกว่าจะ Drop!"
// - `Unpin` คือ auto-trait ที่ type ปกติเกือบทั้งหมด (`i32`, `String`, `Vec`) implement อยู่แล้ว
//   แปลว่า "ย้ายฉันใน RAM ได้ปลอดภัย แม้จะอยู่ใน `Pin`"
// - ถ้าอยากทำให้ type เป็น `!Unpin` (ห้ามย้ายหลังถูก pin) ให้ใส่ field `PhantomPinned`!
//
// ในบทนี้เราจะได้เรียนรู้:
// 1. Self-Referential Struct ที่ปลอดภัยด้วย `Pin<Box<Self>>` + `PhantomPinned`
// 2. Stack Pinning ด้วย `std::pin::pin!` (ไม่ต้อง allocate Heap!)
// 3. `Unpin` vs `!Unpin` — ทำไม `Pin<&mut i32>` ถึงดึง `&mut i32` ออกมาได้เลย
// 4. Pin Projection (การเข้าถึง field ภายใน struct ที่ถูก pin อย่างถูกต้องตามกฎ)

use std::marker::PhantomPinned;
use std::pin::{Pin, pin};
use std::ptr::NonNull;

fn main() {
    println!("=== 1. Self-Referential Struct ด้วย Pin<Box<T>> + PhantomPinned ===");
    heap_pin_demo();

    println!("\n=== 2. Stack Pinning ด้วย std::pin::pin! (Zero Heap Allocation) ===");
    stack_pin_demo();

    println!("\n=== 3. Unpin vs !Unpin ===");
    unpin_demo();

    println!("\n=== 4. Pin Projection (Structural vs Non-Structural Fields) ===");
    pin_projection_demo();
}

// ---------------------------------------------------------------------------
// 1. Self-Referential Struct ที่ปลอดภัยด้วย `Pin<Box<Self>>`
// ---------------------------------------------------------------------------
// `data` อยู่ที่ address หนึ่ง และ `self_ptr` ชี้ไปยัง `data` ของ struct ตัวเอง!
// เรา *ห้าม* สร้าง `self_ptr` ก่อนที่จะ `Box::pin(...)` เพราะการย้ายเข้า Box จะเปลี่ยน address!

struct SelfReferential {
    data: String,
    // ชี้กลับไปยัง `self.data` ของ instance ตัวเอง
    // ใช้ `Option<NonNull<String>>` เพื่อไม่ให้เป็น dangling ก่อน init
    self_ptr: Option<NonNull<String>>,
    // ทำให้ SelfReferential เป็น `!Unpin` -> หลังถูก Pin จะดึง `&mut Self` ออกมาไม่ได้!
    _pin: PhantomPinned,
}

impl SelfReferential {
    fn new(text: impl Into<String>) -> Pin<Box<Self>> {
        let mut boxed = Box::pin(Self {
            data: text.into(),
            self_ptr: None,
            _pin: PhantomPinned,
        });

        // ตอนนี้ struct อยู่บน Heap อย่างถาวรแล้ว (จะไม่ย้าย address อีกจนกว่าจะ drop!)
        let ptr_to_data = NonNull::from(&boxed.data);
        // SAFETY: เราแค่เขียนค่าลง `self_ptr` โดยไม่ได้ย้าย `SelfReferential` ออกจากตำแหน่งเดิม
        unsafe {
            let mut_ref = Pin::get_unchecked_mut(boxed.as_mut());
            mut_ref.self_ptr = Some(ptr_to_data);
        }
        boxed
    }

    fn data(self: Pin<&Self>) -> &str {
        &self.get_ref().data
    }

    fn data_via_self_ptr(self: Pin<&Self>) -> &str {
        let ptr = self
            .get_ref()
            .self_ptr
            .expect("new() ตั้งค่า self_ptr แล้วเสมอ");
        // SAFETY: `SelfReferential` ถูก pin ตั้งแต่วินาทีที่ตั้ง `self_ptr`
        // จึงไม่เคยถูก move ใน RAM และ `self.data` ยังมีชีวิตอยู่ตราบเท่าที่ `self` ยังมีชีวิต
        unsafe { ptr.as_ref().as_str() }
    }
}

fn heap_pin_demo() {
    let a = SelfReferential::new("ข้อมูลของ A");
    let b = SelfReferential::new("ข้อมูลของ B");

    println!(
        "a.data = '{}' | ผ่าน self_ptr = '{}'",
        a.as_ref().data(),
        a.as_ref().data_via_self_ptr()
    );
    println!(
        "b.data = '{}' | ผ่าน self_ptr = '{}'",
        b.as_ref().data(),
        b.as_ref().data_via_self_ptr()
    );

    // ถ้าลอง `std::mem::swap(&mut *a, &mut *b)` -> ❌ Compile Error!
    // เพราะ `SelfReferential: !Unpin`, `Pin<Box<SelfReferential>>` จึงไม่ implement `DerefMut`!
    println!("(Pin ป้องกัน mem::swap บนข้อมูลข้างในได้ตั้งแต่ compile time!)");
}

// ---------------------------------------------------------------------------
// 2. Stack Pinning ด้วย `std::pin::pin!` (Rust 1.68+)
// ---------------------------------------------------------------------------
// ไม่ต้องใช้ `Box::pin` ให้เปลือง heap! `pin!(value)` ซ่อนเจ้าของเดิมไว้ใน anonymous scope
// แล้วคืน `Pin<&mut T>` ที่ปลอดภัย 100% ออกมาให้ใช้ใน stack frame ปัจจุบัน

struct StackPinnedState {
    label: &'static str,
    step: u32,
    _pin: PhantomPinned,
}

impl StackPinnedState {
    fn advance(self: Pin<&mut Self>) -> u32 {
        // SAFETY: เราแก้ไขแค่ field `step: u32` โดยไม่ได้ย้าย `StackPinnedState`
        let this = unsafe { self.get_unchecked_mut() };
        this.step += 1;
        this.step
    }
}

fn stack_pin_demo() {
    // `pin!` ปักหมุดลงบน stack โดยไม่ allocate heap เลย!
    let mut state = pin!(StackPinnedState {
        label: "on-stack",
        step: 0,
        _pin: PhantomPinned,
    });

    let step1 = state.as_mut().advance();
    println!("stack pinned '{}' -> step {step1}", state.label);
    let step2 = state.as_mut().advance();
    println!("stack pinned '{}' -> step {step2}", state.label);
}

// ---------------------------------------------------------------------------
// 3. `Unpin` vs `!Unpin`
// ---------------------------------------------------------------------------
// ถ้า `T: Unpin` (เช่น `i32`, `String`) `Pin<&mut T>` ยอมให้เรียก `.get_mut()` ได้แบบ safe!

fn unpin_demo() {
    let mut x = 10_i32;
    let mut y = 20_i32;
    let px: Pin<&mut i32> = Pin::new(&mut x);
    let py: Pin<&mut i32> = Pin::new(&mut y);

    // ผ่านเพราะ i32: Unpin!
    std::mem::swap(px.get_mut(), py.get_mut());
    println!("หลัง swap Pin<&mut i32> (Unpin): x={x}, y={y}");
}

// ---------------------------------------------------------------------------
// 4. Pin Projection (Wrapper ที่มีทั้ง field ที่ต้อง Pin และ field ที่ไม่ต้อง Pin)
// ---------------------------------------------------------------------------
// เวลาเขียน combinator ของ `Future` (เช่น `Map<Fut, F>` หรือ `Timeout<Fut>`):
// - field `inner: F` -> **Structural Pinning** (ต้องได้ `Pin<&mut F>` เพื่อเรียก `.poll()`)
// - field `count: usize` -> **Non-Structural** (เข้าถึงเป็น `&mut usize` ธรรมดาได้)
// หมายเหตุ: ในงาน production นิยมใช้ crate `pin-project-lite` เพื่อ generate projection แบบ safe 100%

struct CountingWrapper<T> {
    inner: T,     // structural: pin ตาม wrapper
    polls: usize, // non-structural: ไม่ต้อง pin
}

impl<T> CountingWrapper<T> {
    fn project(self: Pin<&mut Self>) -> (Pin<&mut T>, &mut usize) {
        // SAFETY:
        // 1. เราไม่เคยย้าย `inner` ออกจาก `self` (ทั้งที่นี่และใน Drop)
        // 2. `CountingWrapper` ไม่ implement `Unpin` เองแบบผิดกฎ (Unpin เฉพาะเมื่อ T: Unpin)
        // 3. คืน `Pin<&mut T>` สำหรับ `inner` และ `&mut usize` สำหรับ `polls` (ไม่ซ้อนทับกัน)
        unsafe {
            let this = self.get_unchecked_mut();
            (Pin::new_unchecked(&mut this.inner), &mut this.polls)
        }
    }
}

fn pin_projection_demo() {
    let mut wrapped = pin!(CountingWrapper {
        inner: StackPinnedState {
            label: "projected",
            step: 0,
            _pin: PhantomPinned,
        },
        polls: 0,
    });

    for _ in 0..3 {
        let (inner_pin, polls) = wrapped.as_mut().project();
        *polls += 1;
        let step = inner_pin.advance();
        println!("project call: polls={polls}, inner.step={step}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_self_referential_stays_valid() {
        let s = SelfReferential::new("hello pin");
        assert_eq!(s.as_ref().data(), "hello pin");
        assert_eq!(s.as_ref().data_via_self_ptr(), "hello pin");
    }

    #[test]
    fn test_stack_pin_and_projection() {
        let mut w = pin!(CountingWrapper {
            inner: StackPinnedState {
                label: "t",
                step: 10,
                _pin: PhantomPinned,
            },
            polls: 0,
        });
        let (inner, polls) = w.as_mut().project();
        *polls += 1;
        assert_eq!(inner.advance(), 11);
        assert_eq!(*polls, 1);
    }
}
