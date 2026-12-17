# 18. Low-Level Systems & C FFI (`unsafe`, Raw Pointers, `extern "C"`)

Krypt gives you full C-level control when writing allocators, OS bindings, or hardware drivers, while keeping unsafe operations explicitly isolated inside **`unsafe:`** blocks (or `unsafe def` functions).

### Safe vs Unsafe Operations

- **Safe**: Creating raw pointers (`&x as *T`, `&mut x as *mut T`) and calling `.is_null()`.
- **Requires `unsafe:`**: Dereferencing `*ptr`, writing `*ptr = value`, pointer arithmetic `ptr.offset(n)`, calling `extern "C"` functions, and calling `unsafe def` functions.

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
        println("abs = {}", *p)

        let buf: *mut u8 = malloc(16 as usize)
        if not buf.is_null():
            *buf = 65 as u8
            let next_byte: *mut u8 = buf.offset(1)
            *next_byte = 0 as u8
            free(buf)
```

### Writing Safe Abstractions Over `unsafe`

Keep the unsafe block small enough to review. In the example above, the null check handles allocation failure. The 16-byte allocation makes offsets 0 and 1 valid. Both writes happen before the single call to `free`, which receives the original pointer. Neither pointer can be used after that call.

When wrapping a C function, match the target's parameter types and calling convention. Document who owns each buffer and how long the callee may keep it. If a wrapper cannot enforce a precondition, expose that obligation to its caller through an `unsafe def`. The [native interface](native-runtime.md) gives a worked example of returning and releasing a file buffer.

### Linking External C Libraries in `krypt.toml`

If you declare functions from `libm`, `sqlite3`, `SDL2`, or your own `.c`/`.a` library in `extern "C":`, configure `[build]` in `krypt.toml` (`libs = ["m"]`, `cc_flags = ["-O2"]`) and `kryptc build` / `kryptc run` passes `-lm` to `gcc` automatically.
