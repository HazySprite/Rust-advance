# Rust Advance - เรียนรู้ Rust ระดับสูงสู่ Systems Programming & Production 🦀

คู่มือภาคต่อจาก [Rust-101](https://github.com/HazySprite/Rust-101) — พาคุณเจาะลึกจากระดับกลางสู่ระดับสูงด้วย **25 บทเรียน + 12 แบบฝึกหัด + 1 Capstone Project** ที่ทุกบทเขียนด้วย **Rust Edition 2024** และ **Pure Standard Library 100% (Zero External Dependencies)** เพื่อให้เห็นกลไกแท้จริงใต้ฝากระโปรง รันและเทสต์ได้ทันทีทุกเครื่อง!

## ก่อนเริ่ม

- ควรเข้าใจพื้นฐาน Ownership, Borrowing, Lifetimes, Traits, Generics, Smart Pointers และ Async พื้นฐานมาก่อน (จาก [Rust-101](https://github.com/HazySprite/Rust-101))
- อ่าน **[SETUP.md](SETUP.md)** สำหรับตั้งค่า Toolchain ระดับ Advance (`clippy`, `rustfmt`, **Miri** สำหรับตรวจ Undefined Behavior, `cargo-expand`, `flamegraph` และคำสั่ง Cargo Workspace)

## สารบัญ

### Part 1: Type System Mastery & Zero-Copy (บท 01–07)
- [01 - Advanced Lifetimes](#01---advanced-lifetimes)
- [02 - Advanced Traits and GATs](#02---advanced-traits-and-gats)
- [03 - Type-State and PhantomData](#03---type-state-and-phantomdata)
- [04 - Const Generics and Const Eval](#04---const-generics-and-const-eval)
- [05 - Closures and Fn Traits](#05---closures-and-fn-traits)
- [06 - Advanced Iterators](#06---advanced-iterators)
- [07 - Zero-Copy and Cow](#07---zero-copy-and-cow)

### Part 2: Memory Model, Interior Mutability & Unsafe Rust (บท 08–13)
- [08 - Memory Layout and repr](#08---memory-layout-and-repr)
- [09 - Interior Mutability Internals](#09---interior-mutability-internals)
- [10 - Unsafe Rust and Raw Pointers](#10---unsafe-rust-and-raw-pointers)
- [11 - Custom Smart Pointers and Drop (`MyVec<T>`)](#11---custom-smart-pointers-and-drop-myvect)
- [12 - Custom Allocators and Arenas](#12---custom-allocators-and-arenas)
- [13 - FFI and C ABI](#13---ffi-and-c-abi)

### Part 3: Concurrency, Atomics & Async Internals (บท 14–18)
- [14 - Send, Sync and Scoped Threads](#14---send-sync-and-scoped-threads)
- [15 - Atomics and Memory Ordering](#15---atomics-and-memory-ordering)
- [16 - Lock-Free Data Structures](#16---lock-free-data-structures)
- [17 - Pin and Unpin](#17---pin-and-unpin)
- [18 - Async Internals and Mini Executor](#18---async-internals-and-mini-executor)

### Part 4: Metaprogramming, Architecture & Production Engineering (บท 19–25)
- [19 - Advanced Declarative Macros](#19---advanced-declarative-macros)
- [20 - Procedural Macros](#20---procedural-macros)
- [21 - Advanced Error Architecture](#21---advanced-error-architecture)
- [22 - Trait Objects and Type Erasure](#22---trait-objects-and-type-erasure)
- [23 - Performance and Optimization](#23---performance-and-optimization)
- [24 - Advanced Testing and Verification](#24---advanced-testing-and-verification)
- [25 - Capstone Project: Concurrent Sharded KV Server](#25---capstone-project-concurrent-sharded-kv-server)

หลังอ่านครบ:
- ทำ [แบบฝึกหัดใน `exercises/`](exercises/README.md) — ฝึกเขียนเองด้วยโจทย์ระดับ Advance 12 ข้อพร้อม Test Suite & เฉลย
- ดู [Project Ideas](#project-ideas) — โปรเจค Systems & Production ต่อยอด

---

## 01 - Advanced Lifetimes

**เรื่องอะไร:** เจาะลึก Lifetimes ระดับ library — Subtyping, Variance, HRTB (`for<'a>`) และ Edition 2024 Precise Capturing (`use<...>`)

ในบทนี้เราจะได้เรียนรู้:
- Lifetime Subtyping (`'long: 'short`) และการลดรูป lifetime อย่างปลอดภัย
- การแยก Multiple Lifetimes ใน struct (`Parser<'c, 's>`) เพื่อไม่ล็อก borrow นานเกินจำเป็น
- **Variance** (Covariant vs Invariant) — เหตุผลที่ `&mut &'static str` แปลงเป็น `&mut &'short str` ไม่ได้
- **Higher-Rank Trait Bounds (HRTB: `for<'a>`)** สำหรับ closure ที่รับ reference อายุสั้นที่สร้างภายในฟังก์ชัน
- Edition 2024 Precise Capturing (`-> impl Iterator<...> + use<'a>`)

```rust
fn run_with_temp_buffer<F>(f: F) -> usize
where
    F: for<'a> Fn(&'a str) -> usize,
{
    let temp = String::from("local buffer");
    f(&temp)
}

// Edition 2024: บอก compiler ว่า iterator ที่คืนออกไป capture เฉพาะ `'a` ไม่ยืม `prefix`
fn prefix_lines<'a>(lines: &'a [&'a str], prefix: &str) -> impl Iterator<Item = String> + use<'a> {
    let owned_prefix = prefix.to_string();
    lines.iter().map(move |line| format!("{owned_prefix}{line}"))
}
```

**จำไว้นะ:**
- `&'a T` เป็น Covariant ใน `T` แต่ `&'a mut T` เป็น **Invariant** ใน `T` (ป้องกันเขียน short-lived ref ทับ long-lived slot)
- ถ้าเจอ error ว่า local variable "does not live long enough" ตอนส่งเข้า generic closure ให้คิดถึง `for<'a> Fn(&'a ...)`
- ใน Edition 2024, `-> impl Trait` จะ capture ทุก lifetime โดยปริยาย ใช้ `+ use<'a>` เพื่อปล่อย borrow ที่ไม่จำเป็น

---

## 02 - Advanced Traits and GATs

**เรื่องอะไร:** ใช้ Trait System ของ Rust ออกแบบ API ระดับ library ด้วย GATs, Blanket Impls และ Sealed Traits

ในบทนี้เราจะได้เรียนรู้:
- เกณฑ์เลือก **Associated Type** vs **Generic Parameter**
- **Generic Associated Types (GATs)** — สร้าง `LendingIterator` ที่คืน `&'a mut [T]` ยืมจาก `&mut self` ได้!
- Supertraits & Fully Qualified Syntax (`<Human as Pilot>::fly(&person)`)
- Blanket Implementations & Extension Trait Pattern (แก้ข้อจำกัด Orphan Rule)
- **Sealed Trait Pattern** — ป้องกันคนภายนอก implement trait เพื่อรักษา API compatibility

```rust
trait LendingIterator {
    type Item<'a>
    where
        Self: 'a;

    fn next(&mut self) -> Option<Self::Item<'_>>;
}
```

**จำไว้นะ:**
- `std::iter::Iterator` คืน item ที่ยืมจาก `&mut self` ไม่ได้ แต่ GATs (`type Item<'a>`) ทำได้
- ถ้า 1 type ควร implement trait ได้แบบเดียว -> Associated Type; ถ้าหลายแบบ -> Generic Parameter
- Sealed Trait (`trait Foo: private::Sealed`) คือมาตรฐานของ crate ใหญ่ ๆ เพื่อให้เพิ่ม method ใหม่ได้โดยไม่ break ผู้ใช้

---

## 03 - Type-State and PhantomData

**เรื่องอะไร:** "Make illegal states unrepresentable" — ย้ายการเช็ค state machine จาก runtime มาบังคับตอน compile time แบบ 0 bytes overhead!

ในบทนี้เราจะได้เรียนรู้:
- **Zero-Sized Types (ZST)** ที่กิน RAM 0 bytes ตอน runtime
- `PhantomData<T>` เพื่อผูก type/state เข้ากับ struct โดยไม่เก็บค่าจริง
- **Type-State Pattern**: `Order<Draft>` -> `Order<Submitted>` -> `Order<Paid>` -> `Order<Shipped>`
- **Type-State Builder**: เรียก `.build()` ไม่ได้เลยถ้ายังไม่ได้ใส่ required fields
- Compile-Time Units (`Quantity<Meters>` vs `Quantity<Seconds>`)

```rust
struct Draft;
struct Shipped;

struct Order<State> {
    id: u64,
    _state: std::marker::PhantomData<State>,
}

// Method `ship()` ไม่มีอยู่บน `Order<Draft>` -> เรียกผิดลำดับ = Compile Error ทันที!
```

**จำไว้นะ:**
- `PhantomData<T>` และ unit struct มีขนาด `0 bytes` (`size_of == 0`) = Zero-Cost Abstraction แท้จริง
- แต่ละ state transition รับ `self` (by value) เพื่อ consume state เก่า ป้องกันการใช้ state เก่าซ้ำ
- เหมาะมากสำหรับ Protocol / Connection / Builder / Security Token ที่ห้ามข้ามขั้นตอน

---

## 04 - Const Generics and Const Eval

**เรื่องอะไร:** เอาค่าคงที่เข้ามาอยู่ใน Type System (`<const N: usize>`) และย้ายงานคำนวณไปทำตอน compile ด้วย `const fn`

ในบทนี้เราจะได้เรียนรู้:
- Fixed-Capacity `RingBuffer<T, const N: usize>` บน stack (0 heap allocation)
- Compile-Time Checked `Matrix<R, C>` ที่คูณ `(R x C) * (C x P) -> (R x P)` ผิดมิติไม่ได้
- `const fn` สร้าง Lookup Table และ FNV-1a Hash ตอน compile time
- Inline `const { assert!(N.is_power_of_two()); }` (Rust 1.79+)

```rust
impl<const R: usize, const C: usize> Matrix<R, C> {
    fn mul<const P: usize>(&self, rhs: &Matrix<C, P>) -> Matrix<R, P> { /* ... */ }
}

const SQUARES_16: [u64; 16] = build_squares(); // คำนวณเสร็จตั้งแต่ตอน compile!
```

**จำไว้นะ:**
- Const Generics ทำให้ขนาด array เป็นส่วนหนึ่งของ type ช่วยตัด runtime bounds/dimension check ได้
- Inline `const { assert!(...); }` บังคับเงื่อนไขของ `N` (เช่นต้องเป็น power of two) ให้ fail ตั้งแต่ตอน compile

---

## 05 - Closures and Fn Traits

**เรื่องอะไร:** เข้าใจกลไกเบื้องหลังของ `Fn` / `FnMut` / `FnOnce`, การคืน closure จากฟังก์ชัน และ `fn` pointers

ในบทนี้เราจะได้เรียนรู้:
- ลำดับชั้น `Fn: FnMut: FnOnce` และกฎการเลือกใช้ในฝั่ง parameter vs return type
- Disjoint Field Capturing (Edition 2021+) — closure ยืมเฉพาะ field ที่ใช้จริง
- การคืน closure ด้วย `impl Fn` (static) vs `Box<dyn Fn>` (dynamic)
- Function Pointers (`fn(T) -> U`) ที่ coerce มาจาก non-capturing closures ได้
- Higher-Order Combinators (`compose`, `with_retry`)

```rust
fn compose<A, B, C, F, G>(f: F, g: G) -> impl Fn(A) -> C
where
    F: Fn(A) -> B,
    G: Fn(B) -> C,
{
    move |x| g(f(x))
}
```

**จำไว้นะ:**
- ฝั่ง **รับ** closure: รับให้กว้างที่สุด (`FnOnce` ถ้าเรียกครั้งเดียว, `FnMut` ถ้าเรียกใน loop, `Fn` ถ้าต้องแชร์)
- ฝั่ง **คืน** closure: คืนให้เจาะจงที่สุด (`impl Fn` > `impl FnMut` > `impl FnOnce`)
- Closure ทุกตัวมี anonymous type เฉพาะของมันเอง แม้หน้าตาเหมือนกันเป๊ะ

---

## 06 - Advanced Iterators

**เรื่องอะไร:** สร้าง Custom Iterator และ Iterator Adapter ระดับเดียวกับ `std` / `itertools`

ในบทนี้เราจะได้เรียนรู้:
- `size_hint()` — หัวใจที่ทำให้ `.collect::<Vec<_>>()` จองความจุครั้งเดียวไม่ realloc ซ้ำ
- `DoubleEndedIterator`, `ExactSizeIterator` และ `FusedIterator`
- Custom Adapter (`DedupConsecutive<I>`) + Extension Trait (`IteratorExt`)
- `FromIterator` & `Extend` เพื่อให้ custom struct (เช่น `Stats`) ใช้ `.collect()` ได้
- `IntoIterator` ครบ 3 โหมด (`T`, `&T`, `&mut T`)

```rust
trait IteratorExt: Iterator + Sized {
    fn dedup_consecutive(self) -> DedupConsecutive<Self>
    where
        Self::Item: PartialEq + Clone,
    {
        DedupConsecutive { inner: self, last: None }
    }
}
```

**จำไว้นะ:**
- ถ้าคำนวณจำนวนสมาชิกที่เหลือได้ ควร implement `size_hint()` และ `ExactSizeIterator` เสมอ
- `FromIterator` ทำให้สร้าง accumulator แบบ streaming O(1) memory ที่รองรับ `.collect()` ได้สวยงาม

---

## 07 - Zero-Copy and Cow

**เรื่องอะไร:** ลด Heap Allocation ให้ใกล้ศูนย์ด้วย Zero-Copy Parsing, `Cow<'a, str>` และ `Borrow<T>`

ในบทนี้เราจะได้เรียนรู้:
- Zero-Copy HTTP Request Parser ที่คืน `&'a str` ชี้ตรงเข้าไปใน buffer เดิม (0 allocation!)
- `Cow<'a, str>` (Clone-on-Write) — fast path ยืมเฉย ๆ, slow path ค่อย allocate เฉพาะเมื่อจำเป็นต้องแก้
- ความต่างสำคัญระหว่าง `AsRef<T>` กับ `Borrow<T>`
- Zero-Allocation `HashMap<Username, V>` Lookup ด้วย `&str` ผ่าน `impl Borrow<str>`

```rust
fn escape_html(input: &str) -> Cow<'_, str> {
    if !input.bytes().any(|b| matches!(b, b'<' | b'>' | b'&' | b'"')) {
        return Cow::Borrowed(input); // 0 heap allocation!
    }
    // allocate เฉพาะตอนมีอักขระพิเศษจริง ๆ
    /* ... */
}
```

**จำไว้นะ:**
- `Borrow<T>` มีสัญญาว่า `Hash`/`Eq`/`Ord` ของตัวที่ยืมต้องเหมือนตัวเจ้าของเป๊ะ จึงใช้ค้นหาใน `HashMap` ได้โดยไม่ต้องสร้าง key ใหม่
- ใช้ `Cow<'a, str>` เมื่อกรณีส่วนใหญ่ไม่ต้องดัดแปลงข้อมูล

---

## 08 - Memory Layout and repr

**เรื่องอะไร:** มองทะลุไปถึงไบต์ใน RAM — Padding, Alignment, Niche Optimization และ `#[repr(...)]`

ในบทนี้เราจะได้เรียนรู้:
- `size_of`, `align_of` และ `std::mem::offset_of!`
- วิธีที่ `#[repr(Rust)]` สลับลำดับ field อัตโนมัติเพื่อลด padding vs `#[repr(C)]`
- **Niche Optimization**: ทำไม `Option<&T>` และ `Option<NonZeroU32>` ถึงมีขนาดเท่าตัวเดิม 0 byte overhead!
- `#[repr(transparent)]`, `#[repr(align(64))]` (Cache Line), `#[repr(packed)]` และข้อระวัง unaligned reference
- Enum Size Trap & การลดขนาด enum ที่ไม่สมดุลด้วย `Box<T>`

```rust
assert_eq!(std::mem::size_of::<Option<&u64>>(), std::mem::size_of::<&u64>());
assert_eq!(std::mem::size_of::<Option<std::num::NonZeroU32>>(), 4);
```

**จำไว้นะ:**
- ขนาดของ `enum` ถูกกำหนดโดย variant ที่ใหญ่ที่สุด! ถ้ามี variant หนึ่งใหญ่ผิดปกติให้ห่อด้วย `Box<T>`
- ห้ามสร้าง `&packed_struct.field` บน `#[repr(packed)]` เพราะอาจ unaligned (UB!) ให้ copy ค่าออกมาด้วย `{ s.field }`

---

## 09 - Interior Mutability Internals

**เรื่องอะไร:** เจาะรากฐานของ Interior Mutability — `UnsafeCell<T>`, `Cell`, `OnceLock`/`LazyLock` และสร้าง `MyRefCell<T>` เอง!

ในบทนี้เราจะได้เรียนรู้:
- ทำไม `UnsafeCell<T>` จึงเป็น **หนทางเดียวที่ถูกกฎหมาย** ในการแก้ไขข้อมูลผ่าน `&T`
- `Cell<T>` (ไม่มี runtime panic, zero overhead) vs `RefCell<T>` (runtime borrow checking)
- `OnceCell`, `OnceLock` และ `LazyLock` ใน `std` (ไม่ต้องพึ่ง `lazy_static` / `once_cell` แล้ว!)
- สร้าง `MyRefCell<T>` + RAII Guards (`MyRef` / `MyRefMut`) จากศูนย์ด้วย `UnsafeCell<T>`

```rust
struct MyRefCell<T> {
    value: UnsafeCell<T>,
    borrow_state: Cell<isize>, // 0 = ว่าง, >0 = shared readers, -1 = exclusive writer
}
```

**จำไว้นะ:**
- การ cast `&T` เป็น `&mut T` โดยไม่ผ่าน `UnsafeCell<T>` คือ **Undefined Behavior ทันที**
- ทุก type ที่มี `UnsafeCell<T>` จะถูกเอา `Sync` ออกโดยอัตโนมัติ จนกว่าคุณจะคุม synchronization เอง (เช่น Mutex/Atomic)

---

## 10 - Unsafe Rust and Raw Pointers

**เรื่องอะไร:** ใช้ 5 Superpowers ของ `unsafe` อย่างรับผิดชอบ พร้อม `MaybeUninit`, `NonNull`, `ManuallyDrop` และ Edition 2024 Safety Rules

ในบทนี้เราจะได้เรียนรู้:
- 5 สิทธิ์ของ `unsafe` (และจำไว้ว่า **borrow checker ไม่ได้ถูกปิด!**)
- การสร้าง Safe Abstraction: `my_split_at_mut` ด้วย raw pointers + `// SAFETY:` comments
- `MaybeUninit<T>` — initialize array ที่ไม่ใช่ `Copy` บน stack โดยไม่สร้างค่าหลอก
- `NonNull<T>` และ `ManuallyDrop<T>` (คุมลำดับ Drop ด้วยตัวเอง)
- Edition 2024: `&raw const` / `&raw mut` และบังคับ `unsafe {}` block ภายใน `unsafe fn`

```rust
let mut x = 77;
let raw_mut: *mut i32 = &raw mut x; // Edition 2024 raw ref operator
unsafe {
    *raw_mut += 23;
}
```

**จำไว้นะ:**
- หลักการสำคัญ: **ห่อ `unsafe` ให้เล็กที่สุด** แล้วเปิด Safe API ที่ไม่มีทางทำให้เกิด UB ไม่ว่าผู้เรียกจะส่ง input อะไรเข้ามา
- เขียนคอมเมนต์ `// SAFETY:` อธิบาย invariant ทุกครั้ง และตรวจด้วย `cargo +nightly miri test`

---

## 11 - Custom Smart Pointers and Drop (`MyVec<T>`)

**เรื่องอะไร:** สร้าง `MyVec<T>` ของเราเองจากศูนย์ด้วย `NonNull`, `std::alloc` และ `Deref<Target = [T]>` (แนว Rustonomicon!)

ในบทนี้เราจะได้เรียนรู้:
- จัดการ Raw Heap Allocation (`Layout::array`, `alloc`, `realloc`, `dealloc`, `handle_alloc_error`)
- ใช้ `ptr::write` / `ptr::read` เพื่อไม่ให้ Rust drop หน่วยความจำขยะที่ยังไม่ init
- Implement `Deref` & `DerefMut` ไปยัง `[T]` เพื่อให้ได้ `.sort()`, `.iter()`, slicing ฟรีทุกอย่าง!
- จัดการ `Drop` อย่างสมบูรณ์ (drop ทุกสมาชิกก่อนคืน buffer) และรองรับ Zero-Sized Types (`MyVec<()>`) โดยไม่จอง heap เลย!

```rust
pub struct MyVec<T> {
    ptr: NonNull<T>,
    cap: usize,
    len: usize,
    _marker: PhantomData<T>, // สำคัญต่อ Variance และ Drop Check!
}
```

**จำไว้นะ:**
- ห้ามใช้ `*ptr = elem` กับช่อง memory ที่ยังไม่ initialize (เพราะ Rust จะพยายาม drop ค่าขยะเดิม -> UB!) ต้องใช้ `ptr::write`
- อย่าลืม `PhantomData<T>` ใน custom container ที่ถือ raw pointer เพื่อให้ compiler รู้ว่าเราเป็นเจ้าของ `T`

---

## 12 - Custom Allocators and Arenas

**เรื่องอะไร:** ควบคุมการจัดสรรหน่วยความจำเองด้วย `#[global_allocator]` และ Bump / Arena Allocator ความเร็ว O(1)

ในบทนี้เราจะได้เรียนรู้:
- Implement `GlobalAlloc` สร้าง **TrackingAllocator** วัดจำนวนครั้งและจำนวน bytes ที่โปรแกรมจอง heap จริง ๆ
- เห็นความต่างชัดเจนระหว่าง `Vec::new()` (alloc หลายรอบ) vs `Vec::with_capacity(n)` (alloc รอบเดียว!)
- สร้าง **BumpArena** — จองหน่วยความจำในเวลา O(1) แค่ขยับ offset + คำนวณ alignment แล้ว `.reset()` ทีเดียวหมด!

```rust
#[global_allocator]
static GLOBAL: TrackingAllocator = TrackingAllocator;
```

**จำไว้นะ:**
- Arena / Bump Allocator เร็วมากสำหรับข้อมูลที่มีอายุสั้นและหมดอายุพร้อมกัน (เช่นต่อ 1 HTTP request หรือ 1 AST pass)
- `arena.reset(&mut self)` รับ `&mut self` ทำให้ borrow checker รับประกันตอน compile ว่า reference ทุกตัวที่ยืมจาก arena หมดอายุไปแล้ว!

---

## 13 - FFI and C ABI

**เรื่องอะไร:** สื่อสารกับ C / OS Libraries แบบ Zero-Overhead ด้วย `unsafe extern "C"` และ `#[unsafe(no_mangle)]` ใน Edition 2024

ในบทนี้เราจะได้เรียนรู้:
- เรียกฟังก์ชัน C (`abs`, `strlen`) ผ่าน `unsafe extern "C"` (Edition 2024)
- Export Rust functions ให้ C/Python/Go เรียกด้วย `#[unsafe(no_mangle)] pub extern "C" fn`
- จัดการ C Strings อย่างปลอดภัยด้วย `CString`, `CStr` และ C-string literal `c"..."`
- **Opaque Pointer Pattern** (`Box::into_raw` / `Box::from_raw`) + Safe RAII Wrapper ที่มี `Drop`
- ป้องกัน **Panic ข้าม FFI Boundary** (ซึ่งเป็น UB!) ด้วย `std::panic::catch_unwind`

```rust
unsafe extern "C" {
    fn strlen(s: *const std::ffi::c_char) -> usize;
}

let greeting = c"Hello from C-ABI!";
let len = unsafe { strlen(greeting.as_ptr()) };
```

**จำไว้นะ:**
- **ห้ามปล่อย `panic!` หลุดข้าม `extern "C"` เด็ดขาด** — ใช้ `catch_unwind` แล้วแปลงเป็น error code เสมอ
- ห่อ raw C handles ด้วย struct ที่มี `Drop` เพื่อไม่ให้เกิด resource leak

---

## 14 - Send, Sync and Scoped Threads

**เรื่องอะไร:** เข้าใจหัวใจของ Fearless Concurrency (`Send` / `Sync`) และใช้ `thread::scope`, `RwLock`, `Condvar`, `Barrier`

ในบทนี้เราจะได้เรียนรู้:
- กฎ `Send` (โอนข้าม thread) vs `Sync` (`T: Sync` <=> `&T: Send`)
- `std::thread::scope` — ยืม `&[T]` / `&mut [T]` บน stack ข้าม thread ได้เลยโดยไม่ต้องห่อ `Arc`!
- `RwLock<T>` (หลาย reader พร้อมกันได้), `Barrier` และกู้คืนจาก Mutex Poisoning
- สร้าง `BoundedQueue<T>` (Producer-Consumer) ด้วย `Condvar` (พร้อมป้องกัน Spurious Wakeup ด้วย `while` loop!)

```rust
std::thread::scope(|s| {
    for chunk in data.chunks_mut(chunk_size) {
        s.spawn(move || {
            for x in chunk { *x *= 10; }
        });
    }
}); // ทุก thread join อัตโนมัติก่อนออกจาก scope!
```

**จำไว้นะ:**
- ใช้ `thread::scope` เมื่อต้องการ parallel computation ชั่วคราวบนข้อมูล local (สะอาดและเร็วกว่า `Arc`)
- ใช้ `while condition { guard = condvar.wait(guard)?; }` เสมอ ไม่ใช่ `if` เพราะ OS เกิด spurious wakeup ได้

---

## 15 - Atomics and Memory Ordering

**เรื่องอะไร:** เขียนโปรแกรมระดับ Lock-Free อย่างถูกต้องด้วย `Atomic*`, Memory Ordering และ Compare-And-Swap (CAS)

ในบทนี้เราจะได้เรียนรู้:
- ทำไม CPU และ Compiler ถึง reorder คำสั่งได้ และ Memory Ordering แก้ปัญหานี้อย่างไร
- `Relaxed` (counter/metrics) vs `Release`/`Acquire` (สร้าง **Happens-Before** ข้าม thread) vs `AcqRel` vs `SeqCst`
- Compare-And-Swap loop (`compare_exchange_weak`)
- สร้าง Lock-Free `atomic_update_max` และ `BoundedIdGen` (ป้องกัน overflow)

```rust
// Producer: เขียนข้อมูลก่อน แล้ว Release flag
data.store(9999, Ordering::Relaxed);
ready.store(true, Ordering::Release);

// Consumer: Acquire flag ก่อน แล้วค่อยอ่านข้อมูล -> รับประกันเห็น 9999 เสมอ!
while !ready.load(Ordering::Acquire) { std::hint::spin_loop(); }
let v = data.load(Ordering::Relaxed);
```

**จำไว้นะ:**
- `Release` ตอน store จับคู่กับ `Acquire` ตอน load คือหัวใจของการส่งผ่านข้อมูลข้าม thread แบบไม่ใช้ Mutex
- ใน CAS loop ใช้ `compare_exchange_weak` (เร็วกว่าบน ARM / Apple Silicon) และเรียก `std::hint::spin_loop()` ระหว่างรอ

---

## 16 - Lock-Free Data Structures

**เรื่องอะไร:** สร้างโครงสร้างข้อมูลความเร็วสูงแบบไม่ใช้ OS Mutex — `SpinLock`, `CachePadded` และ Lock-Free SPSC Ring Buffer

ในบทนี้เราจะได้เรียนรู้:
- สร้าง `SpinLock<T>` + `SpinGuard<'a, T>` ด้วย Test-and-Test-and-Set (TTAS)
- ปัญหา **False Sharing** บน CPU Cache Line และวิธีแก้ด้วย `#[repr(align(64))]` (`CachePadded<T>`)
- สร้าง **Lock-Free SPSC Ring Buffer** (`SpscProducer` / `SpscConsumer`) ที่ส่งข้อมูลข้าม thread โดยไม่มี Mutex หรือ syscall เลย!

```rust
#[repr(align(64))]
struct CachePadded<T>(T); // แยก head กับ tail ให้อยู่คนละ CPU cache line!
```

**จำไว้นะ:**
- `SpinLock` เหมาะกับ critical section สั้นมาก ๆ เท่านั้น (ไม่กี่ nanoseconds) — ถ้าถือ lock นานใช้ `Mutex` ของ OS ดีกว่า
- ป้องกัน False Sharing ใน hot concurrent struct ช่วยเพิ่ม throughput ได้หลายเท่าบนเครื่อง multi-core

---

## 17 - Pin and Unpin

**เรื่องอะไร:** ไขปริศนา `Pin<P>` และ `Unpin` ที่ทุกคนต้องเจอใน Async Rust

ในบทนี้เราจะได้เรียนรู้:
- ทำไม Self-Referential Struct (และ `async fn` state machine) ถึงห้ามย้ายตำแหน่งใน RAM
- ความหมายแท้จริงของ `Unpin` (type ปกติเกือบทั้งหมดเป็น `Unpin`; `PhantomPinned` ทำให้เป็น `!Unpin`)
- Heap Pinning (`Box::pin`) vs Stack Pinning (`std::pin::pin!`)
- กฎ **Pin Projection** (แยก structural field กับ non-structural field)

```rust
let mut state = std::pin::pin!(StackPinnedState {
    label: "on-stack",
    step: 0,
    _pin: std::marker::PhantomPinned,
});
state.as_mut().advance();
```

**จำไว้นะ:**
- `Pin<P>` ไม่ใช่การ "ทำให้ immutable" แต่คือสัญญาว่า **"ห้าม move ค่า `!Unpin` ออกจาก address เดิมจนกว่าจะ Drop"**
- ใช้ `std::pin::pin!` เมื่อต้องการ pin บน stack โดยไม่เสีย heap allocation

---

## 18 - Async Internals and Mini Executor

**เรื่องอะไร:** เปิดฝากระโปรง `async`/`.await` — สร้าง `Future`, `Waker`, `block_on` และ Multi-Task Async Executor จากศูนย์ (ไม่ใช้ Tokio!)

ในบทนี้เราจะได้เรียนรู้:
- โมเดล Poll-based Future (`Poll::Pending` + เก็บ `Waker` + ปลุกเมื่อพร้อม -> `Poll::Ready`)
- เขียน Custom `TimerFuture` และ `YieldNow` ด้วย `impl Future` เอง
- สร้าง `block_on(future)` ด้วย `thread::park` / `unpark` + `std::task::Wake`
- สร้าง `MiniExecutor` + `Spawner` ที่รันหลาย `async` tasks พร้อมกันแบบ cooperative multitasking!

```rust
let (executor, spawner) = MiniExecutor::new();
spawner.spawn(async {
    TimerFuture::new(Duration::from_millis(40)).await;
    println!("Task A done!");
});
spawner.spawn(async {
    TimerFuture::new(Duration::from_millis(20)).await;
    println!("Task B done first!");
});
drop(spawner);
executor.run();
```

**จำไว้นะ:**
- ปลุก Waker **หลังจาก** ปล่อย Mutex lock เสมอ เพื่อป้องกัน deadlock
- นี่คือสถาปัตยกรรมพื้นฐานเดียวกับที่ Tokio / async-std / smol / Embassy ใช้ (ต่างกันแค่ Tokio ใช้ OS epoll/kqueue/io_uring reactor + work-stealing thread pool แทน timer thread!)

---

## 19 - Advanced Declarative Macros

**เรื่องอะไร:** เทคนิคขั้นสูงของ `macro_rules!` — TT Muncher, Internal `@` Rules, Compile-Time Counting และสร้าง `json!` DSL

ในบทนี้เราจะได้เรียนรู้:
- Compile-Time Counting (`count_exprs!`) เพื่อจอง `Vec::with_capacity(CAP)` พอดีเป๊ะ
- **TT Muncher** + **Internal Rules (`@step`)** สำหรับ parse syntax ซับซ้อนแบบ recursive
- สร้าง `json! { ... }` DSL ที่รองรับ object/array ซ้อนกัน
- **Macro Hygiene** — เหตุผลที่ตัวแปรภายใน macro ไม่ชนกับตัวแปรของผู้เรียก

```rust
let result = pipeline!(3 => + 2 => call square => * 2 => - 10); // = 40
let doc = json!({ "language": "Rust", "edition": 2024, "tags": ["fast", "safe"] });
```

**จำไว้นะ:**
- Internal rules (`@helper`) ช่วยซ่อน arm ภายในไว้ใน macro เดียวโดยไม่ต้อง export macro ย่อยเพิ่ม
- ใช้ `cargo expand` (จาก `SETUP.md`) เพื่อดูโค้ดจริงที่ compiler ขยายออกมาเวลา debug macro

---

## 20 - Procedural Macros

**เรื่องอะไร:** สร้าง `proc-macro = true` crate ครบทั้ง 3 ประเภท (`#[derive(...)]`, `#[attribute]`, `fn_like!(...)`) ด้วย `proc_macro::TokenStream`

ในบทนี้เราจะได้เรียนรู้:
- โครงสร้าง crate `proc-macro = true` ([`20-procedural-macros/macros/`](20-procedural-macros/macros/)) ที่ compiler รันตอน compile time
- **Derive Macro (`#[derive(Describe)]`)**: อ่านชื่อ struct และชื่อ field ทั้งหมดแล้ว generate `struct_name()` / `field_names()`
- **Attribute Macro (`#[trace_call]`)**: แทรก logging เข้าไปด้านบนสุดของฟังก์ชันอัตโนมัติ
- **Function-Like Macro (`make_status_codes!(...)`)**: สร้าง `const` + lookup function จาก DSL

```rust
#[derive(Describe)]
struct OrderRecord { pub order_id: u64, customer: String }

#[trace_call]
fn compute_discount(price: f64, percent: f64) -> f64 { price * (1.0 - percent / 100.0) }

make_status_codes!(HTTP_OK = 200, HTTP_NOT_FOUND = 404);
```

**จำไว้นะ:**
- Procedural macro ต้องแยกอยู่ใน crate ที่มี `proc-macro = true` เสมอ
- ในงาน production นิยมใช้ `syn` + `quote` ช่วย parse และ generate TokenStream แต่กลไกหลักคือ `TokenStream -> TokenStream` แบบที่เขียนในบทนี้เป๊ะ!

---

## 21 - Advanced Error Architecture

**เรื่องอะไร:** ออกแบบ Error Architecture ระดับ Production — `Error::source()` Chains, Custom Context Wrapper และ `Backtrace`

ในบทนี้เราจะได้เรียนรู้:
- แยกบทบาท **Structured Domain Error** (Library Layer — `match` ได้, มี `is_retryable()`) vs **Context Error Chain** (App Layer)
- Implement `std::error::Error::source()` และเดินไล่พิมพ์ต้นเหตุทุกชั้น (`Caused by #1, #2, #3...`)
- สร้าง `ResultContextExt::with_context(...)` สไตล์ `anyhow` ด้วยตัวเอง
- ใช้ `std::backtrace::Backtrace::capture()` (เปิดได้ด้วย `RUST_BACKTRACE=1`)

```rust
let res = boot_service("payment-gateway", "99999")
    .with_context(|| "ไม่สามารถสตาร์ทระบบ production ได้");
```

**จำไว้นะ:**
- ใน `Display` ของ error ที่มี `source()` อย่าพิมพ์ข้อความของ `source()` ซ้ำ เพื่อให้ error chain reporter พิมพ์เป็นลำดับชั้นได้สะอาด
- แยก error ที่ retry ได้ (timeout/network) ออกจาก permanent error (invalid input) ตั้งแต่ระดับ type

---

## 22 - Trait Objects and Type Erasure

**เรื่องอะไร:** เจาะลึก Fat Pointer & Vtable, กฎ Dyn Compatibility, Cloneable Trait Object และ Downcasting ด้วย `Any`

ในบทนี้เราจะได้เรียนรู้:
- ทำไม `&dyn Trait` และ `Box<dyn Trait>` ถึงมีขนาด `16 bytes` (data pointer + vtable pointer)
- กฎ **Dyn Compatibility** (เดิมเรียก Object Safety) และเทคนิค `where Self: Sized` เพื่อยกเว้น generic method ออกจาก vtable
- ทำให้ `Box<dyn Plugin>` สามารถ `.clone()` ได้ด้วย `clone_box` pattern
- Downcasting กลับเป็น concrete type ตอน runtime ด้วย `std::any::Any`
- เลือกระหว่าง **Enum Dispatch** (เร็ว, closed set) vs **`dyn Trait`** (ยืดหยุ่น, open plugin set)

```rust
trait Plugin: Any {
    fn run(&self, input: &str) -> String;
    fn clone_box(&self) -> Box<dyn Plugin>;
    fn run_formatted<T: Display>(&self, item: T) -> String where Self: Sized { /* ... */ }
}
```

**จำไว้นะ:**
- ถ้าชุดของ type คงที่ (closed set) ให้ใช้ `enum` แทน `Box<dyn Trait>` จะเร็วกว่าและไม่มี heap allocation
- `where Self: Sized` คือทางออกคลาสสิกเมื่อ trait มี method ที่มี generic หรือคืน `Self` แต่ยังอยากใช้เป็น `dyn Trait` ได้

---

## 23 - Performance and Optimization

**เรื่องอะไร:** คิดแบบ Performance Engineer — Cache Locality (SoA vs AoS), Buffer Reuse, Bounds Check Elimination และ Benchmarking

ในบทนี้เราจะได้เรียนรู้:
- **Allocation Reuse**: ใช้ `String::clear()` + `write!` แทน `format!()` ใน hot loop (ลดจาก N allocs เหลือ 1 alloc!)
- **Data-Oriented Design (SoA vs AoS)**: แยก hot fields เรียงติดกันเพื่อเพิ่ม CPU L1 Cache hit และเปิดทางให้ SIMD
- **Bounds Check Elimination**: `as_chunks::<4>()` และ iterators ช่วยให้ LLVM ลบการเช็คขอบเขตและ auto-vectorize ได้
- ใช้ `std::hint::black_box` เวลาวัดความเร็ว + `#[inline]` / `#[cold]` hints

```rust
// ลองรันในโหมด release เพื่อดูผล optimization จริง!
// cargo run --release -p performance-and-optimization
```

**จำไว้นะ:**
- **ห้าม benchmark ในโหมด debug (`cargo run`)** — ต้องใช้ `--release` และห่อผลลัพธ์ด้วย `black_box` เสมอ!
- วัดก่อนปรับเสมอ (Profile first!) — ในระบบจริง 80% ของความเร็วที่เพิ่มขึ้นมาจากการลด allocations และปรับ memory layout ให้เหมาะกับ CPU cache

---

## 24 - Advanced Testing and Verification

**เรื่องอะไร:** ยกระดับการทดสอบด้วย `compile_fail` Doctests, Property-Based Testing + Shrinking และ Model Checking

ในบทนี้เราจะได้เรียนรู้:
- **`compile_fail` Doctests** — พิสูจน์อัตโนมัติว่าการใช้ Type-State ผิดลำดับ *compile ไม่ผ่านจริง ๆ*!
- **Property-Based Testing** — สุ่ม test 500+ เคสด้วย deterministic seed เพื่อตรวจ invariant (เช่น `decode(encode(x)) == x`)
- **Shrinking** — ย่อ counterexample ที่พังให้เหลือ input สั้นที่สุดเพื่อให้ debug ง่ายใน 5 วินาที
- **State-Machine Model Testing** — เทียบโครงสร้างข้อมูลจริงกับ simple reference model นับพันขั้นตอน
- Table-Driven Tests

```rust
/// ```compile_fail
/// use advanced_testing_and_verification::AuthToken;
/// let token = AuthToken::from_raw("secret-ok");
/// let _ = token.access_secret(); // ต้อง compile ไม่ผ่าน!
/// ```
```

**จำไว้นะ:**
- `compile_fail` doctest ช่วยกัน regression สำหรับ API ที่ใช้ Type-State หรือ lifetime constraints
- เมื่อเจอเคสที่พังใน property test การใช้ deterministic seed ทำให้ reproduce บักได้ 100% ทุกครั้ง

---

## 25 - Capstone Project: Concurrent Sharded KV Server

**เรื่องอะไร:** โปรเจคปิดคอร์ส — สร้าง **Mini-Redis (Concurrent Sharded Key-Value TCP Server)** ด้วย Pure Rust ที่รวมทุกบทเข้าด้วยกัน!

สิ่งที่รวมอยู่ใน [`25-capstone-kv-server/`](25-capstone-kv-server/):
- **`src/protocol.rs`**: Zero-Copy Command Parser (`PING`, `SET <k> <v> [EX <sec>]`, `GET <k>`, `DEL <k>`, `KEYS`, `STATS`, `QUIT`)
- **`src/store.rs`**: 16-Shard Concurrent `RwLock<HashMap>` (ลด lock contention) + TTL expiration + Lock-Free Cache-Padded `Metrics` (`AtomicU64` + `#[repr(align(64))]`)
- **`src/pool.rs`**: Custom `ThreadPool` พร้อม Graceful Shutdown ผ่าน RAII `Drop`
- **`src/error.rs`**: Structured `ServerError` (`Display` + `Error::source()`)
- **`src/server.rs`**: Multi-Client TCP Server พร้อม Buffer Reuse และ Clean Shutdown Handle
- **`tests/integration_test.rs`**: ทดสอบหลาย TCP client ยิงคำสั่งพร้อมกันจริงบน loopback!

**ลองรัน:**

```bash
# โหมด Demo (สตาร์ท server + ยิง 3 concurrent TCP clients + แสดง metrics + graceful shutdown)
cargo run -p capstone-kv-server

# โหมด Live TCP Server (เชื่อมต่อด้วย `nc 127.0.0.1 6379` แล้วพิมพ์ SET/GET/STATS/QUIT ได้เลย!)
cargo run -p capstone-kv-server -- --serve 127.0.0.1:6379

# รันทั้ง unit tests และ TCP integration tests
cargo test -p capstone-kv-server
```

**จำไว้นะ:**
- การแบ่ง storage เป็น Shards (`16 x RwLock`) + Lock-Free Atomic Metrics เป็นสถาปัตยกรรมเดียวกับที่ใช้ใน high-throughput in-memory cache จริง ๆ (เช่น DashMap / Dragonfly)
- การใช้พอร์ต `127.0.0.1:0` ใน integration test ทำให้รันเทสต์พร้อมกันได้โดยไม่ชนพอร์ต

---

## Project Ideas

โปรเจคต่อยอดระดับ Advance / Systems Programming สำหรับฝึกฝีมือและทำ Portfolio:

### ระดับ 1 (Type System & Zero-Copy)
1. **Zero-Copy INI / TOML / CSV Parser** — parse โดยคืน `&'a str` + `Cow<'a, str>` ไม่ allocate ถ้าไม่ต้อง unescape
2. **Type-State SQL Query Builder** — บังคับลำดับ `.select().from().where_clause().build()` ตอน compile time
3. **Compile-Time Unit Library** — ขยายบท 03 ด้วย Const Generics ให้รองรับ `Meters / Seconds = MetersPerSecond`

### ระดับ 2 (Unsafe, Memory & Allocators)
4. **SmallVec / Inline String (SSO)** — เก็บข้อมูลขนาดเล็กบน stack แล้วค่อยย้ายขึ้น heap เมื่อเกิน N bytes
5. **Typed Arena / Bump Allocator ที่รองรับ `Drop`** — ขยายบท 12 ให้เก็บ type ที่ไม่ใช่ `Copy` ได้และ drop ทุกตัวตอน arena หมดอายุ
6. **Safe Rust Wrapper สำหรับ C Library จริง** — เช่นห่อ `sqlite3` หรือ `zlib` ด้วย Opaque Pointer + RAII `Drop` + `catch_unwind`

### ระดับ 3 (Concurrency, Lock-Free & Async Internals)
7. **Work-Stealing Thread Pool** — แต่ละ worker มี local deque และขโมยงานจาก worker อื่นได้
8. **Mini Async Runtime พร้อม Non-Blocking TCP Reactor** — ขยายบท 18 ให้ต่อกับ `epoll`/`kqueue` แทน timer thread
9. **Append-Only Write-Ahead Log (WAL) + Crash Recovery** — เพิ่ม persistence ลงดิสก์ให้ Capstone KV Server (บท 25)

### ระดับ 4 (Compiler, Macros & Production Systems)
10. **Custom `#[derive(Serialize)]` Proc Macro** — สร้าง derive macro แปลง struct เป็น JSON พร้อมรองรับ `#[rename = "..."]`
11. **LSM-Tree Key-Value Storage Engine** — MemTable + SSTable + Bloom Filter + Compaction
12. **Bytecode VM / Mini Database Query Engine** — Lexer -> AST -> Bytecode Compiler -> Stack/Register VM พร้อม Arena Allocation

---

## วิธีรันโปรเจค

รันได้ทั้งจาก root Cargo Workspace หรือ `cd` เข้าไปในโฟลเดอร์ของแต่ละบท (เหมือน `Rust-101`):

```bash
# วิธีที่ 1: รันจาก root (แชร์ target/ เดียวกัน build เร็วมาก!)
cargo run -p advanced-lifetimes
cargo test --workspace

# วิธีที่ 2: เข้าไปรันทีละบทเหมือน Rust-101
cd 18-async-internals-and-executor
cargo run
cargo test

# รันแบบฝึกหัด 12 ข้อ
cd exercises
cargo test
```

## แหล่งเรียนรู้ระดับสูงเพิ่มเติม

- **[Rust for Rustaceans](https://rust-for-rustaceans.com/)** โดย Jon Gjengset — หนังสือ Rust ระดับกลาง-สูงที่ดีที่สุด
- **[The Rustonomicon](https://doc.rust-lang.org/nomicon/)** — คัมภีร์อย่างเป็นทางการของ Unsafe Rust, Variance, Drop Check และ Memory Layout
- **[Rust Atomics and Locks](https://marabos.nl/atomics/)** โดย Mara Bos — คัมภีร์ Concurrency, Atomics, Memory Ordering และ Lock-Free ใน Rust (อ่านฟรีออนไลน์!)
- **[The Little Book of Rust Macros](https://veykril.github.io/tlborm/)** — เจาะลึก `macro_rules!` และเทคนิค TT Muncher
- **[Crust of Rust (YouTube)](https://www.youtube.com/playlist?list=PLqbS7AVVErFiWDOAVrPt7aYmnuuOLYvOa)** — ซีรีส์วิดีโอลงลึกเรื่อง Lifetimes, Atomics, Pin, Send/Sync, Async และ Iterators
- **[Effective Rust](https://www.lurklurk.org/effective-rust/)** — 35 แนวทางปฏิบัติสำหรับโค้ด Rust ระดับ Production
- **[The Rust Performance Book](https://nnethercote.github.io/perf-book/)** — คู่มือ profiling และ optimize โปรแกรม Rust

## เคล็ดลับสู่ระดับ Rustacean มืออาชีพ

1. **อ่าน Unsafe ด้วยความสงสัยเสมอ** — ถ้าเขียน `unsafe` ต้องตอบให้ได้ว่า "invariant อะไรรับรองว่าไม่มี UB?" แล้วเขียนไว้ใน `// SAFETY:`
2. **ใช้ Miri เป็นเพื่อนคู่ใจ** — โค้ด `unsafe` ที่รันผ่านไม่ได้แปลว่าไม่มี UB; ให้ `cargo +nightly miri test` ช่วยจับให้ตั้งแต่เนิ่น ๆ
3. **ย้ายกฎธุรกิจไปอยู่บน Type System** — ใช้ Newtype, Enum, และ Type-State เพื่อเปลี่ยน runtime bug ให้เป็น compile error
4. **เข้าใจ Cost Model ของ Memory & Cache** — ก่อนจะเขียน lock-free หรือ micro-optimize ให้ลด heap allocations และจัดโครงสร้างข้อมูลให้ cache-friendly ก่อน
5. **อ่าน Source Code ของ `std`** — Standard Library ของ Rust (`Vec`, `Arc`, `Mutex`, `Iterator`) เขียนไว้อ่านง่ายและเต็มไปด้วย best practices ระดับโลก!

---

ขอให้สนุกกับการเจาะลึก Rust ระดับ Advance นะครับ! 🦀⚡
