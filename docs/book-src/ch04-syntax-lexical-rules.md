# 4. Syntax & Lexical Rules

### Indentation & Blocks

Krypt uses Python-style indentation rather than curly braces `{}`:

- Blocks start after a colon `:` and a newline.
- Use **spaces** (4 spaces per level is recommended). **Tabs are rejected** by the lexer to prevent mixed-indentation bugs.
- Every dedent must align with an enclosing block's indentation level.
- Blank lines and `#` comment-only lines are ignored for indentation.
- Inside parentheses `(...)` and brackets `[...]`, newlines and indentation are ignored so long signatures or calls can span multiple lines cleanly.

### Comments

Single-line comments start with `#`:

```krypt
# This is a comment
let x = 42  # Inline comment
```

### Literals

| Kind | Examples | Default Type |
|------|----------|--------------|
| Decimal integer | `0`, `42`, `1_000_000` | `i64` (or inferred from context) |
| Hex / Binary integer | `0xFF`, `0b1010_0101` | `i64` (or inferred from context) |
| Floating-point | `3.14`, `0.5`, `1_000.25` | `f64` (or inferred as `f32`) |
| Boolean | `true`, `false` | `bool` |
| String slice | `"hello\nworld"`, `"quote: \""` | `str` |
| Unit | `()` | `()` |

Supported string escape sequences: `\n`, `\r`, `\t`, `\\`, `\"`, `\0`.

### Reserved Keywords

```text
def     let     mut     struct  enum    trait   impl
self    match   case    if      elif    else    while
for     in      break   continue return and     or
not     true    false   as      unsafe  extern  import
```
