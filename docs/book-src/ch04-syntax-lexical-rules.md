# 4. Syntax & Lexical Rules

### Indentation & Blocks

Krypt uses Python-style significant indentation rather than curly braces `{}`:

- **Colons start blocks**: Any `def`, `struct`, `enum`, `trait`, `impl`, `if`, `elif`, `else`, `while`, `for`, `match`, `case`, `extern "C"`, or `unsafe` header ends with `:` followed by a newline and an indented body.
- **Spaces only**: Use spaces consistently (**4 spaces** per level is standard, and enforced by `kryptc fmt`). **Tab characters are rejected** by the lexer to eliminate hidden indentation mismatches.
- **Matching dedents**: Every dedent must return to an exact enclosing indentation level.
- **Comments and blank lines**: Ignored by indentation tracking.
- **Implicit line continuation**: Inside `(...)` and `[...]`, newlines and indentation are ignored so long function signatures, vector literals, or chained calls can span multiple lines cleanly:

```krypt
def create_point(
    x: f64,
    y: f64,
) -> Point:
    return Point(
        x: x,
        y: y,
    )
```

### Comments

Single-line comments begin with `#` and run until the end of the line:

```krypt
# Top-level comment
let port = 8080  # Inline comment
```

### Literals & String Escapes

| Kind | Examples | Default Inferred Type |
|------|----------|-----------------------|
| Decimal integer | `0`, `42`, `1_000_000` | `i64` (or adapts to annotated integer type) |
| Hex / Binary integer | `0xFF`, `0xDEAD_BEEF`, `0b1010_0101` | `i64` (or adapts to annotated integer type) |
| Floating-point | `3.14`, `0.5`, `1_000.25` | `f64` (or adapts to `f32` when annotated) |
| Boolean | `true`, `false` | `bool` |
| String slice | `"hello\nworld"`, `"quote: \""` | `str` |
| Unit | `()` | `()` |

Supported escape sequences inside `"..."` string literals: `\n` (newline), `\r` (carriage return), `\t` (tab), `\\` (backslash), `\"` (double quote), and `\0` (null byte).

### Reserved Keywords

```text
def     fn      let     mut     struct  enum    trait   impl
dyn     self    match   case    if      elif    else    while
for     in      break   continue return and     or      not
true    false   as      unsafe  extern  import
```
