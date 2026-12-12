# Setup Guide - ตั้งค่าเครื่องมือสำหรับ Advanced Rust

คู่มือนี้สมมติว่าคุณมี Rust พื้นฐานพร้อมอยู่แล้ว (ถ้ายัง แนะนำให้เริ่มจาก [Rust-101](https://github.com/HazySprite/Rust-101) ก่อน) และจะพาตั้งค่าเครื่องมือระดับสูงที่ใช้จริงในงาน Systems Programming, Unsafe Auditing และ Performance Tuning

## 1. ตรวจสอบ Rust Toolchain (ต้องรองรับ Edition 2024)

โปรเจคนี้ใช้ **Rust Edition 2024** (แนะนำ Rust **1.85+** ขึ้นไป)

```bash
rustup update stable
rustc --version
cargo --version
```

ถ้ายังไม่ได้ติดตั้ง `rustup`:

```bash
# macOS / Linux
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

## 2. ติดตั้ง Components มาตรฐานที่ควรมี

```bash
rustup component add clippy rustfmt rust-src
```

### ติดตั้ง Nightly + Miri (สำคัญมากสำหรับบท Unsafe & Atomics!)

**Miri** คือ interpreter ที่จำลองการรันโค้ด Rust เพื่อตรวจจับ **Undefined Behavior (UB)** เช่น use-after-free, aliasing violations (Stacked Borrows / Tree Borrows), data races และ memory leaks

```bash
rustup toolchain install nightly
rustup +nightly component add miri
```

ลองรัน Miri กับบท Unsafe หรือ Custom Smart Pointers:

```bash
cd 10-unsafe-rust-and-raw-pointers
cargo +nightly miri run
cargo +nightly miri test
```

## 3. Cargo Subcommands ยอดนิยมสำหรับระดับ Advance

เครื่องมือเหล่านี้ไม่ได้บังคับใช้ในการรันบทเรียนใน repo นี้ (ทุกบทใช้ pure `std` 100% รันได้ทันทีไม่ต้องโหลด crate เพิ่ม) แต่มีประโยชน์มากเมื่อลงงานจริง:

```bash
# ดูโค้ดที่ macro ขยายออกมาแล้ว (มีประโยชน์มากกับบท 19 และ 20)
cargo install cargo-expand

# รัน test เร็วขึ้นและแสดงผลสวยกว่า cargo test ปกติ
cargo install cargo-nextest

# สร้าง Flamegraph หาคอขวด CPU (บท 23)
cargo install flamegraph

# ดู assembly ที่ compiler generate ออกมาเพื่อเช็ค zero-cost abstraction
cargo install cargo-show-asm

# ตรวจสอบช่องโหว่ความปลอดภัยและ license ของ dependencies
cargo install cargo-audit cargo-deny
```

## 4. คำสั่ง Cargo Workspace ที่ใช้ใน Repo นี้

Repo นี้ใช้ **Cargo Workspace** ทำให้ทุกบทแชร์ `target/` เดียวกัน (ประหยัดพื้นที่และ build เร็วขึ้น) แต่คุณก็ยัง `cd` เข้าไปรันทีละบทเหมือน `Rust-101` ได้เช่นกัน:

```bash
# รันบทที่ต้องการจาก root workspace
cargo run -p advanced-lifetimes
cargo run -p capstone-kv-server

# หรือเข้าไปรันในโฟลเดอร์ของบทนั้นตรง ๆ
cd 18-async-internals-and-executor
cargo run

# รัน unit test + integration test + doctest ทุกบทพร้อมกัน
cargo test --workspace

# ตรวจ lint เข้มงวดทั้ง workspace
cargo clippy --workspace --all-targets

# จัด format โค้ดทั้ง workspace
cargo fmt --all

# สร้างและเปิดเอกสาร API docs
cargo doc --workspace --no-deps --open
```

## 5. ทำแบบฝึกหัด (`exercises/`)

โฟลเดอร์ `exercises/` ถูกแยกออกจาก workspace หลัก (ผ่าน `exclude`) เพื่อไม่ให้ `cargo test --workspace` fail จาก `todo!()`:

```bash
cd exercises
cargo test
```

## 6. ตั้งค่า Editor สำหรับ Advanced Rust

### VS Code + rust-analyzer

แนะนำเพิ่ม settings เหล่านี้ใน `.vscode/settings.json` เพื่อเห็นข้อมูล type, lifetime และ memory layout ชัดเจนขึ้น:

```json
{
  "rust-analyzer.check.command": "clippy",
  "rust-analyzer.inlayHints.lifetimeElisionHints.enable": "skip_trivial",
  "rust-analyzer.inlayHints.closureCaptureHints.enable": true,
  "rust-analyzer.inlayHints.bindingModeHints.enable": true,
  "rust-analyzer.hover.memoryLayout.enable": true,
  "rust-analyzer.procMacro.enable": true
}
```

- `hover.memoryLayout.enable`: เอาเมาส์ชี้ที่ struct/enum แล้วจะเห็น **size**, **align**, และ **field offset** ทันที (สุดยอดมากสำหรับบท 08!)
- `lifetimeElisionHints`: แสดง lifetime ที่ compiler เติมให้โดยอัตโนมัติ (ช่วยให้เข้าใจบท 01 เร็วขึ้นมาก)
- `closureCaptureHints`: แสดงให้เห็นว่า closure จับตัวแปรแบบ `&`, `&mut`, หรือ `move` (บท 05)

## 7. ปัญหาที่เจอบ่อย

**รัน `cargo` บน macOS แล้วเจอ `Library not loaded: .../libllhttp...`**
- เกิดจากติดตั้ง Rust ผ่าน Homebrew แล้ว library ของ Homebrew (`libgit2`/`llhttp`) เวอร์ชันไม่ตรงกัน
- แนะนำเปลี่ยนมาใช้ **`rustup`** (วิธี official ของ Rust) หรืออัปเดต Homebrew (`brew upgrade libgit2 rust`)

**รัน `cargo +nightly miri test` แล้วช้า**
- เป็นเรื่องปกติ เพราะ Miri จำลองทุกคำสั่งระดับ MIR เพื่อเช็ค UB ทุก pointer access แนะนำลดขนาด loop ใน test หรือใช้ `#[cfg(miri)]` ปรับจำนวนรอบ
