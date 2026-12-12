# Solutions — เฉลยแบบฝึกหัด Rust Advance

> ⚠️ ลองคิดและแก้เองก่อนเปิดดูเฉลยนะครับ! การต่อสู้กับ borrow checker และ type system ด้วยตัวเองคือทางลัดที่เร็วที่สุด

---

## ข้อ 1 - Zero-Copy Key-Value Split

```rust
pub fn ex01_split_kv(line: &str) -> Option<(&str, &str)> {
    let (k, v) = line.split_once('=')?;
    let k = k.trim();
    if k.is_empty() {
        return None;
    }
    Some((k, v.trim()))
}
```

**อธิบาย:** `split_once('=')` และ `trim()` คืน sub-slice `&'a str` ที่ชี้ตรงเข้าไปใน `line` เดิม ไม่มีการจอง heap แม้แต่ byte เดียว

---

## ข้อ 2 - Generic Associated Types (GATs)

```rust
impl<T> WindowLender for PairWindows<'_, T> {
    type Window<'a>
        = &'a [T]
    where
        Self: 'a;

    fn next_window(&mut self) -> Option<Self::Window<'_>> {
        if self.pos + 2 > self.data.len() {
            return None;
        }
        let slice = &self.data[self.pos..self.pos + 2];
        self.pos += 1;
        Some(slice)
    }
}
```

---

## ข้อ 3 - Type-State Pattern

```rust
impl Document<Draft> {
    pub fn publish(self) -> Result<Document<Published>, &'static str> {
        if self.title.trim().is_empty() || self.body.trim().is_empty() {
            return Err("title และ body ห้ามว่าง");
        }
        Ok(Document {
            title: self.title,
            body: self.body,
            _state: PhantomData,
        })
    }
}

impl Document<Published> {
    pub fn render(&self) -> String {
        format!("# {}\n{}", self.title, self.body)
    }
}
```

---

## ข้อ 4 - Const Generics (`FixedStack<T, N>`)

```rust
impl<T, const N: usize> FixedStack<T, N> {
    pub fn push(&mut self, value: T) -> Result<(), T> {
        if self.len == N {
            return Err(value);
        }
        self.buf[self.len] = Some(value);
        self.len += 1;
        Ok(())
    }

    pub fn pop(&mut self) -> Option<T> {
        if self.len == 0 {
            return None;
        }
        self.len -= 1;
        self.buf[self.len].take()
    }
}
```

---

## ข้อ 5 - Higher-Order Closure Combinator (`compose`)

```rust
pub fn ex05_compose<A, B, C, F, G>(f: F, g: G) -> impl Fn(A) -> C
where
    F: Fn(A) -> B,
    G: Fn(B) -> C,
{
    move |x| g(f(x))
}
```

---

## ข้อ 6 - Custom Iterator (`Fibonacci`)

```rust
impl Iterator for Fibonacci {
    type Item = u64;

    fn next(&mut self) -> Option<Self::Item> {
        let current = self.curr?;
        let new_next = self.next.and_then(|n| current.checked_add(n));
        self.curr = self.next;
        self.next = new_next;
        Some(current)
    }
}
```

---

## ข้อ 7 - `Cow<'a, str>` Zero-Copy Sanitizer

```rust
pub fn ex07_collapse_spaces(input: &str) -> Cow<'_, str> {
    if !input.contains("  ") {
        return Cow::Borrowed(input);
    }
    let mut out = String::with_capacity(input.len());
    let mut prev_space = false;
    for ch in input.chars() {
        if ch == ' ' {
            if !prev_space {
                out.push(' ');
            }
            prev_space = true;
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    Cow::Owned(out)
}
```

---

## ข้อ 8 - Interior Mutability Memoization (`RefCell`)

```rust
impl MemoSquare {
    pub fn square(&self, n: i32) -> i32 {
        if let Some(&cached) = self.cache.borrow().get(&n) {
            self.hits.set(self.hits.get() + 1);
            return cached;
        }
        let result = n * n;
        self.cache.borrow_mut().insert(n, result);
        result
    }
}
```

**ข้อควรระวัง:** ต้องปล่อย `Ref` จาก `self.cache.borrow()` ให้จบก่อนเรียก `self.cache.borrow_mut()` ไม่งั้น `RefCell` จะ panic!

---

## ข้อ 9 - Safe Wrapper over Raw Pointers

```rust
pub fn ex09_swap_pair<T>(slice: &mut [T], i: usize, j: usize) -> Result<(), &'static str> {
    if i >= slice.len() || j >= slice.len() {
        return Err("index out of bounds");
    }
    if i == j {
        return Ok(());
    }
    let ptr = slice.as_mut_ptr();
    // SAFETY:
    // 1. เช็ค `i < slice.len()` และ `j < slice.len()` แล้ว ทั้งสอง pointer อยู่ในขอบเขตและ aligned
    // 2. เช็ค `i != j` แล้ว ดังนั้นตำแหน่งทั้งสองไม่ทับซ้อนกัน
    unsafe {
        std::ptr::swap(ptr.add(i), ptr.add(j));
    }
    Ok(())
}
```

---

## ข้อ 10 - Scoped Threads Parallel Sum

```rust
pub fn ex10_parallel_sum(nums: &[i64], workers: usize) -> i64 {
    if nums.is_empty() {
        return 0;
    }
    let workers = workers.max(1);
    let chunk_size = nums.len().div_ceil(workers);
    std::thread::scope(|s| {
        let handles: Vec<_> = nums
            .chunks(chunk_size)
            .map(|chunk| s.spawn(|| chunk.iter().sum::<i64>()))
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).sum()
    })
}
```

---

## ข้อ 11 - Lock-Free `AtomicMax`

```rust
use std::sync::atomic::Ordering;

impl AtomicMax {
    pub fn observe(&self, value: u64) {
        self.max.fetch_max(value, Ordering::AcqRel);
    }

    pub fn get(&self) -> u64 {
        self.max.load(Ordering::Acquire)
    }
}
```

*(หรือเขียนด้วย CAS loop `compare_exchange_weak` เพื่อฝึกกลไกภายในก็ได้ผลลัพธ์เหมือนกัน!)*

---

## ข้อ 12 - Custom `Future` + `Waker`

```rust
impl Future for CountdownFuture {
    type Output = i32;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        if self.remaining == 0 {
            Poll::Ready(self.output)
        } else {
            self.remaining -= 1;
            cx.waker().wake_by_ref();
            Poll::Pending
        }
    }
}
```

**หมายเหตุ:** `CountdownFuture` implement `Unpin` โดยอัตโนมัติ (เพราะ field เป็น `usize` และ `i32` ล้วน) จึงแก้ไข `self.remaining` ผ่าน `mut self: Pin<&mut Self>` ได้โดยไม่ต้องใช้ `unsafe`!
