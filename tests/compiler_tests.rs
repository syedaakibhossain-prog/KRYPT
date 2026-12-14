use kryptc::{check_source, compile_to_c};
use kryptc::project::parse_manifest;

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
        err.message.contains("must be an integer, bool, str, or String"),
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
    let messy = "def add(a:i64,b:i64)->i64:   \r\n  return a+b  # sum  \r\n\r\n\r\ndef main():\r\n  let xs=[1,2,3]\r\n  println(\"a,b=1\",xs[0])\r\n";
    let formatted = kryptc::fmt::format_source(messy).expect("should format valid krypt source");
    assert!(formatted.contains("def add(a: i64, b: i64) -> i64:"));
    assert!(formatted.contains("    return a+b  # sum"));
    assert!(formatted.contains("    let xs = [1, 2, 3]"));
    assert!(formatted.contains("    println(\"a,b=1\", xs[0])"));
    // Idempotent
    let second = kryptc::fmt::format_source(&formatted).expect("formatted output should remain valid");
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
    let (init_resp, exit) = srv.handle_message(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#);
    assert!(!exit);
    assert_eq!(init_resp.len(), 1);
    assert!(init_resp[0].contains("hoverProvider"));

    let valid_doc = r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///test.kr","text":"def main():\n    let count = 42\n    println(\"{}\", count)\n"}}}"#;
    let (diags_ok, _) = srv.handle_message(valid_doc);
    assert_eq!(diags_ok.len(), 1);
    assert!(diags_ok[0].contains("\"diagnostics\":[]"));

    // Hover on `count` (line 1, character 9)
    let hover_req = r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///test.kr"},"position":{"line":1,"character":9}}}"#;
    let (hover_resp, _) = srv.handle_message(hover_req);
    assert_eq!(hover_resp.len(), 1);
    assert!(hover_resp[0].contains("i64"), "unexpected hover: {}", hover_resp[0]);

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
    let err = check_source(src).expect_err("Test C/H: moving non-Copy field out of &User must fail");
    assert!(
        err.message.contains("cannot move non-Copy field 'name' out of struct 'User'"),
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
    let err_var = check_source(src_immut_var).expect_err("mutating field on immutable let binding must fail");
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





