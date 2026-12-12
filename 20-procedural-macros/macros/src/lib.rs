//! Procedural Macro Crate (Pure `proc_macro` — ไม่ต้องใช้ external crate เพื่อเข้าใจกลไกแท้จริง!)
//!
//! Procedural Macro คือฟังก์ชัน Rust ที่ถูกรัน **โดย compiler ตอน compile time**:
//!   รับ `proc_macro::TokenStream` -> วิเคราะห์/แปลง token -> คืน `proc_macro::TokenStream` ใหม่!
//!
//! ในงาน production จริง เรามักใช้ crate `syn` (parse AST) + `quote` (สร้าง TokenStream)
//! แต่การเขียนด้วย `proc_macro::TokenTree` ตรง ๆ ในบทนี้จะทำให้เข้าใจกลไกเบื้องหลังอย่างทะลุปรุโปร่ง!
//!
//! ครบทั้ง 3 ประเภทของ Procedural Macros:
//! 1. Derive Macro:        `#[derive(Describe)]`
//! 2. Attribute Macro:     `#[trace_call]`
//! 3. Function-like Macro: `make_status_codes!(...)`

extern crate proc_macro;

use proc_macro::{Delimiter, TokenStream, TokenTree};

// ---------------------------------------------------------------------------
// 1. Custom Derive Macro: `#[derive(Describe)]`
// ---------------------------------------------------------------------------
// อ่านชื่อ struct และชื่อ field ทั้งหมดจาก TokenStream แล้ว generate method:
//   `impl MyStruct { pub fn describe_fields() -> (&'static str, &'static [&'static str]) { ... } }`

#[proc_macro_derive(Describe)]
pub fn derive_describe(input: TokenStream) -> TokenStream {
    let tokens: Vec<TokenTree> = input.into_iter().collect();

    // หาคำว่า `struct` แล้วหยิบ token ถัดไปเป็นชื่อ struct
    let mut struct_name = None;
    let mut fields = Vec::new();

    let mut i = 0;
    while i < tokens.len() {
        if let TokenTree::Ident(ident) = &tokens[i]
            && ident.to_string() == "struct"
            && let Some(TokenTree::Ident(name)) = tokens.get(i + 1)
        {
            struct_name = Some(name.to_string());
            i += 2;
            continue;
        }

        // ค้นหา `{ field1: Type1, field2: Type2 }`
        if let TokenTree::Group(group) = &tokens[i]
            && group.delimiter() == Delimiter::Brace
        {
            let inner: Vec<TokenTree> = group.stream().into_iter().collect();
            // ชื่อ field คือ Ident ที่อยู่หน้าเครื่องหมาย `:` (และไม่ใช่ `::`)
            for j in 0..inner.len() {
                if let (TokenTree::Ident(field_ident), Some(TokenTree::Punct(p))) =
                    (&inner[j], inner.get(j + 1))
                    && p.as_char() == ':'
                {
                    let is_double_colon = matches!(
                        inner.get(j + 2),
                        Some(TokenTree::Punct(p2)) if p2.as_char() == ':'
                    );
                    if !is_double_colon {
                        fields.push(field_ident.to_string());
                    }
                }
            }
            break;
        }
        i += 1;
    }

    let struct_name = struct_name.expect("#[derive(Describe)] รองรับเฉพาะ struct");
    let field_literals = fields
        .iter()
        .map(|f| format!("{f:?}"))
        .collect::<Vec<_>>()
        .join(", ");

    let generated = format!(
        r#"
        impl {struct_name} {{
            pub const fn struct_name() -> &'static str {{
                {struct_name:?}
            }}

            pub const fn field_names() -> &'static [&'static str] {{
                &[{field_literals}]
            }}
        }}
        "#
    );

    generated
        .parse()
        .expect("generated code ต้องเป็น valid Rust syntax")
}

// ---------------------------------------------------------------------------
// 2. Attribute Macro: `#[trace_call]`
// ---------------------------------------------------------------------------
// แทรกโค้ดพิมพ์ `[trace_call] entering <fn_name>` ไว้ด้านบนสุดของ body ฟังก์ชันอัตโนมัติ!

#[proc_macro_attribute]
pub fn trace_call(_attr: TokenStream, item: TokenStream) -> TokenStream {
    let tokens: Vec<TokenTree> = item.into_iter().collect();

    // หาชื่อฟังก์ชันหลัง keyword `fn`
    let mut fn_name = String::from("<unknown>");
    for i in 0..tokens.len() {
        if let TokenTree::Ident(ident) = &tokens[i]
            && ident.to_string() == "fn"
            && let Some(TokenTree::Ident(name)) = tokens.get(i + 1)
        {
            fn_name = name.to_string();
            break;
        }
    }

    // แทนที่ `{ body }` ตัวสุดท้ายของฟังก์ชันด้วยการแทรก `println!` นำหน้า
    let mut out = Vec::with_capacity(tokens.len());
    let last_idx = tokens.len().saturating_sub(1);
    for (idx, tt) in tokens.into_iter().enumerate() {
        if idx == last_idx
            && let TokenTree::Group(ref group) = tt
            && group.delimiter() == Delimiter::Brace
        {
            let prefix: TokenStream =
                format!("println!(\"  [trace_call] -> calling `{fn_name}`\");")
                    .parse()
                    .unwrap();
            let mut new_body = TokenStream::new();
            new_body.extend(prefix);
            new_body.extend(group.stream());
            out.push(TokenTree::Group(proc_macro::Group::new(
                Delimiter::Brace,
                new_body,
            )));
        } else {
            out.push(tt);
        }
    }

    out.into_iter().collect()
}

// ---------------------------------------------------------------------------
// 3. Function-Like Procedural Macro: `make_status_codes!(OK = 200, NOT_FOUND = 404)`
// ---------------------------------------------------------------------------
// สร้าง `const` + helper function `status_name(code: u16) -> Option<&'static str>` ตอน compile time!

#[proc_macro]
pub fn make_status_codes(input: TokenStream) -> TokenStream {
    let tokens: Vec<TokenTree> = input.into_iter().collect();
    let mut entries: Vec<(String, String)> = Vec::new();

    // Parse รูปแบบ `IDENT = LITERAL` คั่นด้วย `,`
    let mut i = 0;
    while i < tokens.len() {
        if let TokenTree::Punct(p) = &tokens[i]
            && p.as_char() == ','
        {
            i += 1;
            continue;
        }
        let name = match tokens.get(i) {
            Some(TokenTree::Ident(id)) => id.to_string(),
            _ => panic!("คาดหวังชื่อ status code (Ident)"),
        };
        match tokens.get(i + 1) {
            Some(TokenTree::Punct(p)) if p.as_char() == '=' => {}
            _ => panic!("คาดหวังเครื่องหมาย `=` หลัง `{name}`"),
        }
        let code = match tokens.get(i + 2) {
            Some(TokenTree::Literal(lit)) => lit.to_string(),
            _ => panic!("คาดหวังตัวเลขหลัง `{name} =`"),
        };
        entries.push((name, code));
        i += 3;
    }

    let mut generated = String::new();
    for (name, code) in &entries {
        generated.push_str(&format!("pub const {name}: u16 = {code};\n"));
    }

    generated
        .push_str("pub fn status_name(code: u16) -> Option<&'static str> {\n    match code {\n");
    for (name, code) in &entries {
        generated.push_str(&format!("        {code} => Some({name:?}),\n"));
    }
    generated.push_str("        _ => None,\n    }\n}\n");

    generated
        .parse()
        .expect("generated status code Rust syntax error")
}
