# KRYPT v1.0.0 native runtime

## C99 interface v1

Include `krypt_rt_v1.h` from C99 or compile a KRYPT program that imports
`std.fs`, `std.io` or `std.env`. The header provides `static inline` functions
and `KRYPT_RT_V1_VERSION == 1`. Its contract is source compatibility within v1.
A breaking change requires a new numbered header and function prefix. There
is no shared library or binary compatibility guarantee for generated types.

All input pointers must be valid for the call. Paths and environment names
are NUL-terminated strings. The caller provides writable, distinct output
slots. Operations returning errors use `NULL` for success and a borrowed
static message for failure. Do not free or use the wording of error messages
as an error code.

| Function | Contract |
|---|---|
| `krypt_rt_v1_exists(path)` | Returns 1 if the file opens for binary reading, otherwise 0. |
| `krypt_rt_v1_read_file(path, &data, &len)` | Reads a seekable file whose size fits `long`. Returns an error on short reads. |
| `krypt_rt_v1_write_file(path, data, len)` | Creates or truncates a file and writes exactly `len` bytes. Errors can leave partial output. |
| `krypt_rt_v1_read_line(stream, &data, &len)` | Borrows a `FILE*` and strips LF or CRLF. An unterminated last line succeeds. EOF before any input is an error. |
| `krypt_rt_v1_free(data)` | Releases a read buffer once. Accepts `NULL`. |
| `krypt_rt_v1_env(name)` | Returns a borrowed environment string or `NULL` if absent. Copy before changing the environment. |

Both reads return an owned, NUL-terminated buffer on success. The byte count
excludes the terminator. On failure the pointer is `NULL` and the count is
zero. KRYPT adapters transfer successful reads into `String` using the same
C allocator. KRYPT text APIs still use C string semantics for embedded NULs.

### Reading a file from C

Save this example as `read_size.c` at the repository root. Build it with `gcc -std=c99 -I runtime read_size.c -o read_size` and run it from that directory. It reports the size of `README.md` in bytes.

```c
#include "krypt_rt_v1.h"

int main(void) {
    char* data;
    size_t length;
    const char* error = krypt_rt_v1_read_file("README.md", &data, &length);
    if (error) {
        fprintf(stderr, "%s\n", error);
        return 1;
    }
    printf("%zu\n", length);
    krypt_rt_v1_free(data);
    return 0;
}
```

## Compiler integration

- `core.h`, `threads.h`, `ml.h` and `tensor_io.h` are private runtime fragments.
  The backend supplies system includes and selects fragments as needed.
- `src/stdlib.rs` maps bundled modules to source text and defines the native
  call signatures used by both checking and code generation.
- `src/codegen/` generates type-specific adapters for `Result`, `Option` and
  containers. The compiler embeds the source and runtime at build time.
  Rebuild `kryptc` after editing either directory.
- Source packages currently contain top-level functions only. Register a new
  package in `stdlib::source` and add an import and execution test. Source
  functions use ordinary KRYPT signatures and bodies.

Run `cargo test --locked` with GCC available to exercise the header and the
generated adapters.
