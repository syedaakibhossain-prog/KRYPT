# 18. Low-Level Systems & C FFI (`unsafe`, Raw Pointers, `extern "C"`)

Krypt isolates low-level memory operations inside `unsafe:` blocks (or `unsafe def` functions):

```krypt
extern "C":
    def abs(x: i32) -> i32
    def malloc(size: usize) -> *mut u8
    def free(ptr: *mut u8)

def main():
    let mut n: i32 = -42
    let p: *mut i32 = &mut n as *mut i32
    unsafe:
        *p = abs(*p)
        let buf = malloc(16 as usize)
        free(buf)
```

Rules enforced by `kryptc`:
- Creating raw pointers (`&x as *T`) and calling `.is_null()` are safe.
- Dereferencing `*ptr`, writing `*ptr = val`, `.offset(n)`, and calling `extern "C"` or `unsafe def` functions require an `unsafe:` block.
