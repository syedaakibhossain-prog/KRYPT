# 1. How Krypt Works

Krypt is an **Ahead-of-Time (AOT)** compiled language. Unlike Python, there is no interpreter or runtime garbage collector; unlike C, memory ownership and aliasing rules are verified at compile time before any machine code is generated.

### Compilation Pipeline

```text
  source.kr
     │
     ▼
  1. Lexer          Converts indentation into INDENT / DEDENT tokens
     │
     ▼
  2. Parser         Builds a strongly-typed Abstract Syntax Tree (AST)
     │
     ▼
  3. Type & Borrow  Infers types, checks Move semantics & & / &mut aliasing rules
     Checker
     │
     ▼
  4. C99 Codegen    Lowers AST into readable ISO C99 + deterministic RAII drops
     │
     ▼
  5. GCC Backend    Compiles C99 (-std=c99 -O2) into a native executable
```

### Key Architectural Guarantees

- **Zero Garbage Collector**: Heap values (such as `String`) are freed deterministically when their owning variable goes out of scope. The compiler emits companion ownership flags and `drop` calls automatically.
- **Compile-Time Memory Safety**: Use-after-move, mutating while borrowed, multiple simultaneous `&mut` borrows, and returning references to local stack variables are all rejected before code generation.
- **Inspectable Output**: Because `kryptc` compiles through standard C99, you can inspect the exact C code generated for any Krypt program using `kryptc emit-c`.
