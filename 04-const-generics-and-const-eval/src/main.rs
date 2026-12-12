// บทที่ 04: Const Generics และ Compile-Time Evaluation (`const fn`)
//
// นอกจาก Generic ของ Type (`<T>`) และ Lifetime (`<'a>`) แล้ว
// Rust ยังมี **Const Generics** (`<const N: usize>`) ที่ทำให้ "ค่าคงที่" เป็นส่วนหนึ่งของ Type!
//
// ในบทนี้เราจะได้เรียนรู้:
// 1. Const Generics พื้นฐาน — สร้าง fixed-capacity Ring Buffer บน stack (ไม่ใช้ Heap!)
// 2. Type-Safe Matrix Multiplication — ตรวจมิติเมทริกซ์ `(R x K) * (K x C) -> (R x C)` ตอน compile!
// 3. `const fn` & Lookup Tables — คำนวณ CRC/ตารางค่าคงที่ล่วงหน้าตั้งแต่ตอน compile
// 4. Inline `const { ... }` block สำหรับ Compile-Time Assertions (Rust 1.79+)

fn main() {
    println!("=== 1. Stack-Allocated RingBuffer<T, const N: usize> ===");
    ring_buffer_demo();

    println!("\n=== 2. Compile-Time Checked Matrix<R, C> ===");
    matrix_demo();

    println!("\n=== 3. const fn & Compile-Time Lookup Table ===");
    const_eval_demo();

    println!("\n=== 4. Compile-Time Assertions ด้วย `const {{ ... }}` ===");
    const_assert_demo();
}

// ---------------------------------------------------------------------------
// 1. Stack-Allocated Fixed-Capacity Ring Buffer
// ---------------------------------------------------------------------------
// เหมาะกับ embedded systems, game engine หรือ hot path ที่ห้าม heap allocation

#[derive(Debug)]
struct RingBuffer<T, const N: usize> {
    buf: [Option<T>; N],
    head: usize,
    tail: usize,
    len: usize,
}

impl<T, const N: usize> RingBuffer<T, N> {
    fn new() -> Self {
        // Inline `const` assertion: ถ้ามีใครสร้าง RingBuffer<i32, 0> จะ fail ตอน compile!
        const { assert!(N > 0, "RingBuffer capacity N ต้องมากกว่า 0") };
        Self {
            buf: std::array::from_fn(|_| None),
            head: 0,
            tail: 0,
            len: 0,
        }
    }

    fn push(&mut self, value: T) -> Result<(), T> {
        if self.len == N {
            return Err(value); // เต็มแล้ว คืน ownership กลับไปให้ผู้เรียก
        }
        self.buf[self.tail] = Some(value);
        self.tail = (self.tail + 1) % N;
        self.len += 1;
        Ok(())
    }

    fn pop(&mut self) -> Option<T> {
        if self.len == 0 {
            return None;
        }
        let item = self.buf[self.head].take();
        self.head = (self.head + 1) % N;
        self.len -= 1;
        item
    }

    fn len(&self) -> usize {
        self.len
    }

    const fn capacity(&self) -> usize {
        N
    }
}

fn ring_buffer_demo() {
    let mut rb = RingBuffer::<&str, 3>::new();
    println!(
        "ความจุของ RingBuffer: {} (len เริ่มต้น = {})",
        rb.capacity(),
        rb.len()
    );
    rb.push("A").unwrap();
    rb.push("B").unwrap();
    rb.push("C").unwrap();
    assert_eq!(rb.push("D"), Err("D")); // เต็ม!

    println!("pop -> {:?}", rb.pop());
    rb.push("D").unwrap(); // วนกลับมาเขียนช่อง 0 ได้แล้ว
    while let Some(v) = rb.pop() {
        println!("pop -> {v}");
    }
}

// ---------------------------------------------------------------------------
// 2. Type-Safe Matrix Multiplication ด้วย Const Generics
// ---------------------------------------------------------------------------
// มิติของ Matrix อยู่ใน Type เลย! ถ้าคูณ Matrix<2, 3> กับ Matrix<2, 2> จะ compile ไม่ผ่าน!

#[derive(Debug, PartialEq)]
struct Matrix<const ROWS: usize, const COLS: usize> {
    data: [[f64; COLS]; ROWS],
}

impl<const R: usize, const C: usize> Matrix<R, C> {
    const fn new(data: [[f64; C]; R]) -> Self {
        Self { data }
    }

    // คูณเมทริกซ์ (R x C) * (C x P) -> (R x P)
    // สังเกตว่า `C` ต้องตรงกันเป๊ะ ไม่งั้น compiler ไม่ให้ผ่าน!
    fn mul<const P: usize>(&self, rhs: &Matrix<C, P>) -> Matrix<R, P> {
        let mut out = [[0.0; P]; R];
        for (i, out_row) in out.iter_mut().enumerate() {
            for (j, cell) in out_row.iter_mut().enumerate() {
                let mut sum = 0.0;
                for k in 0..C {
                    sum += self.data[i][k] * rhs.data[k][j];
                }
                *cell = sum;
            }
        }
        Matrix { data: out }
    }

    fn transpose(&self) -> Matrix<C, R> {
        let data = std::array::from_fn(|j| std::array::from_fn(|i| self.data[i][j]));
        Matrix { data }
    }
}

fn matrix_demo() {
    let a = Matrix::<2, 3>::new([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]);
    let b = Matrix::<3, 2>::new([[7.0, 8.0], [9.0, 10.0], [11.0, 12.0]]);

    // ผลลัพธ์ได้ Matrix<2, 2> โดยอัตโนมัติ
    let c = a.mul(&b);
    println!("(2x3) * (3x2) = {:?}", c.data);
    println!("transpose(a)  = {:?}", a.transpose().data);
    // a.mul(&c); // ❌ Compile Error! expected Matrix<3, _>, found Matrix<2, 2>
}

// ---------------------------------------------------------------------------
// 3. `const fn` & Compile-Time Lookup Table
// ---------------------------------------------------------------------------
// คำนวณตาราง Fibonacci หรือตาราง CRC8 ล่วงหน้าตั้งแต่ตอน compile
// ตอน runtime แค่อ่านจาก binary (RODATA) ในเวลา O(1)!

const fn build_squares<const N: usize>() -> [u64; N] {
    let mut table = [0u64; N];
    let mut i = 0;
    while i < N {
        table[i] = (i as u64) * (i as u64);
        i += 1;
    }
    table
}

// ถูกคำนวณเสร็จสิ้นตั้งแต่ตอน compile!
const SQUARES_16: [u64; 16] = build_squares();

const fn fnv1a_hash(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(0x100000001b3);
        i += 1;
    }
    hash
}

// ใช้ const fn hash ชื่อ command ไว้ตอน compile แล้ว match เป็น integer ตอน runtime!
const CMD_PING: u64 = fnv1a_hash(b"PING");
const CMD_QUIT: u64 = fnv1a_hash(b"QUIT");

fn const_eval_demo() {
    println!("SQUARES_16[12] (คำนวณตอน compile) = {}", SQUARES_16[12]);

    for input in ["PING", "QUIT", "OTHER"] {
        let action = match fnv1a_hash(input.as_bytes()) {
            CMD_PING => "ตอบ PONG!",
            CMD_QUIT => "ปิดการเชื่อมต่อ",
            _ => "ไม่รู้จักคำสั่ง",
        };
        println!("command '{input}' -> {action}");
    }
}

// ---------------------------------------------------------------------------
// 4. Compile-Time Assertions ด้วย `const { ... }`
// ---------------------------------------------------------------------------
// ตรวจสอบเงื่อนไขของ const generic เช่น ต้องเป็น power of two ตั้งแต่ตอน compile

struct PowerOfTwoBuffer<const N: usize>([u8; N]);

impl<const N: usize> PowerOfTwoBuffer<N> {
    fn new() -> Self {
        const {
            assert!(
                N.is_power_of_two(),
                "ขนาด buffer N ต้องเป็นเลขยกกำลังของ 2 เท่านั้น"
            );
        }
        Self([0; N])
    }

    // เพราะ N เป็น power of two จึงใช้ bitwise AND แทน `%` ได้เร็วกว่ามาก!
    fn index_wrapped(&self, idx: usize) -> u8 {
        self.0[idx & (N - 1)]
    }
}

fn const_assert_demo() {
    let buf = PowerOfTwoBuffer::<64>::new();
    println!(
        "PowerOfTwoBuffer<64> index 130 -> {}",
        buf.index_wrapped(130)
    );
    // let bad = PowerOfTwoBuffer::<50>::new(); // ❌ Compile Error! assertion failed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ring_buffer_wraparound() {
        let mut rb = RingBuffer::<i32, 2>::new();
        assert_eq!(rb.len(), 0);
        assert!(rb.push(10).is_ok());
        assert!(rb.push(20).is_ok());
        assert_eq!(rb.push(30), Err(30));
        assert_eq!(rb.pop(), Some(10));
        assert!(rb.push(30).is_ok());
        assert_eq!(rb.pop(), Some(20));
        assert_eq!(rb.pop(), Some(30));
        assert_eq!(rb.pop(), None);
    }

    #[test]
    fn test_matrix_mul() {
        let a = Matrix::new([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]);
        let b = Matrix::new([[7.0, 8.0], [9.0, 10.0], [11.0, 12.0]]);
        let c = a.mul(&b);
        assert_eq!(c, Matrix::new([[58.0, 64.0], [139.0, 154.0]]));
    }

    #[test]
    fn test_const_squares_and_hash() {
        assert_eq!(SQUARES_16[0], 0);
        assert_eq!(SQUARES_16[15], 225);
        assert_ne!(CMD_PING, CMD_QUIT);
        assert_eq!(fnv1a_hash(b"PING"), CMD_PING);
    }
}
