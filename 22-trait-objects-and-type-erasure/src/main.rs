// บทที่ 22: Trait Objects (`dyn Trait`), Vtables, Dyn Compatibility และ Type Erasure
//
// ใน Rust-101 เราใช้ `Box<dyn Trait>` เพื่อเก็บหลาย struct ไว้ใน Vec เดียวกันได้
// บทนี้จะเจาะลึกกลไกเบื้องหลังและเทคนิคแก้ข้อจำกัดของ `dyn Trait`:
// 1. **Fat Pointer & Vtable**: ทำไม `&dyn Trait` ถึงใหญ่เป็น 2 เท่าของ `&T` (16 bytes บน 64-bit)
// 2. **Dyn Compatibility** (เดิมชื่อ Object Safety) และเทคนิค `where Self: Sized` เพื่อยกเว้นบาง method
// 3. **Cloneable Trait Object (`clone_box` pattern)** — ทำยังไงให้ `Box<dyn Plugin>` clone ได้!
// 4. **Downcasting ด้วย `std::any::Any`** — แปลง `dyn Plugin` กลับเป็น concrete type ตอน runtime
// 5. **Enum Dispatch vs `dyn Trait`** — เปรียบเทียบ trade-off ด้าน performance และ extensibility

use std::any::Any;
use std::mem::size_of;

fn main() {
    println!("=== 1. ขนาด Fat Pointer (&dyn Trait = data_ptr + vtable_ptr) ===");
    fat_pointer_demo();

    println!("\n=== 2. Dyn Compatibility + where Self: Sized + Cloneable Box<dyn Plugin> ===");
    plugin_registry_demo();

    println!("\n=== 3. Downcasting ผ่าน std::any::Any ===");
    downcasting_demo();

    println!("\n=== 4. Enum Dispatch vs Dynamic Dispatch ===");
    enum_dispatch_demo();
}

// ---------------------------------------------------------------------------
// 1. Fat Pointer Layout
// ---------------------------------------------------------------------------
// `&ConcreteType`      = 1 pointer (8 bytes): ชี้ไปที่ข้อมูล
// `&dyn Trait`         = 2 pointers (16 bytes): [data_ptr, vtable_ptr]
// `Box<dyn Trait>`     = 2 pointers (16 bytes): เช่นกัน!
// Vtable เก็บ: destructor (drop_in_place), size, align และ function pointers ของทุก method ใน trait

trait Greeter {
    fn greet(&self) -> &'static str;
}

struct ThaiGreeter;
impl Greeter for ThaiGreeter {
    fn greet(&self) -> &'static str {
        "สวัสดีครับ"
    }
}

fn fat_pointer_demo() {
    let g: &dyn Greeter = &ThaiGreeter;
    println!("เรียกผ่าน &dyn Greeter: {}", g.greet());
    println!(
        "size_of::<&ThaiGreeter>()     = {} bytes (thin pointer)",
        size_of::<&ThaiGreeter>()
    );
    println!(
        "size_of::<&dyn Greeter>()     = {} bytes (fat pointer: data + vtable)",
        size_of::<&dyn Greeter>()
    );
    println!(
        "size_of::<Box<dyn Greeter>>() = {} bytes (fat pointer)",
        size_of::<Box<dyn Greeter>>()
    );
}

// ---------------------------------------------------------------------------
// 2. Dyn Compatibility + `where Self: Sized` + Cloneable Trait Object
// ---------------------------------------------------------------------------
// กฎ Dyn Compatibility (เดิมเรียก Object Safety):
// Trait จะใช้เป็น `dyn Trait` ไม่ได้ถ้ามี method ที่:
//   - คืนค่า `Self` โดยตรง (เช่น `Clone::clone(&self) -> Self` เพราะตอน runtime ไม่รู้ขนาด Self!)
//   - มี generic type parameter (`fn process<T>(&self, x: T)` เพราะ vtable เก็บได้จำนวนจำกัด!)
//
// วิธีแก้ระดับโปร:
// 1) ถ้า method นั้นไม่จำเป็นต้องเรียกผ่าน `dyn` -> แปะ `where Self: Sized` เพื่อซ่อนมันจาก vtable!
// 2) ถ้าอยากให้ `Box<dyn Plugin>` clone ได้ -> สร้าง helper `fn clone_box(&self) -> Box<dyn Plugin>`!

trait Plugin: Any {
    fn name(&self) -> &'static str;
    fn run(&self, input: &str) -> String;

    // วิธีทำให้ trait object clone ได้!
    fn clone_box(&self) -> Box<dyn Plugin>;

    // ช่องทางสำหรับ downcast ด้วย Any (ใน Rust 1.86+ รองรับ trait upcasting `as &dyn Any` แล้วด้วย!)
    fn as_any(&self) -> &dyn Any;

    // Method ที่มี generic ปกติจะทำให้ trait ใช้เป็น `dyn` ไม่ได้
    // แต่การใส่ `where Self: Sized` บอก compiler ว่า "ไม่ต้องเอา method นี้เข้า vtable!"
    fn run_formatted<T: std::fmt::Display>(&self, item: T) -> String
    where
        Self: Sized,
    {
        self.run(&item.to_string())
    }
}

impl Clone for Box<dyn Plugin> {
    fn clone(&self) -> Self {
        self.clone_box()
    }
}

#[derive(Clone)]
struct UppercasePlugin;

impl Plugin for UppercasePlugin {
    fn name(&self) -> &'static str {
        "uppercase"
    }
    fn run(&self, input: &str) -> String {
        input.to_uppercase()
    }
    fn clone_box(&self) -> Box<dyn Plugin> {
        Box::new(self.clone())
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[derive(Clone)]
struct PrefixPlugin {
    prefix: String,
}

impl Plugin for PrefixPlugin {
    fn name(&self) -> &'static str {
        "prefix"
    }
    fn run(&self, input: &str) -> String {
        format!("{}{}", self.prefix, input)
    }
    fn clone_box(&self) -> Box<dyn Plugin> {
        Box::new(self.clone())
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

fn plugin_registry_demo() {
    let plugins: Vec<Box<dyn Plugin>> = vec![
        Box::new(UppercasePlugin),
        Box::new(PrefixPlugin {
            prefix: "[ADV] ".into(),
        }),
    ];

    // โคลนทั้ง registry ของ `Box<dyn Plugin>` ได้!
    let cloned_plugins = plugins.clone();

    let mut text = String::from("rust type erasure");
    for plugin in &cloned_plugins {
        text = plugin.run(&text);
        println!("หลังผ่าน plugin '{}': {text}", plugin.name());
    }

    // เรียก generic method `run_formatted` ผ่าน concrete type (ที่มี Sized) ได้ปกติ!
    let direct = UppercasePlugin;
    println!(
        "เรียก generic method บน concrete type: {}",
        direct.run_formatted(2024)
    );
}

// ---------------------------------------------------------------------------
// 3. Downcasting ผ่าน `std::any::Any`
// ---------------------------------------------------------------------------

fn downcasting_demo() {
    let plugin: Box<dyn Plugin> = Box::new(PrefixPlugin {
        prefix: ">>> ".into(),
    });

    if let Some(prefix_plugin) = plugin.as_any().downcast_ref::<PrefixPlugin>() {
        println!(
            "Downcast สำเร็จ! พบ PrefixPlugin ที่มี prefix = {:?}",
            prefix_plugin.prefix
        );
    }
    assert!(plugin.as_any().downcast_ref::<UppercasePlugin>().is_none());
}

// ---------------------------------------------------------------------------
// 4. Enum Dispatch vs `dyn Trait`
// ---------------------------------------------------------------------------
// - ใช้ **`enum`** เมื่อชุดของ type **คงที่ (closed set)** -> ไม่มี heap allocation, ไม่มี vtable jump,
//   compiler inline ข้าม match ได้หมด เร็วกว่ามาก!
// - ใช้ **`dyn Trait`** เมื่อต้องการให้ **คนภายนอกเพิ่ม type ใหม่ได้ (open set / plugin system)**
//   หรือลด binary size จาก monomorphization bloat

enum ShapeEnum {
    Circle(f64),
    Rect(f64, f64),
}

impl ShapeEnum {
    fn area(&self) -> f64 {
        match self {
            ShapeEnum::Circle(r) => std::f64::consts::PI * r * r,
            ShapeEnum::Rect(w, h) => w * h,
        }
    }
}

fn enum_dispatch_demo() {
    let shapes = [ShapeEnum::Circle(2.0), ShapeEnum::Rect(3.0, 4.0)];
    let total: f64 = shapes.iter().map(ShapeEnum::area).sum();
    println!("Enum Dispatch total area = {total:.2} (0 heap alloc, inline ได้ 100%)");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cloneable_trait_object_and_downcast() {
        let p: Box<dyn Plugin> = Box::new(PrefixPlugin { prefix: "#".into() });
        let p2 = p.clone();
        assert_eq!(p2.run("rust"), "#rust");
        let concrete = p2.as_any().downcast_ref::<PrefixPlugin>().unwrap();
        assert_eq!(concrete.prefix, "#");
    }

    #[test]
    fn test_fat_pointer_is_double_thin_pointer() {
        assert_eq!(size_of::<&dyn Greeter>(), size_of::<&ThaiGreeter>() * 2);
    }
}
