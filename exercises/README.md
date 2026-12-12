# Exercises - แบบฝึกหัด Rust Advance (12 ข้อ)

แบบฝึกหัดสไตล์ Rustlings สำหรับฝึกทักษะ Rust ระดับ Advance ด้วยตัวเอง (ต่อยอดจาก `Rust-101/exercises`)

## วิธีใช้

1. เปิด [`src/lib.rs`](src/lib.rs) — จะเห็นฟังก์ชันและโครงสร้างข้อมูล 12 ข้อที่มี `todo!()` อยู่
2. แทนที่ `todo!()` ด้วยโค้ดของคุณ
3. รัน `cargo test` เพื่อตรวจว่าผ่านกี่ข้อ

```bash
cd exercises
cargo test

# หรือรันทีละข้อ เช่น ข้อ 7
cargo test ex07
```

## เป้าหมาย

ทำให้ test ทุกข้อใน [`tests/exercises.rs`](tests/exercises.rs) ผ่านทั้งหมด (และถ้าทำข้อ 9, 11 แนะนำลองรัน `cargo +nightly miri test` ตรวจ UB ด้วย!)

## โจทย์ทั้งหมด

| ข้อ | หัวข้อ | บทที่เกี่ยวข้อง |
| --- | --- | --- |
| 1 | Zero-Copy Key-Value Split (`&'a str`) | 01, 07 |
| 2 | Generic Associated Types (GATs) — `PeekableLender` | 02 |
| 3 | Type-State Pattern (`Draft` -> `Published`) | 03 |
| 4 | Const Generics (`FixedStack<T, const N: usize>`) | 04 |
| 5 | Higher-Order Closure Combinator (`compose`) | 05 |
| 6 | Custom Iterator (`Fibonacci`) | 06 |
| 7 | `Cow<'a, str>` Zero-Copy Normalizer | 07 |
| 8 | Interior Mutability Memoization (`RefCell`) | 09 |
| 9 | Safe Wrapper over Raw Pointers (`swap_indices`) | 10 |
| 10 | Scoped Threads Parallel Sum (`thread::scope`) | 14 |
| 11 | Lock-Free `AtomicMax` (CAS / Atomics) | 15 |
| 12 | Custom `Future` + `Waker` (`CountdownFuture`) | 18 |

## ติดอยู่?

- อ่านคำใบ้ในคอมเมนต์ของแต่ละข้อใน [`src/lib.rs`](src/lib.rs)
- กลับไปดูตัวอย่างในบทที่เกี่ยวข้องใน [README หลัก](../README.md)
- เปิดดูเฉลยพร้อมคำอธิบายใน [SOLUTIONS.md](SOLUTIONS.md) (ลองคิดเองก่อนเปิดนะครับ!)
