# 1. How Krypt Works

The compiler reads the entry file, follows its imports and checks each concrete function. Use `kryptc check` for fast feedback, `kryptc emit-c` to inspect the generated code, and `kryptc run` to execute a program.

### Compilation pipeline

| Stage | What the compiler does | Implementation |
|---|---|---|
| Load and parse | Assigns each source snapshot a file ID, tokenizes indentation, builds an abstract syntax tree and resolves imports. Each syntax node has a file-local identity. | `source.rs`, `loader.rs`, `lexer.rs`, `parser.rs` |
| Resolve and type-check | Collects definitions, resolves calls, specializes generics and checks types, borrows and captures. The checker records types and call targets for each concrete function. | `checker/`, `stdlib.rs` |
| Analyze control flow | Builds a typed high-level representation (HIR) and a control-flow graph. The graph tracks return coverage and moves through branches, loop back edges, `break` and `continue`. | `hir.rs`, `cfg.rs`, `checker/moves.rs` |
| Plan cleanup | Determines which owned locals need cleanup at each exit. Live flags distinguish values still owned from values already moved. | `drops.rs` |
| Emit C99 | Uses the checked program, specialized functions and cleanup plan to generate one C file. It embeds the required runtime fragments and adapters for concrete types. | `codegen/` and `runtime/` |
| Build and execute | Invokes GCC for `build`, `run` and `test`. On non-Windows targets the driver adds `-lm` or `-pthread` when needed. | `main.rs` |

The source and node IDs belong to one compilation. The compiler rebuilds them when it parses a new snapshot. Diagnostics for imported code use that file's source. Editor diagnostics can point to the import in the open buffer and include the dependency location.

### Where standard-library code runs

`import std.stats` loads the bundled `stdlib/stats.kr` once. Its functions go through ordinary type and ownership checking. Native calls such as `std.fs.read_to_string` use a shared signature table in `src/stdlib.rs`. The C backend converts native results to Krypt types. The generated program needs no separate installation of the `stdlib/` or `runtime/` directories.

### Krypt Compared to Python, Rust, and C

| Concept | Python | C | Rust | **Krypt** |
|---------|--------|---|------|-----------|
| Blocks | Indentation (`:`) | `{ ... }` | `{ ... }` | **Indentation (`:`)** |
| Memory Model | Tracing GC / Refcounting | Manual `malloc`/`free` | Ownership + Lifetimes | **Ownership + Simplified Borrowing (no `'a` annotations)** |
| Typing | Dynamic (runtime) | Static (weak) | Static (strong) | **Static (strong, type-inferred locals)** |
| Null / Errors | `None` / Exceptions | `NULL` / error codes | `Option` / `Result` / `?` | **`Option[T]` / `Result[T, E]` / `?`** |
| Generics Syntax | `list[int]` | Macros / `void*` | `Vec<T>` | **`Vec[T]` (square brackets)** |
| Backend | Bytecode VM | Machine code | LLVM | **ISO C99 + `gcc` (native binary)** |

### Memory management and its limits

The compiler inserts cleanup for owned values as scopes exit. It checks moves across reachable statement paths and tracks lexical borrows. It can reject a borrowed result when it cannot prove where the reference came from. Raw pointer operations and foreign calls still require the programmer to uphold their contracts. Checks such as index bounds and tensor shape compatibility run in the generated program.
