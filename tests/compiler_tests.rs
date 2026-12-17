use kryptc::project::parse_manifest;
use kryptc::{check_source, compile_to_c};

#[test]
fn compiles_hello_with_option_and_for_loop() {
    let src = r#"
def safe_div(a: i64, b: i64) -> Option[i64]:
    if b == 0:
        return None
    return Some(a / b)

def main() -> i64:
    let mut sum = 0
    for i in 0..5:
        sum += i
    match safe_div(sum, 2):
        case Some(v):
            println("half = {}", v)
        case None:
            println("none")
    return 0
"#;
    let c = compile_to_c(src).expect("should compile");
    assert!(c.contains("krypt_main"));
    assert!(c.contains("Option_i64"));
}

#[test]
fn rejects_use_after_move() {
    let src = r#"
def take(s: String):
    println("{}", s)

def main():
    let s = String.from("krypt")
    take(s)
    println("{}", s)
"#;
    let err = check_source(src).expect_err("expected use-after-move error");
    assert!(
        err.message.contains("moved"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn rejects_mutate_while_shared_borrowed() {
    let src = r#"
def main():
    let mut x = 10
    let r = &x
    x = 20
    println("{}", *r)
"#;
    let err = check_source(src).expect_err("expected borrow conflict");
    assert!(
        err.message.contains("borrowed"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn rejects_double_mut_borrow() {
    let src = r#"
def main():
    let mut x = 10
    let r1 = &mut x
    let r2 = &mut x
    *r1 = 1
    *r2 = 2
"#;
    let err = check_source(src).expect_err("expected double mut borrow error");
    assert!(
        err.message.contains("borrowed"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn allows_sequential_mut_borrow_and_drop() {
    let src = r#"
def bump(x: &mut i64):
    *x += 1

def main():
    let mut n = 41
    bump(&mut n)
    assert(n == 42, "expected 42")
    let s = String.from("ok")
    println("{}", s)
"#;
    let c = compile_to_c(src).expect("should compile");
    assert!(c.contains("krypt_string_drop"));
}

#[test]
fn rejects_returning_reference_to_local() {
    let src = r#"
def bad() -> &i64:
    let x = 5
    return &x

def main():
    return
"#;
    let err = check_source(src).expect_err("expected dangling reference error");
    assert!(
        err.message.contains("local variable"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn compiles_struct_enum_and_result() {
    let src = r#"
struct Vec2:
    x: i64
    y: i64

enum Cmd:
    Move(i64, i64)
    Stop

def run(c: &Cmd) -> Result[i64, str]:
    match c:
        case Move(dx, dy):
            return Ok(dx + dy)
        case Stop:
            return Err("stopped")

def main():
    let v = Vec2(x: 3, y: 4)
    let c = Move(v.x, v.y)
    match run(&c):
        case Ok(total):
            println("total = {}", total)
        case Err(e):
            println("err = {}", e)
"#;
    let c = compile_to_c(src).expect("should compile");
    assert!(c.contains("struct Vec2"));
    assert!(c.contains("Cmd_Tag_Move"));
    assert!(c.contains("Result_i64_str"));
}

#[test]
fn compiles_impl_methods_and_receivers() {
    let src = r#"
struct Counter:
    value: i64

impl Counter:
    def new(start: i64) -> Counter:
        return Counter(value: start)

    def get(&self) -> i64:
        return self.value

    def inc(&mut self, by: i64):
        self.value += by

    def consume(self) -> i64:
        return self.value

def main():
    let mut c = Counter.new(10)
    c.inc(5)
    assert(c.get() == 15, "counter should be 15")
    let final_val = c.consume()
    println("{}", final_val)
"#;
    let c = compile_to_c(src).expect("should compile impl methods");
    assert!(c.contains("kr_m_Counter_new"));
    assert!(c.contains("kr_m_Counter_inc"));
    assert!(c.contains("kr_m_Counter_consume"));
}

#[test]
fn compiles_vec_slice_indexing_and_box() {
    let src = r#"
struct Node:
    val: i64
    next: Option[Box[Node]]

def sum_all(xs: &[i64]) -> i64:
    let mut total = 0
    for x in xs:
        total += x
    return total

def main():
    let mut v = [1, 2, 3]
    v.push(4)
    v[1] = 20
    let s: &[i64] = &v
    assert(sum_all(s) == 28, "sum should be 28")

    let b = Box.new(77)
    assert(*b == 77, "box deref")
    let inner = b.into_inner()
    assert(inner == 77, "box into_inner")

    let head = Node(val: 1, next: Some(Box.new(Node(val: 2, next: None))))
    println("head={}", head.val)
"#;
    let c = compile_to_c(src).expect("should compile Vec, Slice, Box, and recursive Node");
    assert!(c.contains("Vec_i64"));
    assert!(c.contains("Slice_i64"));
    assert!(c.contains("Box_Node"));
    assert!(c.contains("krypt_bounds_check"));
}

#[test]
fn compiles_traits_and_generics_with_monomorphization() {
    let src = r#"
trait Printable:
    def score(&self) -> i64

struct Player:
    pts: i64

impl Printable for Player:
    def score(&self) -> i64:
        return self.pts

struct Pair[A, B]:
    first: A
    second: B

impl[A, B] Pair[A, B]:
    def get_first(&self) -> A:
        return self.first

def show_score[T: Printable](x: &T):
    println("score={}", x.score())

def main():
    let p = Player(pts: 99)
    show_score(&p)
    let pair = Pair[i64, str](first: 7, second: "lucky")
    println("{} {}", pair.get_first(), pair.second)
"#;
    let c = compile_to_c(src).expect("should compile traits and generics");
    assert!(c.contains("Pair__i64__str"));
    assert!(c.contains("show_score__Player"));
    assert!(c.contains("kr_m_Player_score"));
}

#[test]
fn rejects_unsatisfied_trait_bound() {
    let src = r#"
trait Printable:
    def score(&self) -> i64

struct Plain:
    x: i64

def show_score[T: Printable](x: &T):
    println("{}", x.score())

def main():
    let p = Plain(x: 1)
    show_score(&p)
"#;
    let err = check_source(src).expect_err("expected trait bound failure");
    assert!(
        err.message.contains("does not implement trait 'Printable'"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn rejects_missing_trait_method() {
    let src = r#"
trait Printable:
    def format(&self) -> str

struct Item:
    id: i64

impl Printable for Item:
    def other(&self) -> str:
        return "oops"

def main():
    return
"#;
    let err = check_source(src).expect_err("expected missing trait method error");
    assert!(
        err.message.contains("missing required method 'format'"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn compiles_unsafe_raw_pointers_and_extern_c() {
    let src = r#"
extern "C":
    def abs(x: i32) -> i32
    def malloc(size: usize) -> *mut u8
    def free(ptr: *mut u8)

def main():
    let mut x: i32 = -12
    let p: *mut i32 = &mut x as *mut i32
    assert(not p.is_null(), "not null")
    unsafe:
        *p = abs(*p)
        let buf = malloc(16 as usize)
        free(buf)
    assert(x == 12, "abs worked")
"#;
    let c = compile_to_c(src).expect("should compile unsafe + FFI");
    assert!(c.contains("/* unsafe */"));
    assert!(c.contains("abs("));
}

#[test]
fn rejects_raw_pointer_deref_outside_unsafe() {
    let src = r#"
def main():
    let x = 10
    let p: *i64 = &x as *i64
    let v = *p
    println("{}", v)
"#;
    let err = check_source(src).expect_err("expected unsafe error");
    assert!(
        err.message.contains("unsafe"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn rejects_extern_call_outside_unsafe() {
    let src = r#"
extern "C":
    def abs(x: i32) -> i32

def main():
    let y = abs(-5 as i32)
    println("{}", y)
"#;
    let err = check_source(src).expect_err("expected unsafe error for extern call");
    assert!(
        err.message.contains("unsafe"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn parses_krypt_toml_manifest() {
    let toml = r#"
[package]
name = "engine"
version = "0.2.0"
entry = "src/app.kr"

[build]
libs = ["m", "pthread"]
cc_flags = ["-O3", "-Wall"]
"#;
    let m = parse_manifest(toml).expect("should parse manifest");
    assert_eq!(m.name, "engine");
    assert_eq!(m.version, "0.2.0");
    assert_eq!(m.entry, "src/app.kr");
    assert_eq!(m.libs, vec!["m", "pthread"]);
    assert_eq!(m.cc_flags, vec!["-O3", "-Wall"]);
}

#[test]
fn compiles_try_operator_on_result_and_option() {
    let src = r#"
def parse_pos(n: i64) -> Result[i64, str]:
    if n <= 0:
        return Err("must be positive")
    return Ok(n)

def check_unit(ok: bool) -> Result[(), str]:
    if not ok:
        return Err("failed check")
    return Ok(())

def add_positive(a: i64, b: i64) -> Result[i64, str]:
    check_unit(true)?
    let x = parse_pos(a)?
    let y = parse_pos(b)?
    return Ok(x + y)

def half_even(n: i64) -> Option[i64]:
    if n % 2 != 0:
        return None
    return Some(n / 2)

def quarter(n: i64) -> Option[i64]:
    let h = half_even(n)?
    let q = half_even(h)?
    return Some(q)

def main() -> Result[(), str]:
    let sum = add_positive(3, 4)?
    assert(sum == 7, "sum == 7")
    match quarter(12):
        case Some(v):
            assert(v == 3, "quarter == 3")
        case None:
            return Err("unexpected none")
    return Ok(())
"#;
    let c = compile_to_c(src).expect("should compile ? on Result and Option");
    assert!(c.contains("is_ok"));
    assert!(c.contains("is_some"));
}

#[test]
fn rejects_try_operator_in_incompatible_return() {
    let src = r#"
def fail_fast() -> Result[i64, str]:
    return Err("boom")

def main():
    let _x = fail_fast()?
"#;
    let err = check_source(src).expect_err("expected ? return type error");
    assert!(
        err.message.contains("'?'"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn rejects_try_operator_with_mismatched_error_type() {
    let src = r#"
def fail_int() -> Result[i64, i64]:
    return Err(404)

def caller() -> Result[i64, str]:
    let v = fail_int()?
    return Ok(v)

def main():
    return
"#;
    let err = check_source(src).expect_err("expected ? error type mismatch");
    assert!(
        err.message.contains("incompatible error type"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn compiles_std_fs_io_env() {
    let src = r#"
import std.fs
import std.io
import std.env

def main() -> Result[(), str]:
    let args = std.env.args()
    if args.len() > 0:
        println("prog = {}", args.at(0))

    match std.env.var("PATH"):
        case Some(val):
            println("PATH len = {}", val.len())
        case None:
            std.io.eprintln("PATH not set")

    if std.fs.exists("Cargo.toml"):
        let text = std.fs.read_to_string("Cargo.toml")?
        println("bytes = {}", text.len())

    std.fs.write_file("out.txt", "hello krypt")?
    let line = std.io.read_line()?
    println("line = {}", line)
    return Ok(())
"#;
    let c = compile_to_c(src).expect("should compile std.fs, std.io, std.env");
    assert!(c.contains("krypt_fs_read_to_string"));
    assert!(c.contains("krypt_fs_write_file"));
    assert!(c.contains("krypt_fs_exists"));
    assert!(c.contains("krypt_io_read_line"));
    assert!(c.contains("krypt_env_args"));
    assert!(c.contains("krypt_env_var"));
    assert!(c.contains("fprintf(stderr"));
}

#[test]
fn rejects_unimported_std_module() {
    let src = r#"
def main():
    if std.fs.exists("Cargo.toml"):
        println("exists")
"#;
    let err = check_source(src).expect_err("expected missing std.fs import error");
    assert!(
        err.message.contains("not imported"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn compiles_at_test_runner() {
    let src = r#"
def add(a: i64, b: i64) -> i64:
    return a + b

@test
def test_addition():
    assert(add(2, 3) == 5, "2 + 3 == 5")

@test
def test_result_ok() -> Result[(), str]:
    assert(add(10, -4) == 6, "10 - 4 == 6")
    return Ok(())
"#;
    let c = kryptc::compile_to_c_tests(src).expect("should compile @test functions");
    assert!(c.contains("running 2 test(s)"));
    assert!(c.contains("test test_addition ... "));
    assert!(c.contains("test test_result_ok ... "));
    assert!(c.contains("test result:"));
}

#[test]
fn rejects_test_with_parameters() {
    let src = r#"
@test
def bad_test(x: i64):
    assert(x == 0, "nope")
"#;
    let err = check_source(src).expect_err("expected @test param error");
    assert!(
        err.message.contains("cannot take parameters"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn compiles_hashmap_and_string_helpers() {
    let src = r#"
def main():
    let mut scores: HashMap[str, i64] = HashMap.new()
    scores.insert("alice", 10)
    scores.insert("bob", 20)
    assert(scores.len() == 2, "len 2")
    assert(scores.contains_key("alice"), "has alice")
    match scores.get("bob"):
        case Some(v):
            assert(v == 20, "bob == 20")
        case None:
            assert(false, "missing bob")
    let removed = scores.remove("alice")
    match removed:
        case Some(v):
            assert(v == 10, "removed 10")
        case None:
            assert(false, "expected removed value")

    let mut owned_map = HashMap[String, i64].new()
    owned_map.insert(String.from("krypt"), 3)
    assert(owned_map.contains_key("krypt"), "lookup String key by str")

    let raw = "  hello,krypt,world  "
    let clean = raw.trim()
    assert(clean.starts_with("hello"), "starts_with")
    assert(clean.ends_with("world"), "ends_with")
    assert(clean.contains("krypt"), "contains")
    let parts = clean.split(",")
    assert(parts.len() == 3, "split into 3 parts")
    println("first part = {}", parts.at(0))
"#;
    let c = compile_to_c(src).expect("should compile HashMap and string helpers");
    assert!(c.contains("HashMap_str_i64"));
    assert!(c.contains("HashMap_String_i64"));
    assert!(c.contains("krypt_str_trim"));
    assert!(c.contains("krypt_str_split"));
}

#[test]
fn rejects_unhashable_hashmap_key() {
    let src = r#"
def main():
    let mut m = HashMap[f64, i64].new()
    m.insert(1.5, 2)
"#;
    let err = check_source(src).expect_err("expected unhashable key error");
    assert!(
        err.message
            .contains("must be an integer, bool, str, or String"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn compiles_closures_captures_and_fn_values() {
    let src = r#"
def double(x: i64) -> i64:
    return x * 2

def apply(f: fn(i64) -> i64, val: i64) -> i64:
    return f(val)

def main():
    assert(apply(double, 21) == 42, "named fn as value")

    let factor = 3
    let scale: fn(i64) -> i64 = |x: i64| x * factor
    assert(scale(7) == 21, "capturing closure")

    let nums = [1, 2, 3, 4, 5]
    let mapped = nums.map(|x| x * factor)
    let evens = mapped.filter(|x| x % 2 == 0)
    assert(evens.len() == 2, "2 even scaled elements")
    assert(evens.any(|x| x == 6), "has 6")
    assert(evens.all(|x| x > 0), "all positive")
    evens.for_each(|x| println("even = {}", x))
"#;
    let c = compile_to_c(src).expect("should compile closures and higher-order Vec methods");
    assert!(c.contains("_kr_wrap_double"));
    assert!(c.contains("_kr_clos_"));
    assert!(c.contains("_kr_env_"));
}

#[test]
fn rejects_returning_capturing_closure() {
    let src = r#"
def make_adder(k: i64) -> fn(i64) -> i64:
    return |x| x + k

def main():
    return
"#;
    let err = check_source(src).expect_err("expected escaping capture error");
    assert!(
        err.message.contains("captures local variables"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn rejects_capturing_non_copy_value() {
    let src = r#"
def main():
    let s = String.from("owned")
    let f = |x: i64| s.len() + x
    println("{}", f(1))
"#;
    let err = check_source(src).expect_err("expected non-Copy capture error");
    assert!(
        err.message.contains("non-Copy"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn formats_source_cleanly() {
    let messy = "def add(a:i64,b:i64)->i64:   \r\n  return a+b  # sum  \r\n\r\n\r\ndef main():\r\n  let xs=[1,-2,3]\r\n  let y=xs[0]*4\r\n  println(\"a,b=1\",y)\r\n";
    let formatted = kryptc::fmt::format_source(messy).expect("should format valid krypt source");
    assert!(formatted.contains("def add(a: i64, b: i64) -> i64:"));
    assert!(formatted.contains("    return a + b  # sum"));
    assert!(formatted.contains("    let xs = [1, -2, 3]"));
    assert!(formatted.contains("    let y = xs[0] * 4"));
    assert!(formatted.contains("    println(\"a,b=1\", y)"));
    // Idempotent
    let second =
        kryptc::fmt::format_source(&formatted).expect("formatted output should remain valid");
    assert_eq!(formatted, second);
}

#[test]
fn compiles_dyn_trait_dispatch() {
    let src = r#"
trait Printable:
    def label(&self) -> str

struct Dog:
    age: i64

struct Cat:
    lives: i64

impl Printable for Dog:
    def label(&self) -> str:
        return "dog"

impl Printable for Cat:
    def label(&self) -> str:
        return "cat"

def show(p: &dyn Printable):
    println("{}", p.label())

def main():
    let d = Dog(age: 3)
    let c = Cat(lives: 9)
    show(&d)
    let items: Vec[&dyn Printable] = [&d, &c]
    for it in items:
        println("{}", it.label())
"#;
    let c = compile_to_c(src).expect("should compile dyn Trait");
    assert!(c.contains("struct VTable_Printable"));
    assert!(c.contains("kr_Dyn_Printable"));
    assert!(c.contains("_kr_vt_Printable_Dog"));
    assert!(c.contains("_kr_vt_Printable_Cat"));
    assert!(c.contains("_kr_dyn_thunk_Printable_Dog_label"));
}

#[test]
fn rejects_unimplemented_dyn_trait_coercion() {
    let src = r#"
trait Printable:
    def show(&self)

struct Rock:
    mass: i64

def render(p: &dyn Printable):
    p.show()

def main():
    let r = Rock(mass: 5)
    render(&r)
"#;
    let err = check_source(src).expect_err("expected missing trait impl error");
    assert!(
        err.message.contains("does not implement trait"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn rejects_mut_method_on_immut_dyn_trait() {
    let src = r#"
trait Counter:
    def inc(&mut self)

struct Tally:
    n: i64

impl Counter for Tally:
    def inc(&mut self):
        self.n += 1

def bad(c: &dyn Counter):
    c.inc()

def main():
    let t = Tally(n: 0)
    bad(&t)
"#;
    let err = check_source(src).expect_err("expected mutability error on &dyn Counter");
    assert!(
        err.message.contains("&mut self"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn lsp_initialize_diagnostics_and_hover() {
    let mut srv = kryptc::lsp::LspServer::new();
    let (init_resp, exit) =
        srv.handle_message(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#);
    assert!(!exit);
    assert_eq!(init_resp.len(), 1);
    assert!(init_resp[0].contains("hoverProvider"));
    assert!(init_resp[0].contains("documentFormattingProvider"));

    let valid_doc = r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///test.kr","text":"def main():\n    let count=42\n    println(\"{}\", count)\n"}}}"#;
    let (diags_ok, _) = srv.handle_message(valid_doc);
    assert_eq!(diags_ok.len(), 1);
    assert!(diags_ok[0].contains("\"diagnostics\":[]"));

    let fmt_req = r#"{"jsonrpc":"2.0","id":3,"method":"textDocument/formatting","params":{"textDocument":{"uri":"file:///test.kr"}}}"#;
    let (fmt_resp, _) = srv.handle_message(fmt_req);
    assert_eq!(fmt_resp.len(), 1);
    assert!(
        fmt_resp[0].contains("let count = 42"),
        "unexpected formatting response: {}",
        fmt_resp[0]
    );

    // Hover on `count` (line 1, character 9)
    let hover_req = r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///test.kr"},"position":{"line":1,"character":9}}}"#;
    let (hover_resp, _) = srv.handle_message(hover_req);
    assert_eq!(hover_resp.len(), 1);
    assert!(
        hover_resp[0].contains("i64"),
        "unexpected hover: {}",
        hover_resp[0]
    );

    // Invalid code produces diagnostic
    let bad_doc = r#"{"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":"file:///test.kr"},"contentChanges":[{"text":"def main():\n    let x: i64 = \"oops\"\n"}]}}"#;
    let (diags_err, _) = srv.handle_message(bad_doc);
    assert_eq!(diags_err.len(), 1);
    assert!(diags_err[0].contains("type mismatch"));

    let (_, exit_now) = srv.handle_message(r#"{"jsonrpc":"2.0","method":"exit"}"#);
    assert!(exit_now);
}

#[test]
fn compiles_task_describe_borrowed_string_field() {
    let src = r#"
enum TaskStatus:
    Pending
    InProgress
    Completed

struct Task:
    id: i64
    title: String
    priority: i64
    status: TaskStatus

impl Task:
    def describe(&self):
        println(
            "[{}] {} | Priority: {}",
            self.id,
            self.title.as_str(),
            self.priority
        )

def print_task(task: &Task):
    task.describe()

def main():
    let t = Task(
        id: 1,
        title: String.from("Write compiler tests"),
        priority: 3,
        status: TaskStatus.Pending
    )
    print_task(&t)
"#;
    let c = compile_to_c(src).expect("should allow borrowed .as_str() on Task.title");
    assert!(c.contains("self->title.data"));
}

#[test]
fn allows_shared_ref_string_field_read() {
    let src = r#"
struct User:
    name: String

impl User:
    def display(&self):
        println("{}", self.name.as_str())

def main():
    let u = User(name: String.from("Aakib"))
    u.display()
"#;
    let c = compile_to_c(src).expect("Test A: shared-ref String read should pass");
    assert!(c.contains("kr_m_User_display"));
    assert!(c.contains("self->name.data"));
}

#[test]
fn allows_clone_non_copy_field_via_shared_ref() {
    let src = r#"
struct User:
    name: String

impl User:
    def duplicate_name(&self) -> String:
        return self.name.clone()

def main():
    let u = User(name: String.from("Aakib"))
    let copy = u.duplicate_name()
    println("{}", copy.as_str())
"#;
    let c = compile_to_c(src).expect("Test B: clone non-Copy field via &self should pass");
    assert!(c.contains("krypt_string_clone"));
}

#[test]
fn rejects_moving_non_copy_field_out_of_borrowed_struct() {
    let src = r#"
struct User:
    name: String

def extract(user: &User) -> String:
    return user.name

def main():
    return
"#;
    let err =
        check_source(src).expect_err("Test C/H: moving non-Copy field out of &User must fail");
    assert!(
        err.message
            .contains("cannot move non-Copy field 'name' out of struct 'User'"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn rejects_mutating_field_through_shared_ref() {
    let src = r#"
struct User:
    name: String

def modify(user: &User):
    user.name.push_str("!")

def main():
    let u = User(name: String.from("Aakib"))
    modify(&u)
"#;
    let err = check_source(src).expect_err("Test D: mutating field through &User must fail");
    assert!(
        err.message.contains("immutable"),
        "unexpected error: {}",
        err.message
    );

    let src_self = r#"
struct User:
    name: String

impl User:
    def bad_append(&self):
        self.name.push_str("!")

def main():
    return
"#;
    let err_self = check_source(src_self).expect_err("mutating field through &self must fail");
    assert!(
        err_self.message.contains("immutable"),
        "unexpected error: {}",
        err_self.message
    );

    let src_immut_var = r#"
struct User:
    name: String

def main():
    let u = User(name: String.from("Aakib"))
    u.name.push_str("!")
"#;
    let err_var =
        check_source(src_immut_var).expect_err("mutating field on immutable let binding must fail");
    assert!(
        err_var.message.contains("immutable"),
        "unexpected error: {}",
        err_var.message
    );
}

#[test]
fn allows_mutating_field_through_mut_ref_and_nested_fields() {
    let src = r#"
struct Inner:
    name: String

struct Outer:
    inner: Inner

impl Inner:
    def rename(&mut self):
        self.name.push_str("!")

def modify(user: &mut Inner):
    user.name.push_str("?")

def read_nested(o: &Outer) -> str:
    return o.inner.name.as_str()

def mutate_nested(o: &mut Outer):
    o.inner.name.push_str("*")

def main():
    let mut o = Outer(inner: Inner(name: String.from("Krypt")))
    mutate_nested(&mut o)
    modify(&mut o.inner)
    o.inner.rename()
    println("{}", read_nested(&o))
"#;
    let c = compile_to_c(src).expect("Test E/F/G: mutating & reading nested fields should pass");
    assert!(c.contains("krypt_string_push_str"));
    assert!(c.contains("o->inner.name.data"));
}

#[test]
fn allows_shared_borrow_of_field_and_rejects_mut_borrow_of_immut_field() {
    let ok_src = r#"
struct User:
    name: String

def read_str(s: &String):
    println("{}", s.as_str())

impl User:
    def show(&self):
        read_str(&self.name)

def main():
    let u = User(name: String.from("Krypt"))
    u.show()
"#;
    compile_to_c(ok_src).expect("borrowing &self.name should succeed");

    let bad_src = r#"
struct User:
    name: String

def push_mut(s: &mut String):
    s.push_str("!")

def bad(user: &User):
    push_mut(&mut user.name)

def main():
    return
"#;
    let err = check_source(bad_src).expect_err("&mut user.name on &User must fail");
    assert!(
        err.message.contains("immutable"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn rejects_moving_non_copy_field_to_by_value_method() {
    let src = r#"
struct Inner:
    label: String

struct Holder:
    inner: Inner

impl Inner:
    def consume(self):
        println("{}", self.label.as_str())

def take(h: &Holder):
    h.inner.consume()

def main():
    return
"#;
    let err = check_source(src).expect_err("calling by-value method on non-Copy field must fail");
    assert!(
        err.message.contains("cannot move non-Copy"),
        "unexpected error: {}",
        err.message
    );
}

fn compile_and_run(test_name: &str, src: &str) -> std::process::Output {
    let c_code =
        compile_to_c(src).unwrap_or_else(|e| panic!("{}: compile failed: {}", test_name, e));
    compile_c_and_run(test_name, &c_code)
}

fn compile_c_and_run(test_name: &str, c_code: &str) -> std::process::Output {
    let id = format!("{}_{}", std::process::id(), test_name);
    let c_path = std::env::temp_dir().join(format!("krypt_test_{}.c", id));
    let exe_suffix = if cfg!(windows) { ".exe" } else { "" };
    let exe_path = std::env::temp_dir().join(format!("krypt_test_{}{}", id, exe_suffix));
    std::fs::write(&c_path, c_code).expect("write temp c");
    let mut gcc = std::process::Command::new("gcc");
    gcc.arg("-std=c99")
        .arg("-O2")
        .arg("-Wall")
        .arg("-Werror=implicit-function-declaration")
        .arg(&c_path)
        .arg("-o")
        .arg(&exe_path)
        .arg("-lm");
    if !cfg!(windows) {
        gcc.arg("-pthread");
    }
    if std::env::var_os("KRYPT_SANITIZE").is_some() {
        gcc.args([
            "-O1",
            "-g",
            "-fno-omit-frame-pointer",
            "-fsanitize=address,undefined",
            "-fno-sanitize-recover=all",
        ]);
    }
    let cc = gcc.output();
    let _ = std::fs::remove_file(&c_path);
    let cc = cc.unwrap_or_else(|e| panic!("{test_name}: native tests require gcc on PATH: {e}"));
    assert!(
        cc.status.success(),
        "{}: gcc failed:\n{}\n--- C ---\n{}",
        test_name,
        String::from_utf8_lossy(&cc.stderr),
        c_code
    );
    let out = std::process::Command::new(&exe_path)
        .output()
        .expect("run compiled test binary");
    let _ = std::fs::remove_file(&exe_path);
    out
}

#[test]
fn executes_slice_coercion_and_recursive_box_enum() {
    let src = r#"
enum List:
    Nil
    Cons(i64, Box[List])

def sum_slice(xs: &[i64]) -> i64:
    let mut total = 0
    for i in 0..xs.len():
        total += xs[i]
    return total

def sum_list(node: &List) -> i64:
    match node:
        case Nil:
            return 0
        case Cons(head, tail):
            return head + sum_list(&*tail)

def main():
    let mut v: Vec[i64] = Vec.new()
    v.push(10)
    v.push(20)
    v.push(30)
    let list = Cons(1, Box.new(Cons(2, Box.new(Cons(3, Box.new(Nil))))))
    println("slice={} list={}", sum_slice(&v), sum_list(&list))
"#;
    let out = compile_and_run("slice_box", src);
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "slice=60 list=6"
    );
}

#[test]
fn executes_c99_keywords_shadowing_and_multiline_chaining() {
    let src = r#"
def double(int: i64, register: i64) -> i64:
    return int * 2 + register

def main():
    let x = double(5, 3)
    let x = String.from("shadow")
    let mut nums: Vec[i64] = Vec.new()
    nums.push(1)
    nums.push(2)
    nums.push(3)
    nums.push(4)
    let evens_doubled = nums
        .filter(|n| n % 2 == 0)
        .map(|n| double(n, 0))
    println("{} {} {}", x, evens_doubled[0], evens_doubled[1])
"#;
    let out = compile_and_run("kw_shadow_chain", src);
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "shadow 4 8");
}

#[test]
fn executes_str_string_equality_self_reassign_and_drops() {
    let src = r#"
def make_tag(flag: bool) -> str:
    if flag:
        return "yes"
    return "no"

def main():
    let a = make_tag(true)
    let b = make_tag(true)
    let c = make_tag(false)
    assert(a == b, "runtime str equality")
    assert(a != c, "runtime str inequality")

    let mut s = String.from("alpha")
    let s2 = String.from("alpha")
    assert(s == s2, "String == String")
    s = s.clone()
    assert(s.as_str() == "alpha", "String == str after self-clone reassign")

    let mut total = 0
    for i in 0..5:
        let tmp = String.from("loop")
        if i == 2:
            continue
        if i == 4:
            break
        total += tmp.len()
    println("ok {} {}", s, total)
"#;
    let out = compile_and_run("eq_reassign_loop", src);
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "ok alpha 12");
}

#[test]
fn executes_match_by_ref_and_result_main_exit_code() {
    let ok_src = r#"
def main() -> Result[(), str]:
    let opt = Some(42)
    let r = &opt
    match r:
        case Some(v):
            println("got {}", v)
        case None:
            return Err("none")
    return Ok(())
"#;
    let out = compile_and_run("result_main_ok", ok_src);
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "got 42");

    let err_src = r#"
def main() -> Result[(), str]:
    return Err("boom")
"#;
    let out = compile_and_run("result_main_err", err_src);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("Error: boom"),
        "unexpected stderr: {}",
        stderr
    );
}

#[test]
fn rejects_loop_move_mutation_and_match_soundness_bugs() {
    // 1. Moving outer non-Copy variable inside loop
    let loop_move = r#"
def take(s: String):
    println("{}", s)

def main():
    let s = String.from("hi")
    for i in 0..3:
        take(s)
"#;
    assert!(check_source(loop_move).is_err());

    // 2. Mutating Vec while iterating over it
    let for_mut = r#"
def main():
    let mut v: Vec[i64] = Vec.new()
    v.push(1)
    for x in v:
        v.push(x)
"#;
    assert!(check_source(for_mut).is_err());

    // 3. Index assignment through immutable binding
    let immut_idx = r#"
def main():
    let v: Vec[i64] = Vec.new()
    v[0] = 42
"#;
    assert!(check_source(immut_idx).is_err());

    // 4. Non-exhaustive match claiming return coverage
    let non_exh_ret = r#"
enum Color:
    Red
    Blue

def to_num(c: Color) -> i64:
    match c:
        case Red:
            return 1
"#;
    assert!(check_source(non_exh_ret).is_err());

    // 5. Moving non-Copy pattern binding out of borrowed match
    let match_move = r#"
enum Msg:
    Text(String)

def main():
    let m = Text(String.from("hello"))
    match m:
        case Text(s):
            let moved: String = s
            println("{}", moved)
"#;
    assert!(check_source(match_move).is_err());

    // 6. Struct equality must be rejected
    let struct_eq = r#"
struct P:
    x: i64

def main():
    let a = P(x: 1)
    let b = P(x: 1)
    let eq = a == b
"#;
    assert!(check_source(struct_eq).is_err());
}

#[test]
fn rejects_closure_escape_try_scope_and_nonliteral_format() {
    // 1. `?` inside closure must not inherit outer Result return type
    let try_in_closure = r#"
def parse(flag: bool) -> Result[i64, str]:
    if flag:
        return Ok(1)
    return Err("bad")

def main() -> Result[(), str]:
    let f = |x: bool| -> i64: parse(x)?
    let _ = f(true)
    return Ok(())
"#;
    assert!(check_source(try_in_closure).is_err());

    // 2. Returning capturing closure inside a struct
    let escape_in_struct = r#"
struct Wrapper:
    f: fn(i64) -> i64

def make(k: i64) -> Wrapper:
    return Wrapper(f: |x| x + k)

def main():
    return
"#;
    assert!(check_source(escape_in_struct).is_err());

    // 3. Non-literal format string
    let nonlit_fmt = r#"
def main():
    let fmt = "hi {}"
    println(fmt, 1)
"#;
    assert!(check_source(nonlit_fmt).is_err());

    // 4. Duplicate param name
    let dup_param = r#"
def f(x: i64, x: i64) -> i64:
    return x

def main():
    return
"#;
    assert!(check_source(dup_param).is_err());
}

#[test]
fn compiles_multi_module_with_colliding_names_and_handles_manifest_quotes() {
    // Malformed quotes now produce a line-specific error rather than a literal quote.
    let err = parse_manifest("[package]\nname = \"\nversion = \"0.1.0\"").unwrap_err();
    assert!(err.contains("line 2") && err.contains("unterminated"));

    let dir = std::env::temp_dir().join(format!("krypt_mod_collision_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("src/a.kr"),
        "def helper() -> i64:\n    return 10\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/b.kr"),
        "def helper() -> i64:\n    return 32\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.kr"),
        "import a\nimport b\ndef main():\n    println(\"{}\", a.helper() + b.helper())\n",
    )
    .unwrap();

    let (_loaded, c) = kryptc::compile_file_to_c(&dir.join("src/main.kr"))
        .expect("multi-module colliding function names should compile cleanly");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(c.contains("krypt_main"));
}

#[test]
fn executes_phase1_consistency_features() {
    let src = r#"
enum Color:
    Red
    Green
    Blue

def maybe(flag: bool) -> Option[i64]:
    if flag:
        return Some(42)
    return None

def fallible(flag: bool) -> Result[i64, str]:
    if flag:
        return Ok(10)
    return Err("fail")

def main():
    let s = String.from("krypt")
    assert(s == "krypt", "String == str")
    assert("krypt" == s, "str == String")
    assert(&s == "krypt", "&String == str")
    assert(s != "rust", "String != str")

    let c1 = Color.Red
    let c2 = Color.Green
    assert(c1 == Color.Red, "unit enum ==")
    assert(c1 != c2, "unit enum !=")

    assert(maybe(true).is_some(), "is_some")
    assert(maybe(false).is_none(), "is_none")
    assert(maybe(true).unwrap_or(0) == 42, "Option unwrap_or some")
    assert(maybe(false).unwrap_or(99) == 99, "Option unwrap_or none")

    assert(fallible(true).is_ok(), "is_ok")
    assert(fallible(false).is_err(), "is_err")
    assert(fallible(true).unwrap_or(0) == 10, "Result unwrap_or ok")
    assert(fallible(false).unwrap_or(77) == 77, "Result unwrap_or err")
    println("phase1 ok")
"#;
    let out = compile_and_run("phase1_consistency", src);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "phase1 ok");
}

#[test]
fn executes_parallel_spawn_channel_and_mutex() {
    let src = r#"
def sum_slice(xs: &[i64]) -> i64:
    let mut total = 0
    for n in xs:
        total += n
    return total

def producer(ch: &Channel[String]):
    ch.send(String.from("alpha"))
    ch.send(String.from("beta"))
    ch.close()

def consumer(ch: &Channel[String]) -> i64:
    let mut count = 0
    while true:
        match ch.recv():
            case Some(msg):
                assert(msg.len() > 0, "received non-empty")
                count += 1
            case None:
                break
    return count

def add_one(v: &mut i64) -> i64:
    *v += 1
    return *v

def bump(m: &Mutex[i64], times: i64):
    for i in 0..times:
        let _cur = m.with(add_one)

def main():
    let mut left = [1, 2, 3, 4]
    let right = [5, 6, 7, 8]
    let ch: Channel[String] = Channel.new()
    let mtx = Mutex.new(0)

    let mut s1 = 0
    let mut s2 = 0
    let mut msg_count = 0

    parallel:
        let h1 = spawn sum_slice(&left)
        let h2 = spawn sum_slice(&right)
        let hp = spawn producer(&ch)
        let hc = spawn consumer(&ch)
        let hm1 = spawn bump(&mtx, 50)
        let hm2 = spawn bump(&mtx, 50)
        s1 = h1.join()
        s2 = h2.join()
        hp.join()
        msg_count = hc.join()
        hm1.join()
        hm2.join()

    # Left is usable for mutation again after parallel: joins!
    left.push(100)
    assert(s1 == 10, "left sum")
    assert(s2 == 26, "right sum")
    assert(msg_count == 2, "channel count")
    assert(mtx.with(|v| *v) == 100, "mutex total")
    assert(mtx.get() == 100, "mutex get")
    assert(left.len() == 5, "left mutated after parallel")
    println("parallel ok")
"#;
    let out = compile_and_run("parallel_spawn_channel_mutex", src);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "parallel ok");
}

#[test]
fn executes_parallel_auto_join_and_move_capture() {
    let src = r#"
def consume_vec(v: Vec[i64]) -> i64:
    return v.len()

def work(ch: &Channel[i64]):
    ch.send(7)

def main():
    let data = [1, 2, 3]
    let ch: Channel[i64] = Channel.new()
    parallel:
        let _h = spawn consume_vec(data)
        spawn work(&ch)
    ch.close()
    assert(ch.recv().unwrap_or(0) == 7, "auto-joined child sent message")
    println("autojoin ok")
"#;
    let out = compile_and_run("parallel_autojoin", src);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "autojoin ok");
}

#[test]
fn rejects_unsafe_concurrency_patterns() {
    // 1. spawn outside parallel:
    let outside = "def main():\n    let _h = spawn (1 + 2)\n";
    let err = check_source(outside).expect_err("spawn outside parallel must fail");
    assert!(err.message.contains("parallel:"));

    // 2. Conflicting &mut across sibling spawns
    let double_mut = r#"
def inc(x: &mut i64):
    *x += 1

def main():
    let mut n = 0
    parallel:
        let _a = spawn inc(&mut n)
        let _b = spawn inc(&mut n)
"#;
    let err = check_source(double_mut).expect_err("two &mut spawns must fail");
    assert!(err.message.contains("already borrowed"));

    // 3. Mutating while borrowed by parallel spawn
    let mut_while_par = r#"
def read_v(v: &Vec[i64]) -> i64:
    return v.len()

def main():
    let mut xs = [1, 2]
    parallel:
        let _h = spawn read_v(&xs)
        xs.push(3)
"#;
    let err =
        check_source(mut_while_par).expect_err("mutating outer vec inside parallel must fail");
    assert!(err.message.contains("borrowed"));

    // 4. Channel containing borrowed references rejected
    let chan_ref = "def main():\n    let _c: Channel[&i64] = Channel.new()\n";
    let err = check_source(chan_ref).expect_err("Channel[&T] must fail");
    assert!(err.message.contains("borrowed references"));

    // 5. Escaping JoinHandle out of parallel: into outer Vec
    let escape_jh = r#"
def main():
    let mut hs: Vec[JoinHandle[i64]] = []
    parallel:
        hs.push(spawn (1 + 1))
"#;
    let err = check_source(escape_jh).expect_err("pushing JoinHandle to outer Vec must fail");
    assert!(err.message.contains("outside 'parallel:'"));

    // 6. Use after Move into spawn
    let move_use = r#"
def take(s: String) -> i64:
    return s.len()

def main():
    let s = String.from("hi")
    parallel:
        let _h = spawn take(s)
    println("{}", s.len())
"#;
    let err = check_source(move_use).expect_err("use after move into spawn must fail");
    assert!(err.message.contains("moved"));
}

#[test]
fn executes_tensor_ops_and_persistence() {
    let dir = std::env::temp_dir();
    let csv_path = dir.join(format!("krypt_ml_{}.csv", std::process::id()));
    let bin_path = dir.join(format!("krypt_ml_{}.ktensor", std::process::id()));
    let csv_str = csv_path.to_string_lossy().replace('\\', "/");
    let bin_str = bin_path.to_string_lossy().replace('\\', "/");

    std::fs::write(
        &csv_path,
        "f1,f2,label\n1.0,2.0,0.0\n3.0,4.0,1.0\n5.0,6.0,0.0\n7.0,8.0,1.0\n",
    )
    .expect("write temp csv");

    let src = format!(
        r#"
import std.ml

def run_ml() -> Result[(), str]:
    let a = Tensor.from_vec(2, 2, [1.0, 2.0, 3.0, 4.0])?
    let b = Tensor.eye(2)
    let prod = a.matmul(&b).add(&Tensor.ones(2, 2))
    assert(prod.rows() == 2 and prod.cols() == 2, "matmul shape")
    assert(prod.at(0, 0) > 1.99 and prod.at(0, 0) < 2.01, "prod(0,0)")
    assert(prod.at(1, 1) > 4.99 and prod.at(1, 1) < 5.01, "prod(1,1)")

    let mut m = a.clone()
    m.set(0, 1, 9.0)
    assert(m.max() > 8.99 and m.min() < 1.01, "min/max")

    let probs = Tensor.from_vec(2, 2, [1.0, 3.0, 4.0, 1.0])?.softmax()
    let preds = probs.argmax_rows()
    assert(preds.len() == 2 and preds[0] == 1 and preds[1] == 0, "argmax_rows")

    m.save("{bin}")?
    let loaded = Tensor.load("{bin}")?
    assert(loaded.at(0, 1) > 8.99, "loaded tensor value")

    let mut data = std.ml.load_csv("{csv}", true)?
    assert(data.rows() == 4 and data.cols() == 3, "csv shape")
    let tr = std.ml.slice_train(&data, 0.5)
    let te = std.ml.slice_test(&data, 0.5)
    assert(tr.rows() == 2 and te.rows() == 2, "train/test split")
    std.ml.standardize(&mut data)
    assert(data.at(0, 0) < 0.0 and data.at(3, 0) > 0.0, "standardized")
    return Ok(())

def main() -> i64:
    match run_ml():
        case Ok(_):
            println("tensor ok")
            return 0
        case Err(e):
            println("err: {{}}", e)
            return 1
"#,
        csv = csv_str,
        bin = bin_str
    );

    let o = compile_and_run("tensor_ops_persistence", &src);
    let _ = std::fs::remove_file(&csv_path);
    let _ = std::fs::remove_file(&bin_path);
    assert!(
        o.status.success(),
        "stdout: {}, stderr: {}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "tensor ok");
}

#[test]
fn executes_ml_tape_autograd_training() {
    let src = r#"
import std.ml

def train_xor() -> Result[(), str]:
    let x = Tensor.from_vec(4, 2, [0.0, 0.0,  0.0, 1.0,  1.0, 0.0,  1.0, 1.0])?
    let y = Tensor.from_vec(4, 1, [0.0, 1.0, 1.0, 0.0])?

    let mut w1 = Tensor.from_vec(2, 4, [0.8, -0.7, 0.5, -0.9,  0.7, 0.8, -0.6, 0.4])?
    let mut b1 = Tensor.zeros(1, 4)
    let mut w2 = Tensor.from_vec(4, 1, [0.9, -0.8, 0.7, -0.6])?
    let mut b2 = Tensor.zeros(1, 1)

    let mut m_w1 = Tensor.zeros(2, 4)
    let mut v_w1 = Tensor.zeros(2, 4)
    let mut final_loss = 1.0

    for epoch in 1..401:
        let mut tape = Tape.new()
        let vx = tape.input(&x)
        let vy = tape.input(&y)
        let vw1 = tape.param(&w1)
        let vb1 = tape.param(&b1)
        let vw2 = tape.param(&w2)
        let vb2 = tape.param(&b2)

        let h = tape.tanh(tape.add_bias(tape.matmul(vx, vw1), vb1))
        let out = tape.sigmoid(tape.add_bias(tape.matmul(h, vw2), vb2))
        let loss = tape.mse_loss(out, vy)

        tape.backward(loss)
        if epoch == 400:
            let lv = tape.value(loss)
            final_loss = lv.at(0, 0)
            let preds = tape.value(out)
            let acc = std.ml.accuracy(&preds, &y)
            assert(acc > 0.99, "xor accuracy 100%")

        let gw1 = tape.grad(vw1)
        std.ml.adam_step(&mut w1, &gw1, &mut m_w1, &mut v_w1, 0.05, epoch)
        tape.sgd_step(&mut b1, vb1, 0.2)
        tape.sgd_step(&mut w2, vw2, 0.2)
        tape.sgd_step(&mut b2, vb2, 0.2)

    assert(final_loss < 0.05, "xor converged")

    # Also test cross_entropy_loss backward pass
    let mut ce_tape = Tape.new()
    let logits = Tensor.from_vec(2, 2, [2.0, 0.1,  0.1, 2.0])?
    let targets = Tensor.from_vec(2, 1, [0.0, 1.0])?
    let vl = ce_tape.param(&logits)
    let vt = ce_tape.input(&targets)
    let ce = ce_tape.cross_entropy_loss(vl, vt)
    ce_tape.backward(ce)
    let g = ce_tape.grad(vl)
    assert(g.at(0, 0) < 0.0 and g.at(1, 1) < 0.0, "ce gradient direction")
    return Ok(())

def main() -> i64:
    match train_xor():
        case Ok(_):
            println("autograd ok")
            return 0
        case Err(e):
            println("err: {}", e)
            return 1
"#;
    let o = compile_and_run("ml_tape_autograd", src);
    assert!(
        o.status.success(),
        "stdout: {}, stderr: {}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "autograd ok");
}

#[test]
fn rejects_invalid_ml_calls() {
    // 1. std.ml without import
    let unimported = r#"
def main():
    let _r = std.ml.load_csv("a.csv", true)
"#;
    let err = check_source(unimported).expect_err("std.ml without import must fail");
    assert!(err.message.contains("not imported"));

    // 2. Tape cannot cross threads in parallel/spawn or Channel
    let send_tape = r#"
def touch(t: &Tape) -> i64:
    return 0

def main():
    let tape = Tape.new()
    parallel:
        let _h = spawn touch(&tape)
"#;
    let err = check_source(send_tape).expect_err("Tape cannot cross threads");
    assert!(err.message.contains("Sync") || err.message.contains("Send"));

    // 3. Cannot mutate immutable Tensor via set() or std.ml.standardize
    let immut_std = r#"
import std.ml

def bad(t: &Tensor):
    std.ml.standardize(&mut *t)
"#;
    let err = check_source(immut_std).expect_err("standardize on &Tensor must fail");
    assert!(err.message.contains("immutable") || err.message.contains("cannot"));
}

#[test]
fn loop_edges_preserve_ownership() {
    let prefix = "def take(s: String):\n    return\n\ndef test_move(s: String) -> bool:\n    return true\n\ndef main():\n    let mut s = String.from(\"x\")\n";
    for body in [
        "    for i in 0..2:\n        take(s)\n        continue",
        "    while test_move(s):\n        continue",
        "    if test_move(s):\n        return\n    take(s)",
        "    for i in 0..2:\n        match i:\n            case 0:\n                take(s)\n                continue\n            case _:\n                break",
        "    while true:\n        if true:\n            take(s)\n            continue",
        "    for i in 0..2:\n        if i == 1:\n            take(s)\n            break\n    take(s)",
        "    for i in 0..2:\n        while true:\n            take(s)\n            break",
        "    take(s)\n    for i in 0..0:\n        s = String.from(\"new\")\n    take(s)",
    ] {
        let err = check_source(&format!("{prefix}{body}\n")).expect_err(body);
        assert!(err.message.contains("mov"), "{body}: {err}");
    }
    for body in [
        "    for i in 0..2:\n        take(s)\n        s = String.from(\"new\")\n        continue\n    take(s)",
        "    while true:\n        take(s)\n        break",
        "    while true:\n        take(s)\n        return\n    take(s)",
        "    for i in 0..2:\n        let t = String.from(\"t\")\n        take(t)\n        continue",
    ] {
        check_source(&format!("{prefix}{body}\n")).unwrap_or_else(|e| panic!("{body}: {e}"));
    }
}

#[test]
fn rejects_reference_escape_through_local_aliases() {
    for body in [
        "def bad() -> &i64:\n    let x = 5\n    let r = &x\n    return r",
        "def bad() -> &i64:\n    let x = 5\n    let r = &x\n    let alias = r\n    return alias",
        "def bad() -> Option[&i64]:\n    let x = 5\n    let r = &x\n    return Some(r)",
        "struct Holder:\n    item: &i64\n\ndef bad() -> Holder:\n    let x = 5\n    return Holder(item: &x)",
        "def bad() -> &[i64]:\n    let xs = [1, 2]\n    let view: &[i64] = &xs\n    return view",
    ] {
        let err = check_source(&format!("{body}\n\ndef main():\n    return\n")).expect_err(body);
        assert!(err.message.contains("local variable"), "{body}: {err}");
    }
}

#[test]
fn slice_keeps_owner_borrowed() {
    let err = check_source("def main():\n    let mut xs = [1, 2]\n    let view: &[i64] = &xs\n    xs.push(3)\n    println(\"{}\", view.len())\n").expect_err("mutated a borrowed vector");
    assert!(err.message.contains("borrow"), "{err}");
}

#[test]
fn dense_model_round_trip_and_invalid_files() {
    let path = std::env::temp_dir().join(format!("krypt_model_{}.kmodel", std::process::id()));
    let file = path.to_string_lossy().replace('\\', "/");
    let src = include_str!("../examples/ml_model.kr").replace("classifier.kmodel", &file);
    let out = compile_and_run("dense_model", &src);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let valid = std::fs::read(&path).unwrap();
    assert_eq!(&valid[..8], b"KDENSE01");
    assert_eq!(valid[8], 3);
    assert_eq!(&valid[9..17], b"KTENSOR2");
    let mut bad_activation = valid.clone();
    bad_activation[8] = 99;
    let mut trailing = valid.clone();
    trailing.push(42);
    let mut invalid_dims = valid.clone();
    invalid_dims[17..25].copy_from_slice(&(-1_i64).to_ne_bytes());
    let mut mismatched = valid.clone();
    // The second matrix keeps its six elements but has the wrong input width.
    let weight_offset = 8 + 1 + 24 + 6 * 4 + 24 + 3 * 4 + 1 + 8;
    mismatched[weight_offset..weight_offset + 8].copy_from_slice(&2_i64.to_ne_bytes());
    mismatched[weight_offset + 8..weight_offset + 16].copy_from_slice(&3_i64.to_ne_bytes());
    let mut code = String::from("def main():\n");
    let mut bad_paths = Vec::new();
    for (i, bytes) in [
        b"anything".to_vec(),
        b"KDENSE01\0".to_vec(),
        bad_activation,
        invalid_dims,
        mismatched,
        valid[..valid.len() - 2].to_vec(),
        valid[..valid.len() - 1].to_vec(),
        trailing,
    ]
    .into_iter()
    .enumerate()
    {
        let bad = path.with_extension(format!("bad{i}"));
        std::fs::write(&bad, bytes).unwrap();
        let name = bad.to_string_lossy().replace('\\', "/");
        code.push_str(&format!("    let result{i} = DenseModel.load(\"{name}\")\n    assert(result{i}.is_err(), \"bad model {i}\")\n"));
        bad_paths.push(bad);
    }
    let out = compile_and_run("dense_bad_files", &code);
    for p in bad_paths {
        let _ = std::fs::remove_file(p);
    }
    let _ = std::fs::remove_file(path);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn dense_model_validates_shapes_and_owns_snapshots() {
    let src = r#"
def main() -> Result[(), str]:
    let mut model = DenseModel.new()
    let mut w = Tensor.eye(2)
    let mut b = Tensor.ones(1, 2)
    let x = Tensor.ones_f32(3, 2)
    let empty = model.predict(&x)
    assert(empty.is_err(), "empty")
    let invalid = model.add(&w, &b, "unsupported")
    assert(invalid.is_err(), "activation")
    let bad_bias = model.add(&w, &w, "linear")
    assert(bad_bias.is_err(), "bias")
    model.add(&w, &b, "linear")?
    let wrong = model.add(&b, &b, "relu")
    assert(wrong.is_err(), "layer width")
    let wrong_x = model.predict(&Tensor.ones(1, 3))
    assert(wrong_x.is_err(), "input width")
    w.set(0, 0, 9.0)
    b.set(0, 0, 8.0)
    let p = model.predict(&x)?
    assert(not p.is_f32() and p.sum() == 12.0, "model owns weights and bias")
    let eye = Tensor.eye_f32(2)
    let zeros = Tensor.zeros_f32(1, 2)
    model.add(&eye, &zeros, "relu")?
    model.add(&eye, &zeros, "sigmoid")?
    let next = model.predict(&x)?
    assert(next.at(0, 0) > 0.8807 and next.at(0, 0) < 0.8809, "sigmoid")
    assert(p.sum() == 12.0, "independent predictions")
    return Ok(())
"#;
    let out = compile_and_run("dense_validate", src);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn dense_model_requires_ownership_and_mutable_add() {
    for stmt in [
        "let result = model.add(&w, &w, \"linear\")",
        "let result = model.predict(1)",
        "let result = DenseModel.load(1)",
        "let other = model\n    let result = model.predict(&w)",
    ] {
        let src = format!("def main():\n    let model = DenseModel.new()\n    let w = Tensor.eye(1)\n    {stmt}\n");
        assert!(check_source(&src).is_err(), "accepted {stmt}");
    }
}

#[test]
fn matmul_handles_precision_blocks_tails_and_empty_shapes() {
    let c = concat!(
        "#include <assert.h>\n#include <inttypes.h>\n#include <math.h>\n",
        "#include <stdbool.h>\n#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n",
        include_str!("../runtime/ml.h"),
        r#"
int main(void) {
    const int widths[] = {0, 1, 7, 10, 63, 64, 65, 128, 131};
    for (int type = 0; type < 4; type++)
    for (int m = 0; m <= 5; m++)
    for (int k = 0; k <= 9; k += 9)
    for (size_t t = 0; t < sizeof(widths)/sizeof(widths[0]); t++) {
        int n = widths[t];
        KryptTensor a = krypt_tensor_uniform(m, k, -1, 1, 17, type & 1);
        KryptTensor b = krypt_tensor_uniform(k, n, -1, 1, 42, type & 2);
        KryptTensor y = krypt_tensor_matmul(&a, &b);
        assert(y.rows == m && y.cols == n && y.is_f32 == (type == 3));
        for (int i = 0; i < m; i++) for (int j = 0; j < n; j++) {
            double ref = 0;
            for (int p = 0; p < k; p++)
                ref += krypt_get(&a, i*k+p) * krypt_get(&b, p*n+j);
            assert(fabs(krypt_get(&y, i*n+j) - ref) < (y.is_f32 ? 1e-6 : 1e-12));
        }
        krypt_drop_Tensor(&a);
        krypt_drop_Tensor(&b);
        krypt_drop_Tensor(&y);
    }
    return 0;
}
"#
    );
    let out = compile_c_and_run("matmul_tails", c);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn float32_training_with_adam() {
    let out = compile_and_run("float32_adam", include_str!("../examples/ml_float32.kr"));
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn float32_storage_conversions_and_mixed_operations() {
    let src = r#"
import std.ml

def main() -> Result[(), str]:
    let data: Vec[f32] = [1.0, 2.0, 3.0, 4.0]
    let a = Tensor.from_vec_f32(2, 2, &data)?
    let eye = Tensor.eye_f32(2)
    let normal = Tensor.randn_f32(1, 3, 42)
    let expected = Tensor.randn(1, 3, 42).to_f32()
    let random = Tensor.uniform_f32(3, 1, -1.0, 1.0, 43)
    assert(eye.is_f32() and eye.sum() == 2.0, "identity")
    assert(normal.is_f32() and std.ml.mse(&normal, &expected) == 0.0, "seeded normal")
    assert(random.is_f32() and random.min() >= -1.0 and random.max() <= 1.0, "uniform")
    let mut b = a.to_f32()
    b.set(0, 0, 16777217.0)
    assert(b.at(0, 0) == 16777216.0 and a.at(0, 0) == 1.0, "f32 rounding and copy")
    let mut wide = a.to_f64()
    wide.set(0, 0, 16777217.0)
    let narrow = wide.to_f32()
    assert(narrow.at(0, 0) == 16777216.0 and wide.at(0, 0) == 16777217.0, "conversion")
    let mixed = a.add(&wide)
    assert(not mixed.is_f32() and mixed.at(0, 0) == 16777218.0, "promote mixed addition")
    let batch = a.batch(1, 1).transpose()
    let flat = batch.reshape(1, 2)?
    assert(flat.is_f32() and flat.at(0, 1) == 4.0, "shape operations")
    let bias = Tensor.ones_f32(1, 2)
    let z = a.mul(&a).div(&a).sub(&a).add_bias(&bias).scale(2.0)
    assert(z.is_f32() and z.sum() == 8.0, "elementwise algebra")
    let p = a.relu().softmax()
    let ids = p.argmax_rows()
    assert(p.is_f32() and ids[0] == 1 and ids[1] == 1, "softmax")
    let rhs = Tensor.ones_f32(2, 35)
    let product = a.matmul(&rhs)
    assert(product.is_f32() and product.at(1, 34) == 7.0, "last matrix block")
    let m1 = wide.matmul(&rhs)
    let m2 = a.matmul(&wide)
    assert(not m1.is_f32() and m1.at(0, 33) == 16777219.0, "wide left")
    assert(not m2.is_f32() and m2.at(0, 0) == 16777223.0, "wide right")
    let empty = Tensor.zeros_f32(0, 2)
    let copy = empty.clone()
    assert(copy.is_f32() and copy.len() == 0, "empty storage")
    let mut normalized = a.clone()
    std.ml.standardize(&mut normalized)
    std.ml.minmax_scale(&mut normalized)
    assert(normalized.is_f32() and normalized.sum() == 2.0, "preprocessing")
    return Ok(())
"#;
    let out = compile_and_run("float32_ops", src);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn float32_gradients_follow_leaf_precision() {
    let src = r#"
import std.ml

def main() -> Result[(), str]:
    let mut w = Tensor.from_vec_f32(1, 2, [2.0, 3.0])?
    let x = Tensor.ones(2, 1)
    let y = Tensor.zeros_f32(2, 2)
    let mut t = Tape.new()
    let vx = t.input(&x)
    let vw = t.param(&w)
    let vy = t.input(&y)
    let pred = t.matmul(vx, vw)
    let loss = t.mse_loss(pred, vy)
    t.backward(loss)
    let g = t.grad(vw)
    let dx = t.grad(vx)
    assert(g.is_f32() and g.at(0, 0) == 2.0 and g.at(0, 1) == 3.0, "weight gradient")
    assert(not dx.is_f32() and dx.at(1, 0) == 6.5, "input gradient")
    t.sgd_step(&mut w, vw, 0.5)
    assert(w.is_f32() and w.sum() == 2.5, "SGD")
    t.zero_grad()
    let reset = t.grad(vw)
    assert(reset.is_f32() and reset.sum() == 0.0, "lazy gradient")
    return Ok(())
"#;
    let out = compile_and_run("float32_grad", src);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn float32_persistence_uses_four_bytes_per_value() {
    let dir = std::env::temp_dir();
    let id = std::process::id();
    let a = dir.join(format!("krypt_f32_{id}.ktensor"));
    let b = dir.join(format!("krypt_f64_{id}.ktensor"));
    let src = format!(
        r#"
import std.ml

def main() -> Result[(), str]:
    let t = Tensor.from_vec_f32(1, 3, [1.5, -2.5, 0.25])?
    let wide = t.to_f64()
    t.save("{a}")?
    wide.save("{b}")?
    let x = Tensor.load("{a}")?
    let y = Tensor.load("{b}")?
    assert(x.is_f32() and not y.is_f32(), "saved precision")
    assert(x.rows() == 1 and x.cols() == 3 and x.at(0, 1) == -2.5, "f32 payload")
    assert(x.sum() == y.sum(), "compatible values")
    return Ok(())
"#,
        a = a.to_string_lossy().replace('\\', "/"),
        b = b.to_string_lossy().replace('\\', "/")
    );
    let out = compile_and_run("float32_io", &src);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let small = std::fs::read(&a).unwrap();
    let large = std::fs::read(&b).unwrap();
    let _ = std::fs::remove_file(a);
    let _ = std::fs::remove_file(b);
    assert_eq!(&small[..8], b"KTENSOR2");
    assert_eq!(&large[..8], b"KTENSOR1");
    assert_eq!(small.len(), 24 + 3 * 4);
    assert_eq!(large.len(), 24 + 3 * 8);
    assert_eq!(&small[24..28], &1.5_f32.to_ne_bytes());
}

#[test]
fn float32_rejects_wrong_types_and_arity() {
    for call in [
        "Tensor.zeros_f32(2)",
        "Tensor.ones_f32(1.0, 2)",
        "Tensor.from_vec_f32(1, 1, &data)",
        "Tensor.zeros(1, 1).to_f32(1)",
        "Tensor.zeros(1, 1).is_f32(1)",
    ] {
        let src = format!(
            "import std.ml\ndef main():\n    let data: Vec[f64] = [1.0]\n    let t = {call}\n"
        );
        assert!(check_source(&src).is_err(), "accepted {call}");
    }
}

#[test]
fn ml_minibatch_training() {
    let out = compile_and_run("ml_minibatch", include_str!("../examples/ml_minibatch.kr"));
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("3 batches per epoch"));
}

#[test]
fn ml_batch_preserves_rows_and_ownership() {
    let src = r#"
import std.ml

def main() -> Result[(), str]:
    let x = Tensor.from_vec(3, 2, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0])?
    assert(x.batch_count(2) == 2 and x.batch_count(3) == 1, "batch count")
    let mut first = x.batch(0, 2)
    assert(first.rows() == 2 and first.at(1, 1) == 4.0, "full batch")
    first.set(0, 0, 9.0)
    assert(x.at(0, 0) == 1.0, "independent storage")
    let last = x.batch(1, 2)
    assert(last.rows() == 1 and last.cols() == 2 and last.at(0, 0) == 5.0, "tail")
    let all_rows = x.batch(0, 9223372036854775807)
    assert(all_rows.rows() == 3, "oversized batch")
    let empty = Tensor.zeros(0, 2)
    assert(empty.batch_count(2) == 0, "empty dataset")
    return Ok(())
"#;
    let out = compile_and_run("ml_batch", src);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn ml_batch_rejects_invalid_arguments() {
    let program = |call: &str| {
        format!("import std.ml\ndef main():\n    let x = Tensor.ones(3, 1)\n    let y = x.{call}\n")
    };
    for call in [
        "batch_count()",
        "batch_count(1.5)",
        "batch(0)",
        "batch(true, 1)",
        "batch(0, 2.5)",
    ] {
        assert!(check_source(&program(call)).is_err(), "accepted {call}");
    }
    for (call, message) in [
        ("batch_count(0)", "size must be positive"),
        ("batch(0, -1)", "size must be positive"),
        ("batch(-1, 1)", "out of bounds"),
        ("batch(2, 2)", "out of bounds"),
    ] {
        let out = compile_and_run("ml_bad_batch", &program(call));
        assert!(!out.status.success(), "accepted {call}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains(message), "{call}: {err}");
    }
}

#[test]
fn ml_tape_allocates_only_reachable_gradients() {
    let c = concat!(
        "#include <assert.h>\n#include <inttypes.h>\n#include <math.h>\n",
        "#include <stdbool.h>\n#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n",
        include_str!("../runtime/ml.h"),
        r#"
int main(void) {
    KryptTape tape = krypt_tape_new();
    KryptTensor x = krypt_tensor_eye(2, false);
    KryptVar a = krypt_tape_leaf(&tape, &x, true);
    KryptVar b = krypt_tape_leaf(&tape, &x, false);
    KryptVar unused = krypt_tape_matmul(&tape, b, b);
    KryptVar loss = krypt_tape_ce_loss(&tape, a, b);
    for (int64_t i = 0; i < tape.len; i++) assert(!tape.nodes[i].grad.data);
    krypt_tape_backward(&tape, loss);
    assert(tape.nodes[loss].grad.data && tape.nodes[a].grad.data);
    assert(!tape.nodes[unused].grad.data && !tape.nodes[b].grad.data);
    krypt_tape_zero_grad(&tape);
    for (int64_t i = 0; i < tape.len; i++) assert(!tape.nodes[i].grad.data);
    krypt_drop_Tape(&tape);
    krypt_drop_Tensor(&x);
    return 0;
}
"#
    );
    let out = compile_c_and_run("ml_grad_buffers", c);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn ml_lazy_gradients_reset_between_reverse_paths() {
    let src = r#"
import std.ml

def main():
    let mut w = Tensor.ones(2, 3)
    let mut t = Tape.new()
    let a = t.param(&w)
    let b = t.input(&w)
    let square = t.mul(a, a)
    let other = t.add(b, b)
    let before = t.grad(a)
    assert(before.rows() == 2 and before.cols() == 3 and before.sum() == 0.0, "initial zero")
    t.sgd_step(&mut w, a, 0.1)
    assert(w.sum() == 6.0, "unused gradient")
    t.backward(square)
    let saved = t.grad(a)
    assert(saved.sum() == 12.0, "shared operand")
    t.backward(other)
    let unused = t.grad(a)
    let input_grad = t.grad(b)
    assert(unused.sum() == 0.0 and input_grad.sum() == 12.0, "changed path")
    t.zero_grad()
    let reset = t.grad(b)
    assert(reset.sum() == 0.0 and saved.sum() == 12.0, "reset preserves copies")
    t.backward(square)
    let again = t.grad(a)
    assert(again.sum() == 12.0, "repeat backward")
"#;
    let out = compile_and_run("ml_lazy", src);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn ml_dense_gradient_matches_central_differences() {
    let src = r#"
import std.ml

def main() -> Result[(), str]:
    let x = Tensor.from_vec(2, 3, [0.3, -0.4, 0.5, 0.7, 0.2, -0.1])?
    let mut w = Tensor.from_vec(3, 2, [0.2, 0.8, -0.3, 0.1, -0.6, 0.4])?
    let y = Tensor.eye(2)
    let mut t = Tape.new()
    let vx = t.input(&x)
    let vw = t.param(&w)
    let vy = t.input(&y)
    let pred = t.tanh(t.matmul(vx, vw))
    let loss = t.mse_loss(pred, vy)
    t.backward(loss)
    let grad = t.grad(vw)
    let h = 0.00001
    for r in 0..w.rows():
        for c in 0..w.cols():
            let original = w.at(r, c)
            w.set(r, c, original + h)
            let plus = x.matmul(&w).tanh()
            w.set(r, c, original - h)
            let minus = x.matmul(&w).tanh()
            w.set(r, c, original)
            let numeric = (std.ml.mse(&plus, &y) - std.ml.mse(&minus, &y)) / (2.0 * h)
            let error = grad.at(r, c) - numeric
            assert(error > -0.0000001 and error < 0.0000001, "gradient mismatch")
    return Ok(())
"#;
    let out = compile_and_run("ml_gradcheck", src);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn cross_entropy_extreme_logits_and_soft_labels() {
    let src = r#"
import std.ml

def main() -> Result[(), str]:
    let x = Tensor.from_vec(2, 2, [1000.0, -1000.0, 0.0, 0.0])?
    let y = Tensor.from_vec(2, 2, [0.0, 1.0, 0.25, 0.75])?
    let mut t = Tape.new()
    let a = t.param(&x)
    let b = t.input(&y)
    let loss = t.cross_entropy_loss(a, b)
    t.backward(loss)
    let v = t.value(loss)
    let g = t.grad(a)
    assert(v.at(0, 0) > 1000.34657 and v.at(0, 0) < 1000.34658, "stable loss")
    assert(g.at(0, 0) == 0.5 and g.at(0, 1) == -0.5, "extreme gradient")
    assert(g.at(1, 0) == 0.125 and g.at(1, 1) == -0.125, "soft gradient")
    return Ok(())
"#;
    let out = compile_and_run("stable_ce", src);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn cross_entropy_rejects_bad_targets() {
    for (cols, values) in [
        (1, "2.0"),
        (1, "-1.0"),
        (1, "0.5"),
        (2, "0.7, 0.6"),
        (2, "-0.1, 1.1"),
    ] {
        let src = format!(
            r#"
import std.ml

def main() -> Result[(), str]:
    let x = Tensor.zeros(1, 2)
    let y = Tensor.from_vec(1, {cols}, [{values}])?
    let mut t = Tape.new()
    let a = t.param(&x)
    let b = t.input(&y)
    let loss = t.cross_entropy_loss(a, b)
    return Ok(())
"#
        );
        let out = compile_and_run("bad_ce", &src);
        assert!(!out.status.success(), "accepted {values}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("target"),
            "{out:?}"
        );
    }
}

#[test]
fn allows_direct_reference_forwarding_and_scoped_slices() {
    check_source(
        r#"
def forward(x: &i64) -> &i64:
    return x

def main():
    let mut xs = [1, 2]
    if true:
        let view: &[i64] = &xs
        println("{}", view.len())
    xs.push(3)
"#,
    )
    .unwrap();
}

#[test]
fn executes_loop_move_reinitialization_and_cleanup() {
    let out = compile_and_run(
        "loop_cleanup",
        r#"
def take(s: String):
    assert(s.len() == 1, "live string")

def main():
    let mut s = String.from("a")
    for i in 0..4:
        let local = String.from("temp")
        take(s)
        if i == 3:
            break
        s = String.from("b")
        continue
    println("ok")
"#,
    );
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "ok");
}

#[test]
fn rejects_invalid_tensor_shapes_metrics_and_adam_steps() {
    for (call, expected) in [
        (
            "let t = Tensor.zeros(4611686018427387904, 4)",
            "invalid Tensor shape",
        ),
        (
            "let t = Tensor.zeros(1, 0)\n    let acc = std.ml.accuracy(&t, &g)",
            "accuracy shape",
        ),
        (
            "std.ml.adam_step(&mut p, &g, &mut m, &mut v, 0.01, 0)",
            "positive step",
        ),
        (
            "let t = Tensor.zeros(1, 2)\n    let acc = std.ml.accuracy(&t, &bad)",
            "target class",
        ),
    ] {
        let src = format!(
            r#"
import std.ml

def main():
    let mut p = Tensor.ones(1, 1)
    let g = Tensor.ones(1, 1)
    let mut m = Tensor.zeros(1, 1)
    let mut v = Tensor.zeros(1, 1)
    let mut bad = Tensor.ones(1, 1)
    bad.set(0, 0, 2.0)
    {call}
"#
        );
        let out = compile_and_run("invalid_ml_inputs", &src);
        assert!(!out.status.success(), "{call}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(expected),
            "{out:?}"
        );
    }
}

#[test]
fn executes_string_self_append() {
    let out = compile_and_run("self_append", include_str!("fixtures/string_append.kr"));
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "append ok");
}

#[test]
fn executes_nested_ownership_cleanup() {
    let src = include_str!("fixtures/ownership_cleanup.kr");
    let out = compile_and_run("nested_ownership", src);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "cleanup ok");
}

#[test]
fn executes_bundled_source_functions_with_local_names_and_borrowed_vectors() {
    let out = compile_and_run(
        "std_source",
        r#"
import std.math
import std.stats
import std.stats

def sum(values: &[f64]) -> f64:
    return 99.0

def main():
    let mut xs: Vec[f64] = Vec.new()
    assert(stats.sum(&xs) == 0.0, "stats.sum(&xs) == 0.0")
    assert(stats.mean(&xs).unwrap_or(-1.0) == -1.0, "stats.mean(&xs).unwrap_or(-1.0) == -1.0")
    assert(stats.variance(&xs).unwrap_or(-1.0) == -1.0, "stats.variance(&xs).unwrap_or(-1.0) == -1.0")
    xs.push(2.0)
    xs.push(4.0)
    assert(sum(&xs) == 99.0, "sum(&xs) == 99.0")
    assert(std.stats.sum(&xs) == 6.0, "std.stats.sum(&xs) == 6.0")
    assert(stats.mean(&xs).unwrap_or(-1.0) == 3.0, "stats.mean(&xs).unwrap_or(-1.0) == 3.0")
    assert(stats.variance(&xs).unwrap_or(-1.0) == 1.0, "stats.variance(&xs).unwrap_or(-1.0) == 1.0")
    xs.push(9.0)
    assert(xs.len() == 3, "xs.len() == 3")
    assert(math.abs(-2.0) == 2.0, "math.abs(-2.0) == 2.0")
    assert(std.math.clamp(3.0, 0.0, 1.0) == 1.0, "std.math.clamp(3.0, 0.0, 1.0) == 1.0")
    assert(math.clamp(-2.0, 0.0, 1.0) == 0.0, "math.clamp(-2.0, 0.0, 1.0) == 0.0")
    assert(math.lerp(2.0, 6.0, 0.25) == 3.0, "math.lerp(2.0, 6.0, 0.25) == 3.0")
"#,
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn std_calls_require_imports_and_checked_arguments() {
    for (import, expr, error) in [
        ("", "std.math.abs(1.0)", "not imported"),
        ("import std.math", "abs(1.0)", "unknown function"),
        ("import std.math", "math.no_such_fn()", "has no function"),
        ("import std.math", "math.abs(true)", "f64"),
        ("import std.stats", "stats.mean()", "expects 1"),
        ("import std.fs", "fs.write_file(\"x\")", "expects 2"),
        ("import std.ml", "ml.load_csv(\"x\", 1)", "bool"),
        ("import std.unknown", "1", "unknown standard library"),
    ] {
        let src = format!("{import}\ndef main():\n    let x = {expr}\n");
        let err = check_source(&src).unwrap_err();
        assert!(err.message.contains(error), "{expr}: {}", err.message);
    }
    let c = compile_to_c("def main():\n    return\n").unwrap();
    assert!(!c.contains("krypt_std_") && !c.contains("KRYPT_RT_V1_VERSION"));
}

#[test]
fn executes_native_fs_env_and_io_adapters() {
    let path = std::env::temp_dir().join(format!("krypt_rt_{}.txt", std::process::id()));
    let name = path.to_string_lossy().replace('\\', "/");
    let src = r#"
import std.fs
import std.env
import std.io

def main() -> Result[(), str]:
    let text = String.from("hello")
    fs.write_file("PATH_HERE", &text)?
    assert(fs.exists("PATH_HERE"), "fs.exists(PATH_HERE)")
    let mut loaded = std.fs.read_to_string("PATH_HERE")?
    loaded.push_str("!")
    assert(loaded.as_str() == "hello!", "loaded.as_str() == hello!")
    assert(text.len() == 5, "text.len() == 5")
    let args = env.args()
    assert(args.len() > 0, "args.len() > 0")
    match env.var("KRYPT_TEST_MISSING_8D4B"):
        case Some(value):
            return Err("unexpected variable")
        case None:
            io.eprint("ok")
    return Ok(())
"#
    .replace("PATH_HERE", &name);
    let out = compile_and_run("native_adapters", &src);
    let _ = std::fs::remove_file(path);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.stderr, b"ok");
}

#[test]
fn native_v1_header_is_standalone_c99() {
    let c = concat!(
        include_str!("../runtime/krypt_rt_v1.h"),
        r#"
#include <assert.h>
int main(void) {
    assert(KRYPT_RT_V1_VERSION == 1);
    FILE* f = fopen("STREAM_PATH", "w+b");
    assert(f);
    for (int i = 0; i < 512; ++i) fputc('x', f);
    fputs("\r\n\nend", f);
    rewind(f);
    char* buf;
    size_t n;
    assert(!krypt_rt_v1_read_line(f, &buf, &n));
    assert(n == 512 && buf[n] == '\0' && buf[511] == 'x');
    krypt_rt_v1_free(buf);
    assert(!krypt_rt_v1_read_line(f, &buf, &n));
    assert(!n && !buf[0]);
    krypt_rt_v1_free(buf);
    assert(!krypt_rt_v1_read_line(f, &buf, &n));
    assert(n == 3 && !strcmp(buf, "end"));
    krypt_rt_v1_free(buf);
    assert(krypt_rt_v1_read_line(f, &buf, &n) && !buf && !n);
    fclose(f);
    assert(krypt_rt_v1_read_file("", &buf, &n) && !buf && !n);
    assert(krypt_rt_v1_write_file("", "a", 1));
    return 0;
}
"#
    );
    let path = std::env::temp_dir().join(format!("krypt_stream_{}.bin", std::process::id()));
    let c = c.replace("STREAM_PATH", &path.to_string_lossy().replace('\\', "/"));
    let out = compile_c_and_run("rt_v1", &c);
    let _ = std::fs::remove_file(path);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
