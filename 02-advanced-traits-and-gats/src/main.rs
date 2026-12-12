// บทที่ 02: Advanced Traits & GATs (Generic Associated Types)
//
// Trait system ของ Rust คือหัวใจของการออกแบบ API ที่ปลอดภัยและยืดหยุ่นแบบ zero-cost
// ในบทนี้เราจะได้เรียนรู้:
// 1. Associated Types vs Generic Type Parameters — เลือกใช้อันไหนเมื่อไหร่
// 2. Generic Associated Types (GATs) — Associated type ที่มี `<'a>` หรือ `<T>` ของตัวเองได้
// 3. Supertraits & Fully Qualified Syntax (UFCS) — แก้ชื่อ method ซ้ำกันระหว่าง trait
// 4. Blanket Implementations & Coherence / Orphan Rule
// 5. Sealed Trait Pattern — ป้องกันไม่ให้ crate ภายนอก implement trait ของเรา

use std::fmt;

fn main() {
    println!("=== 1. Associated Types vs Generic Parameters ===");
    associated_vs_generic_demo();

    println!("\n=== 2. Generic Associated Types (GATs) — Lending Iterator ===");
    gat_demo();

    println!("\n=== 3. Supertraits & Fully Qualified Syntax (UFCS) ===");
    supertrait_and_ufcs_demo();

    println!("\n=== 4. Blanket Implementations & Extension Trait ===");
    blanket_impl_demo();

    println!("\n=== 5. Sealed Trait Pattern ===");
    sealed_trait_demo();
}

// ---------------------------------------------------------------------------
// 1. Associated Types vs Generic Parameters
// ---------------------------------------------------------------------------
// กฎทอง:
// - ใช้ **Associated Type** เมื่อ 1 struct ควรมี implementation ของ trait นี้ได้ *แบบเดียว*
//   (เช่น `Iterator::Item` หรือ `Graph::Node`) -> ผู้เรียกไม่ต้องระบุ type ซ้ำซ้อน
// - ใช้ **Generic Parameter** (`trait Convert<T>`) เมื่อ 1 struct ต้อง implement ได้ *หลายแบบ*
//   (เช่น `From<i32>`, `From<String>`)

trait Store {
    type Key;
    type Value;

    fn get(&self, key: &Self::Key) -> Option<&Self::Value>;
    fn set(&mut self, key: Self::Key, value: Self::Value);
}

struct VecStore {
    entries: Vec<(String, i32)>,
}

impl Store for VecStore {
    type Key = String;
    type Value = i32;

    fn get(&self, key: &Self::Key) -> Option<&Self::Value> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    fn set(&mut self, key: Self::Key, value: Self::Value) {
        if let Some((_, v)) = self.entries.iter_mut().find(|(k, _)| *k == key) {
            *v = value;
        } else {
            self.entries.push((key, value));
        }
    }
}

fn associated_vs_generic_demo() {
    let mut store = VecStore { entries: vec![] };
    store.set("score".to_string(), 100);
    store.set("score".to_string(), 250);
    println!("score = {:?}", store.get(&"score".to_string()));
}

// ---------------------------------------------------------------------------
// 2. Generic Associated Types (GATs)
// ---------------------------------------------------------------------------
// `std::iter::Iterator` คืน `Self::Item` ที่ *ห้าม* ยืมจาก `&mut self`
// เพราะ Item ถูกประกาศไว้โดยไม่มี lifetime parameter
// แต่ GATs เปิดทางให้เขียน `type Item<'a> where Self: 'a;` ได้!
// นี่คือ pattern "Lending Iterator" (เช่น อ่าน sliding window หรือ reuse buffer)

trait LendingIterator {
    type Item<'a>
    where
        Self: 'a;

    fn next(&mut self) -> Option<Self::Item<'_>>;
}

/// Sliding window แบบ mutable ที่ยืม slice ย่อยจาก buffer เดิมทีละช่วง
struct WindowsMut<'data, T> {
    slice: &'data mut [T],
    window_size: usize,
    pos: usize,
}

impl<'data, T> WindowsMut<'data, T> {
    fn new(slice: &'data mut [T], window_size: usize) -> Self {
        assert!(window_size > 0, "window_size ต้องมากกว่า 0");
        Self {
            slice,
            window_size,
            pos: 0,
        }
    }
}

impl<T> LendingIterator for WindowsMut<'_, T> {
    // Item ผูก lifetime `'a` กับการยืม `&'a mut self` ในแต่ละครั้งที่เรียก next()
    type Item<'a>
        = &'a mut [T]
    where
        Self: 'a;

    fn next(&mut self) -> Option<Self::Item<'_>> {
        let end = self.pos + self.window_size;
        if end > self.slice.len() {
            return None;
        }
        let start = self.pos;
        self.pos += 1;
        Some(&mut self.slice[start..end])
    }
}

fn gat_demo() {
    let mut nums = [1, 2, 3, 4, 5];
    let mut windows = WindowsMut::new(&mut nums, 2);

    // แต่ละรอบเรายืม &mut [i32] ออกมาแก้ไขได้ แล้วต้องปล่อยก่อนเรียก next() รอบถัดไป
    while let Some(win) = windows.next() {
        win[0] += 10;
        println!("window ที่แก้แล้ว: {win:?}");
    }
    println!("array สุดท้าย: {nums:?}");
}

// ---------------------------------------------------------------------------
// 3. Supertraits & Fully Qualified Syntax (UFCS)
// ---------------------------------------------------------------------------
// `trait OutlinePrint: fmt::Display` แปลว่า ใครจะ implement OutlinePrint
// ต้อง implement `fmt::Display` มาก่อนแล้ว

trait OutlinePrint: fmt::Display {
    fn outline_string(&self) -> String {
        let output = self.to_string();
        let border = "*".repeat(output.len() + 4);
        format!("{border}\n* {output} *\n{border}")
    }
}

trait Pilot {
    fn fly(&self) -> &'static str;
}

trait Wizard {
    fn fly(&self) -> &'static str;
}

struct Human {
    name: String,
}

impl fmt::Display for Human {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Human({})", self.name)
    }
}

impl OutlinePrint for Human {}

impl Pilot for Human {
    fn fly(&self) -> &'static str {
        "กัปตันนำเครื่องขึ้น!"
    }
}

impl Wizard for Human {
    fn fly(&self) -> &'static str {
        "ร่ายเวทลอยตัว!"
    }
}

impl Human {
    fn fly(&self) -> &'static str {
        "โบกแขนไปมา (ยังบินไม่ได้)"
    }
}

fn supertrait_and_ufcs_demo() {
    let person = Human {
        name: "Somchai".to_string(),
    };
    println!("{}", person.outline_string());
    // เรียก method ของ struct เอง
    println!("Human::fly  -> {}", person.fly());
    // เรียก method ของแต่ละ trait อย่างชัดเจนด้วย UFCS (`<Type as Trait>::method`)
    println!("Pilot::fly  -> {}", <Human as Pilot>::fly(&person));
    println!("Wizard::fly -> {}", <Human as Wizard>::fly(&person));
}

// ---------------------------------------------------------------------------
// 4. Blanket Implementations & Extension Trait Pattern
// ---------------------------------------------------------------------------
// Blanket impl: implement trait ให้กับทุก type `T` ที่ตรงตามเงื่อนไข (bound)
// เช่น `impl<T: Display> ToString for T` ใน stdlib
// ส่วน Orphan Rule ป้องกันไม่ให้ implement foreign trait ให้ foreign type
// แต่เราสามารถสร้าง *local* Extension Trait แล้ว blanket impl ให้ foreign type ได้!

trait SummaryExt {
    fn summarize_capped(&self, max_chars: usize) -> String;
}

impl<T: fmt::Display> SummaryExt for T {
    fn summarize_capped(&self, max_chars: usize) -> String {
        let s = self.to_string();
        let count = s.chars().count();
        if count <= max_chars {
            s
        } else {
            let truncated: String = s.chars().take(max_chars.saturating_sub(3)).collect();
            format!("{truncated}...")
        }
    }
}

fn blanket_impl_demo() {
    // ใช้ได้กับทุก type ที่ implement Display โดยไม่ต้องแก้ type ต้นทางเลย!
    println!("i32 summary:    {}", 123456789.summarize_capped(6));
    println!(
        "String summary: {}",
        "Rust Advanced Traits".summarize_capped(12)
    );
}

// ---------------------------------------------------------------------------
// 5. Sealed Trait Pattern
// ---------------------------------------------------------------------------
// ต้องการให้ผู้ใช้ *เรียกใช้* trait ของเราได้ แต่ *ห้าม* implement เองจากภายนอก module/crate
// เคล็ดลับ: ใช้ private supertrait `private::Sealed` ที่คนนอกมองไม่เห็น!
// ข้อดี: เราเพิ่ม method ใหม่ใน trait อนาคตได้โดยไม่ถือเป็น breaking change

mod sealed_api {
    mod private {
        pub trait Sealed {}
        impl Sealed for u8 {}
        impl Sealed for u16 {}
        impl Sealed for u32 {}
    }

    pub trait ByteWidth: private::Sealed {
        fn byte_width() -> usize;
    }

    impl ByteWidth for u8 {
        fn byte_width() -> usize {
            1
        }
    }

    impl ByteWidth for u16 {
        fn byte_width() -> usize {
            2
        }
    }

    impl ByteWidth for u32 {
        fn byte_width() -> usize {
            4
        }
    }
}

fn sealed_trait_demo() {
    use sealed_api::ByteWidth;
    println!("u8  bytes = {}", u8::byte_width());
    println!("u16 bytes = {}", u16::byte_width());
    println!("u32 bytes = {}", u32::byte_width());
    // ถ้าคนนอกพยายาม `impl ByteWidth for u64` -> compile error เพราะ private::Sealed เข้าถึงไม่ได้!
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lending_iterator_windows_mut() {
        let mut data = [1, 2, 3, 4];
        let mut w = WindowsMut::new(&mut data, 2);
        let mut seen = 0;
        while let Some(slice) = w.next() {
            slice[0] *= 2;
            seen += 1;
        }
        assert_eq!(seen, 3);
        assert_eq!(data, [2, 4, 6, 4]);
    }

    #[test]
    fn test_ufcs_dispatch() {
        let h = Human {
            name: "A".to_string(),
        };
        assert_ne!(<Human as Pilot>::fly(&h), <Human as Wizard>::fly(&h));
        assert_ne!(h.fly(), <Human as Pilot>::fly(&h));
    }

    #[test]
    fn test_blanket_summary_ext() {
        assert_eq!("hello".summarize_capped(10), "hello");
        assert_eq!("hello world".summarize_capped(8), "hello...");
    }

    #[test]
    fn test_sealed_trait() {
        use sealed_api::ByteWidth;
        assert_eq!(u8::byte_width(), 1);
        assert_eq!(u32::byte_width(), 4);
    }
}
