# Krypt Language Specification (v1.0.0)

This reference describes the v1.0.0 source tree and uses v0.9.0 as its compatibility baseline. Sections 1 through 8 define the specified behavior. Examples and the roadmap are informative. A compiler bug does not change the rules. Identify the compiler build with `kryptc --version`.

A conforming implementation must reject an invalid program before native execution when a rule specifies a compile-time error. A runtime failure is distinct from an `Err` returned by a fallible library operation. No portable result is specified for programs that violate unsafe pointer or foreign function contracts, depend on signed integer overflow, divide integers by zero or depend on an unspecified evaluation order.

---

## 1. Design Philosophy

1. Krypt uses indentation, typed functions and inferred local bindings. Generic arguments use square brackets.
2. Ownership determines which binding is responsible for a value. The compiler plans cleanup and the generated program releases owned storage at scope exits.
3. Borrowing uses lexical scopes without explicit lifetime parameters. A value can have several shared readers or one exclusive writer.
4. Use `Option[T]` for absence and `Result[T, E]` for recoverable failure. Failed runtime assertions and invalid bounds can terminate execution.
5. Raw pointer dereferences and calls to foreign functions require an unsafe context. The caller is responsible for pointer validity and the foreign contract.
6. The compiler emits C99 and invokes GCC to build native executables.

---

## 2. Lexical Structure

- **Comments**: `#` to end of line.
- **Blocks**: Introduced by `:` followed by `NEWLINE` and increased indentation (`INDENT`). Consistent spaces (4 recommended; tabs are rejected to prevent ambiguity).
- **Line continuation**: Newlines and indentation are ignored inside `(...)` and `[...]`.
- **Identifiers**: `[A-Za-z_][A-Za-z0-9_]*`.
- **Keywords**:
  `def`, `fn`, `let`, `mut`, `struct`, `enum`, `trait`, `impl`, `dyn`, `self`, `match`, `case`,
  `if`, `elif`, `else`, `while`, `for`, `in`, `break`, `continue`, `return`,
  `and`, `or`, `not`, `true`, `false`, `as`, `unsafe`, `extern`, `import`, `parallel`, `spawn`

---

### 2.1 Source forms and operator order

Source is UTF-8. Indentation establishes a stack of block widths. A dedent must return to a previous width. Blank and comment-only lines do not start blocks. A line starting with a member-access dot at the current or a greater indentation can continue the preceding expression. An identifier is case-sensitive. Decimal, hexadecimal (`0x`) and binary (`0b`) integer literals have a signed 64-bit parsing limit. A decimal point followed by a digit selects a floating literal. This keeps `0..10` a range. Numeric separators use underscores. Strings use double quotes and support `\n`, `\r`, `\t`, `\\`, `\"` and `\0`.

The expression grammar below lists operators from lowest to highest precedence. Braces denote repetition, square brackets denote optional grammar elements and quoted tokens are literal. The binary groups associate to the left. Parentheses override precedence.

```text
expression  = ["spawn"] disjunction
disjunction = conjunction { "or" conjunction }
conjunction = comparison { "and" comparison }
comparison  = sum { ("==" | "!=" | "<" | "<=" | ">" | ">=") sum }
sum         = product { ("+" | "-") product }
product     = cast { ("*" | "/" | "%") cast }
cast        = unary { "as" type }
unary       = ("-" | "not" | "*" | "&" ["mut"]) unary | postfix
postfix     = primary { call | member | index | type_application | "?" }
```

A primary includes a name, literal, vector literal, parenthesized expression, closure or constructor. Square brackets may select a type application or an index. Generic calls require a following call or associated member as appropriate. A range in a loop excludes its upper bound for `..` and includes it for `..=`. A comparison chain is parsed as successive binary comparisons. The result of the first comparison is a Boolean. Write separate comparisons joined by `and` for a numeric interval.

### 2.2 Declarations and execution

Top-level items include imports, functions, structures, enumerations, traits, implementations and foreign declarations. A function has a name, optional generic parameters, a parenthesized parameter list, an optional `->` return type and a block. Ordinary function parameters require types. Omitting the return type selects unit. Local `let` introduces an immutable binding unless followed by `mut`. An explicit annotation constrains the initializer. A later declaration can shadow an earlier binding without ending outstanding loans.

A native application uses the entry module's parameterless `main`. A unit result exits successfully. An `i32` or `i64` result is converted to the native process exit code. A `Result` entry point accepts one of those three success types and an error of type `str` or `String`. An error prints a message and exits unsuccessfully. An imported module's `main` does not become the entry point. Test mode runs functions marked `@test`.

Statements execute in source order within a block. Boolean `and` and `or` short-circuit. Argument evaluation order is not a portable guarantee. Use separate bindings for ordered side effects. A `return` exits the current function. The `?` operator extracts a success payload or performs an early return of the compatible failure after cleanup.

---

## 3. Type System

### 3.1 Primitive Types
| Type | C99 Representation | Copy? | Notes |
|------|--------------------|-------|-------|
| `i8`, `i16`, `i32`, `i64`, `isize` | `int8_t` .. `int64_t`, `ptrdiff_t` | Yes | Integer literals default to `i64` |
| `u8`, `u16`, `u32`, `u64`, `usize` | `uint8_t` .. `uint64_t`, `size_t` | Yes | Unsigned integers |
| `f32`, `f64` | `float`, `double` | Yes | Float literals default to `f64` |
| `bool` | `bool` | Yes | `true` / `false` |
| `str` | `const char*` | Yes | Immutable string slice/literal |
| `String` | `KryptString` | **No** | Owned heap buffer with a byte length and automatic cleanup |
| `()` | `void` | Yes | Unit type (implicit default return type) |

### 3.2 References, Pointers, Collections & ADTs
- **References**: `&T` (shared immutable reference, `Copy`), `&mut T` (exclusive mutable reference, non-`Copy` / linear).
- **Raw Pointers**: `*T` (`const T*`, `Copy`), `*mut T` (`T*`, `Copy`). Dereferencing requires `unsafe:`.
- **Collections & Heap Primitives**:
  - `Vec[T]` — Growable owned heap array (`[1, 2, 3]`, `Vec.new()`, `.push()`, `.pop()`, `.get()`, `.at()`, bounds-checked `[i]`).
  - `HashMap[K, V]` — Owned open-addressed hash map for integer, `bool`, `str`, and `String` keys (`HashMap.new()`, `.insert()`, `.get()`, `.contains_key()`, `.remove()`, `.len()`).
  - `&[T]` — Read-only borrowed slice (`Copy`).
  - `Box[T]` — Owned single-value heap allocation (`Box.new(v)`, `*b`, `.into_inner()`), enabling recursive data structures.
- **Functions & Closures**: `fn(T1, T2) -> R` first-class function values, `|x| expr` closures (with stack capture of `Copy` variables and escape checks), and higher-order `.map()`, `.filter()`, `.any()`, `.all()`, `.for_each()` on `Vec[T]` and `&[T]`.
- **Dynamic Dispatch (`dyn Trait`)**: `&dyn Trait` and `&mut dyn Trait` fat-pointer vtable objects (`{ void* data; const VTable_Trait* vtable; }`) for object-safe `&self`/`&mut self` traits, supporting coercions from `&Concrete` / `&mut Concrete` and `Vec[&dyn Trait]`.
- `str` is a borrowed or static string view. Both `str` and `String` support `len`, `contains`, `starts_with`, `ends_with`, `trim` and `split`. A `String` also supports `clone` and `as_str`. Lengths count bytes. The C string interface depends on NUL termination.
- `push_str` requires mutable access. In `s.push_str(s.as_str())` the suffix is the text before the append, including when growth moves the buffer. The operation copies bytes up to the suffix's first NUL. A view into the old allocation cannot be used after reallocation. Capacity overflow or failure to allocate the larger buffer terminates the program.
- **Built-in Machine Learning Types**: `Tensor` (owned heap 2D `f32` or `f64` matrix with RAII drop, `Send + Sync`), `Tape` (owned reverse-mode autograd graph arena, `!Send + !Sync`), and `Var` (`Copy` node handle, `!Send + !Sync`).
- **Concurrency Types**: `JoinHandle[T]` (scoped, non-escaping linear thread handle auto-joined at `parallel:` exit or scope drop), `Channel[T]` (thread-safe MPMC blocking queue), and `Mutex[T]` (mutual-exclusion guard with `.with(|v| ...)` / `.get()` / `.set()`).
- **Structs & Enums**: User-defined product types (`struct`) and tagged unions (`enum`), supporting generic parameters (`struct Pair[A, B]:`) and `impl` / `trait` methods. Both move by default unless borrowed via `&` / `&mut`.
- **Built-in ADTs**:
  - `Option[T]` (`Some(value)`, `None`), supporting `.is_some()`, `.is_none()`, `.unwrap_or(default)`
  - `Result[T, E]` (`Ok(value)`, `Err(error)`), supporting `.is_ok()`, `.is_err()`, `.unwrap_or(default)`
  - Both support `?` early-return error propagation. `Option[T]` is `Copy` if `T` is `Copy`. `Result[T, E]` is `Copy` if both `T` and `E` are `Copy`.

### 3.3 User-defined types, methods and dispatch

A `struct` defines a nominal type with named, typed fields. Construction must supply the declared fields with compatible values. A field projection reads a member of that type. An `enum` defines a nominal set of named variants with zero or more payload positions. Variant construction and destructuring must agree on the variant, arity and payload types. Recursive owned values need indirection such as `Box[T]` to have a finite representation.

An `impl` associates functions and methods with a type. A function without a receiver is called through the type. A method with `&self` borrows the receiver for reading. A method with `&mut self` requires exclusive write access. Mutation through a shared reference is a compile-time error. Method receivers obey the same ownership rules as parameters.

Generic declarations bind type parameters in square brackets. A concrete use supplies or infers one type per parameter. Repeated occurrences must resolve consistently. A trait bound requires a compatible implementation for the concrete type. Static calls specialize generic functions for concrete arguments. A call through a borrowed `dyn Trait` selects the method implementation of the underlying type through the trait's runtime method table. A shared trait reference cannot invoke a mutable receiver.

### 3.4 Patterns, errors and borrowed values

A `match` evaluates its subject once and tries the arms in source order. Only the first matching body runs. Variant patterns test the tag and bind payloads. Integer, Boolean and string patterns test equality. A binding pattern accepts the subject and introduces a name for that arm. The wildcard `_` accepts the subject without binding it. Matching a named value borrows it. A non-Copy payload bound from a borrowed subject cannot be moved out of that subject.

`Some(value)` and `None` represent presence and absence. `Ok(value)` and `Err(error)` represent success and failure. The context must determine any type argument omitted by the constructor. A `?` on an option requires an option return type. A `?` on a result requires a compatible result error type. The success payload becomes the value of the expression.

---

## 4. Ownership & Simplified Borrowing

1. **Single Owner**: Every non-`Copy` value has a single owner variable.
2. For a non-`Copy` binding, assigning `let b = a` or passing `consume(a)` transfers ownership out of `a`. Reading or borrowing `a` afterward is a compile-time **Use-After-Move** error.
3. **Reassignment**: Assigning a new value to a moved `mut` variable (`a = String.from("new")`) restores ownership.
4. **Shared Borrows (`&x`)**: Multiple `&x` borrows may coexist; while active, `x` cannot be mutated or moved.
5. **Mutable Borrows (`&mut x`)**: Requires `let mut`; at most one `&mut x` may be active, blocking reads, writes, and moves of `x`.
6. **No Dangling References**: Returning `&local` from a function is rejected at compile time.
7. **Deterministic Drop**: Owned values (`String`, `Vec[T]`, `Box[T]`, structs/enums with owned fields) still in an `Owned` state at scope exit emit automatic cleanup calls before block exit, `break`, `continue`, `return`, or `?`.
8. **Borrow-Aware Field Access**: Reading/borrowing fields or invoking non-mutating methods on non-`Copy` struct fields (`&s.field`, `s.field.as_str()`, `s.field.clone()`) does not move ownership; moving a non-`Copy` field out by value remains rejected, and `&mut` method/borrow validation traces nested field chains back to the root owner/reference.

### Control flow and return coverage

A function with a non-unit return type must return a compatible value on every path that reaches its end. The compiler checks this after resolving types and patterns.

- Conditions run in source order. An `if` without an `else` has a path that skips the body.
- A `match` without complete coverage has a path that skips every arm. In an exhaustive match, only the arm paths count. The checker and C backend use the same coverage decision.
- A `for` loop evaluates its iterator once. A `continue` advances that iterator or reevaluates the nearest `while` condition. A `break` exits only the innermost loop.
- Return checking conservatively allows zero iterations, even for a constant condition. A return inside a loop alone cannot establish coverage. A trailing `return` covers the remaining path.
- Move analysis follows reachable edges until the incoming set of possibly moved bindings stops changing. Both fallthrough and `continue` feed the loop header. Reinitialization before the next use is sufficient. A move before `break` reaches the loop exit.
- The graph models whole statements and branch conditions. Move checks within a single expression remain conservative. The generated program evaluates the right operand of `and` or `or` only when needed.
- Loans are lexical. The compiler follows direct aliases of borrowed parameters, keeps local views tied to their owners and can reject assignments or returns with an unknown origin. It conservatively rejects assignment of capturing closure environments and borrowing parallel-local storage from a spawned task.
- Cleanup uses reverse declaration order and live flags. A loop exit unwinds the active iteration scopes. A function exit, including propagation through `?`, unwinds all live scopes.

For example, the two cases below cover every Boolean input.

```krypt
def choose(flag: bool) -> i64:
    match flag:
        case true:
            return 1
        case false:
            return 0
```

---

## 5. Modules, Standard Library & FFI

- **Modules & Manifest**: `import foo.bar` loads `.kr` / `mod.kr` files; `krypt.toml` configures `[package]` (`name`, `version`, `entry`) and `[build]` (`libs`, `cc_flags`).
- **Core Standard Library**:
  - `std.math` (`abs`, `clamp`, `lerp`)
  - `std.stats` (`sum`, `mean`, `variance`)
  - `std.fs` (`read_to_string`, `write_file`, `exists`)
  - `std.io` (`read_line`, `eprintln`, `eprint`)
  - `std.env` (`args`, `var`)
  - `std.ml` (`load_csv`, `slice_train`, `slice_test`, `standardize`, `minmax_scale`, `mse`, `accuracy`, `adam_step`)
- Each file imports the standard modules it uses. A source package is loaded once per compilation. Its functions require the module prefix, either `std.stats.sum` or `stats.sum`. A local variable shadows the short module name.
- The public C99 runtime interface is `runtime/krypt_rt_v1.h`. Code outside the compiler must avoid depending on generated layouts for containers, results, tensors and closures.
- **C FFI & Auto-Linking**: `extern "C":` declarations callable inside `unsafe:` blocks. On non-Windows targets, `kryptc` links `-lm` for math and `-pthread` for threads as needed.

### Source packages and native calls

Source packages contain top-level functions. Imports do not inject bare function names into user code. Module-qualified calls resolve to the package function even if the caller defines a function with the same short name. Compiler builds embed the package source and the native runtime.

| Function | Signature | Contract |
|---|---|---|
| `std.math.abs` | `(f64) -> f64` | Returns the absolute value. Both signed zeros yield positive zero. |
| `std.math.clamp` | `(f64, f64, f64) -> f64` | Takes a value and inclusive lower and upper bounds. Asserts `low <= high`. |
| `std.math.lerp` | `(f64, f64, f64) -> f64` | Computes `start * (1.0 - weight) + end * weight`. |
| `std.stats.sum` | `(&[f64]) -> f64` | Adds in iteration order, beginning at `0.0`. |
| `std.stats.mean` | `(&[f64]) -> Option[f64]` | Returns `None` on empty input and the arithmetic mean otherwise. |
| `std.stats.variance` | `(&[f64]) -> Option[f64]` | Returns `None` on empty input. Uses the mean squared deviation with divisor `N`. |

The native v1 header exposes a C99 source interface for file operations, line input and environment lookup. On success, reads return a NUL-terminated buffer and its byte length excluding the terminator. The caller owns this buffer and releases it once with `krypt_rt_v1_free`. Failure returns a static message and clears the output pointer and count. The environment owns the value returned by `krypt_rt_v1_env`. Generated layouts are private implementation details.

---

## 6. Structured Concurrency (`parallel:` / `spawn`)

1. **Structured Region**: `spawn <expr>` is only valid inside a lexical `parallel:` block and yields a `JoinHandle[T]`.
2. **Non-Escaping Handles**: `JoinHandle[T]` values cannot be returned, stored in outer variables/collections, or transferred into another `spawn`. Any unjoined handle in scope is automatically joined at the end of its `parallel:` block (in reverse declaration order).
3. **`Send` / `Sync` & Borrow Locking**: Moving values into `spawn` or sharing them via `Channel[T]`/`Mutex[T]` requires `Send`; sharing `&T` across `spawn` requires `Sync` and excludes borrowed references from escaping their `parallel:` stack frame. Active `spawn` borrows remain locked across the entire `parallel:` region until all tasks finish.

---

## 7. Numerical computing

- `Tensor` owns a dense row-major matrix. Storage precision is a runtime property. The default is `f64`. The constructors `zeros_f32`, `ones_f32`, `eye_f32`, `uniform_f32`, `randn_f32` and `from_vec_f32` allocate `f32` elements. The last accepts a `Vec[f32]` or a reference to one. The precision query `is_f32()` returns a boolean. Conversions `to_f32()` and `to_f64()` always return independent tensors.
- Unary operations, shape changes and row selection preserve precision. Binary arithmetic, matrix multiplication and bias addition produce `f32` only when both operands use `f32`. Matrix products accumulate in `f64`. Scalar reads, reductions, metrics and scalar loss nodes use `f64`. Gradients use their node's precision. In-place updates retain the destination precision.
- Matrix multiplication requires matching inner dimensions. Row bias addition requires a `1 x C` bias for an `N x C` input. Invalid indexing and incompatible arithmetic shapes cause runtime errors.
- A `Var` indexes one `Tape`. Use handles only on the tape that created them. Registering an input or parameter stores a copy. `value` and `grad` also return owned copies.
- `Tensor.batch_count(size)` returns the number of consecutive row batches, rounded up. An empty tensor with zero rows has no batches. `Tensor.batch(index, size)` returns an owned copy of up to `size` rows starting at row `index * size`. Both arguments are `i64`. Nonpositive sizes and indices outside the half-open range from zero to the batch count cause runtime errors.
- `backward` clears previous gradients, seeds the supplied node with ones and adds contributions along the reverse paths. Gradient buffers are allocated on demand. Before the first pass, after `zero_grad()` and for nodes outside the active paths, `grad` returns an owned zero tensor with the node's shape. Use a fresh tape for each new graph.
- `cross_entropy_loss` consumes raw finite logits of shape `N x C` with `N > 0` and `C >= 2`. Targets are either `N x 1` integral class indices in `[0, C)` or `N x C` probabilities in `[0, 1]` with each row summing to one within `1e-6`. The loss is averaged over rows.
- `std.ml.accuracy` uses a threshold of `0.5` for one-column predictions and targets. For multiclass data it uses the first maximum in each row and accepts class indices or dense targets. Empty predictions and incompatible target shapes are runtime errors.
- `std.ml.adam_step` requires matching parameter, gradient and moment shapes, a positive step and a finite nonnegative learning rate.
- `Tensor.save` and `Tensor.load` preserve one matrix. An eight-byte header selects `KTENSOR1` for `f64` or `KTENSOR2` for `f32`. Two native-order `i64` dimensions precede the native-order row-major elements. This format contains no network topology, optimizer configuration or training history.
- `DenseModel.new()` constructs an empty, owned, non-Copy sequence of dense layers. `add(&weights, &bias, activation)` requires a mutable receiver and copies both tensors. Weights must have positive dimensions, bias must have one row and the same width as the weights, and the previous output width must equal the next input width. Validation errors leave the sequence unchanged.
- `predict(&input)` returns an owned tensor. For each layer it computes matrix multiplication, row bias addition and the specified activation. A model must have at least one layer to predict or save. Invalid inputs, layer validation failures and model I/O errors use `Result[T, str]`.
- `DenseModel.save` and `DenseModel.load` use the eight ASCII bytes `KDENSE01` followed by one or more layer records, then a zero byte and end of file. Each layer contains a one-byte activation code (1 linear, 2 relu, 3 tanh, 4 sigmoid, 5 softmax), a weight tensor record and a bias tensor record in the formats above. Readers reject unknown codes, invalid shapes, truncation and trailing data. Feature transformations, label names and optimizer state remain external.

---

## 8. Toolchain and compatibility

### 8.1 Packages and resolution

The closest ancestor `krypt.toml` determines the package for an entry file. An invalid manifest stops discovery. When the CLI receives no file, it starts at the working directory and uses the manifest entry. An explicit source file can also run outside a project.

The supported manifest dialect uses one assignment per line. Sections and keys may appear only once. Strings use matching single or double quotes, are nonempty and have literal contents. A hash outside a value starts a comment. Build arrays contain quoted strings separated by commas and permit a final comma. Unknown keys and malformed values are errors with line numbers.

| Section | Key | Contract |
|---|---|---|
| package | name | ASCII letters, digits, underscores or hyphens, no leading hyphen. Default `krypt_app`. |
| package | version | Three decimal components. Default `0.1.0`. |
| package | entry | Relative `.kr` path without parent traversal. Default `src/main.kr`. |
| build | libs, cc_flags | Ordered string arrays. Only the root package supplies native flags. Both default to empty. |
| dependencies | package identifier | Directory relative to this manifest. The imported name must be a non-keyword identifier other than `std` and match the dependency's declared package name. |

The resolver walks declared local dependencies, including transitive ones. A cycle, unavailable entry, name mismatch or two directories for one name is an error. The resolver never downloads packages. A single-component import first checks direct dependencies of the importing package. Ordinary file imports try `name.kr` and `name/mod.kr` at the file's directory and then the owning entry's directory. The final segment supplies the module alias. Canonical file paths are loaded once. Bundled `std` names remain separate.

`kryptc lock` writes `krypt.lock`. The first line is `# krypt.lock v1`. The root name precedes sorted package records with exact versions, entry paths, dependency edges, relative directories and any nonempty build settings. `kryptc tree` prints the same graph. With `--locked`, check, emit-c, build, run and test require a matching graph and leave the lockfile untouched. CRLF and LF are equivalent. Local file contents are outside this lock format. Pin the source revision separately for reproducible builds.

### 8.2 Diagnostic and editor contracts

The CLI prints the first compiler error with its code, source location when available and optional help. Human-readable wording can evolve. CLI line numbers and columns start at one. Columns count Unicode scalar values. Protocol lines and UTF-16 character positions start at zero. The language server uses full document synchronization and stdio Content-Length framing. Open, change and save publish diagnostics. Close clears them. Hover and formatting use the current buffer. Completion, symbol listing and definition lookup cover top-level declarations in that document. Member lookup and cross-file navigation are outside this version.

| Code | Meaning |
|---|---|
| K0100 | Lexical error |
| K0101 | Expected token or identifier |
| K0201 | Missing local binding |
| K0202 | Unknown concrete function |
| K0203 | Expected and actual types differ |
| K0301 | Use after a move on a reachable path |
| K0401 | Manifest discovery, package resolution or lock verification failed |
| K0402 | Unresolved source import |
| K0000 | Other compiler diagnostic |

### 8.3 Source files, formatting and diagnostics

- Before writing an output, `build` and `emit-c` reject an existing destination whose canonical path equals the canonical path of the entry or another loaded source. The comparison does not identify separate hard links. Other existing outputs may be replaced.
- The CLI and editor formatter compare lexer token kinds and their payloads before and after formatting. This includes logical newlines, indents and dedents. A mismatch prevents the edit for that file. Comment-only lines and physical lines inside a continued expression do not establish block widths.
- A lexical diagnostic for an unexpected Unicode scalar covers the complete scalar. An invalid escape covers the backslash and the offending character. CLI and editor position conventions are defined in section 8.2.

### 8.4 Compatibility boundaries

The regression suite exercises representative earlier programs and data. Run `cargo test --locked --test compatibility` for focused checks and `cargo test --locked` for the full suite.

| Area | Behavior covered | Limits |
|---|---|---|
| Source and CLI | Selected earlier programs, process exit codes, move diagnostics and package graphs | Programs that depend on undefined or unspecified behavior have no portable result. |
| Native integration | The public `krypt_rt_v1.h` interface provides C99 source compatibility within v1. | Generated C names, private layouts and binary interfaces are implementation details. |
| Persisted data | Tensor records and a v0.9 Float32 dense model are checked against independently encoded bytes. | Records use native byte order. Cross-endian loading and identical floating-point results across targets are outside this contract. |
| Editor and tooling | Diagnostic categories, UTF-16 positions and formatting checks | Exact prose, whitespace style and performance measurements can change. |

---

## 9. Roadmap

| Version | Scope |
|---|---|
| v0.4.1 | Stabilized loop moves, reference returns, cross-entropy and input validation. |
| v0.5.0 | Added source tracking, typed statements and control flow for checking returns. |
| v0.6.0 | Extended move analysis across loops and branches, tracked borrow origins and planned cleanup. |
| v0.7.0 | Bundled source packages, shared native signatures and the versioned C99 interface. |
| v0.8.0 | Float32 tensors, row mini-batches, on-demand gradients, numerical gradient testing, paired-row matrix multiplication, dense model serialization and inference. |
| v0.9.0 | Coded diagnostics, editor navigation, compatibility tests, offline packages and lockfiles, reproducible matrix benchmarks and the v0.9 specification. |
| v1.0.0 | Source output protection, token-preserving formatting, Unicode diagnostics, lock verification and string self-append. |
