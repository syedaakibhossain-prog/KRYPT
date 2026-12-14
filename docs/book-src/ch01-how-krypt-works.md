# 1. How Krypt Works

Krypt is an **Ahead-of-Time (AOT)** compiled systems language. Unlike Python, there is no interpreter or runtime garbage collector; unlike C, memory ownership, move semantics, and reference aliasing are verified **at compile time** before any machine code is generated.

### Compilation Pipeline

```text
  source.kr  (+ imported .kr modules)
     │
     ▼
  1. Lexer          Converts indentation into INDENT / DEDENT tokens (rejects tabs)
     │
     ▼
  2. Parser         Builds a strongly-typed Abstract Syntax Tree (AST)
     │
     ▼
  3. Type & Borrow  Infers types, checks Move semantics, & / &mut aliasing, traits,
     Checker        generics, and unsafe boundaries
     │
     ▼
  4. C99 Codegen    Lowers AST into readable ISO C99 + deterministic RAII drops
     │
     ▼
  5. GCC Backend    Compiles C99 (-std=c99 -O2) into a native binary
```

### Krypt Compared to Python, Rust, and C

| Concept | Python | C | Rust | **Krypt** |
|---------|--------|---|------|-----------|
| Blocks | Indentation (`:`) | `{ ... }` | `{ ... }` | **Indentation (`:`)** |
| Memory Model | Tracing GC / Refcounting | Manual `malloc`/`free` | Ownership + Lifetimes | **Ownership + Simplified Borrowing (no `'a` annotations)** |
| Typing | Dynamic (runtime) | Static (weak) | Static (strong) | **Static (strong, type-inferred locals)** |
| Null / Errors | `None` / Exceptions | `NULL` / error codes | `Option` / `Result` / `?` | **`Option[T]` / `Result[T, E]` / `?`** |
| Generics Syntax | `list[int]` | Macros / `void*` | `Vec<T>` | **`Vec[T]` (square brackets)** |
| Backend | Bytecode VM | Machine code | LLVM | **ISO C99 + `gcc` (native binary)** |

### Key Architectural Guarantees

- **Zero Garbage Collector**: Heap values (`String`, `Vec[T]`, `Box[T]`, `HashMap[K, V]`) are freed deterministically when their owning variable leaves scope. The compiler tracks move state and emits automatic cleanup code.
- **Compile-Time Memory Safety**: Use-after-move, mutating while borrowed, multiple simultaneous `&mut` borrows, and returning references to local stack variables are all caught by `kryptc` before compilation finishes.
- **Inspectable Output**: Because `kryptc` lowers Krypt to standard C99, you can run `kryptc emit-c file.kr` at any time to see the exact C structs, vtables, and `drop` logic generated for your program.
