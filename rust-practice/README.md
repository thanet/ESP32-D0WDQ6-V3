# rust-practice — ฝึก Rust บน PC (ไม่ต้องใช้บอร์ด)

ตัวอย่างแต่ละไฟล์จำลองโค้ดจริงใน `../learn00` ให้รันบนคอมพิวเตอร์ได้ทันที
อ่านคำอธิบายคู่กันใน `docs/rust-iot-book-th.html` ภาคผนวก ก

```powershell
cd rust-practice
cargo run --example a01_variables
cargo run --example a05_match
```

| ไฟล์ | เรื่อง |
|---|---|
| a01_variables | ตัวแปร, ชนิดข้อมูล, `as`, เลขฐาน 16, บิต |
| a02_strings | `&str` / `String`, `format!`, byte string |
| a03_arrays_slices | array, slice, `Vec`, ตรวจ JPEG |
| a04_control_flow | ฟังก์ชัน, `if`/`loop`/`for`/`while` เป็น expression |
| a05_match | `match`, pattern, guard, `matches!` |
| a06_struct_impl | `struct`, `impl`, method, tuple struct, derive |
| a07_enum | `enum` มีข้อมูล, state machine |
| a08_option_result | `Option`, `Result`, `?`, `if let`, `let else` |
| a09_ownership | move, borrow `&` / `&mut`, clone |
| a10_closures_iterators | closure, `move`, iterator chain |
| a11_traits | `trait`, generic, `impl Trait`, `dyn Trait` |
| a12_threads | thread, `Arc<Mutex>`, atomic, channel |
| a13_macros | `macro_rules!` |
| a14_unsafe_ffi | raw pointer, `Option<fn>` แบบไดรเวอร์กล้อง |
| a15_modules | `mod`, `pub`, `use` |
| a16_errors | error ของตัวเอง, `anyhow`, `context` |
