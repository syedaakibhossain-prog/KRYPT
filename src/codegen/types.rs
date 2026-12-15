use std::collections::BTreeSet;

use crate::types::{sanitize_c_ident, EnumInfo, StructInfo, Type};

use super::*;

impl<'a> Codegen<'a> {
    pub(super) fn emit_types(&mut self) {
        // 1. Forward-declare all user structs & enums so Box[T] / Slice[T] / Vec[T] pointers work even for recursive types
        for sname in self.checked.structs.keys() {
            let cs = c_ident(sname);
            self.line(&format!("typedef struct {} {};", cs, cs));
        }
        for ename in self.checked.enums.keys() {
            let ce = c_ident(ename);
            self.line(&format!("typedef struct {} {};", ce, ce));
        }
        if !self.checked.structs.is_empty() || !self.checked.enums.is_empty() {
            self.line("");
        }

        // 1b. Trait object fat pointers & forward-declared vtable structs
        for trait_name in self.checked.dyn_traits.keys() {
            let tsan = sanitize_c_ident(trait_name);
            self.line(&format!("typedef struct VTable_{} VTable_{};", tsan, tsan));
            self.line(&format!(
                "typedef struct {{ void* data; const VTable_{}* vtable; }} kr_Dyn_{};",
                tsan, tsan
            ));
        }
        if !self.checked.dyn_traits.is_empty() {
            self.line("");
        }

        // 2. Box[T] typedefs (pointers)
        for inner in &self.checked.box_types {
            let bname = Type::Box(Box::new(inner.clone())).mangle_c_ident();
            self.line(&format!("typedef {}* {};", c_type(inner), bname));
        }

        // 3. Slice &[T] typedefs (pointer + len)
        for inner in &self.checked.slice_types {
            let sname = Type::Slice(Box::new(inner.clone())).mangle_c_ident();
            self.line("typedef struct {");
            self.indent += 1;
            self.line(&format!("const {}* ptr;", c_type(inner)));
            self.line("int64_t len;");
            self.indent -= 1;
            self.line(&format!("}} {};", sname));
            self.line("");
        }

        // 4. Vec[T] typedefs (pointer + len + cap)
        for inner in &self.checked.vec_types {
            let vname = Type::Vec(Box::new(inner.clone())).mangle_c_ident();
            self.line("typedef struct {");
            self.indent += 1;
            self.line(&format!("{}* data;", c_type(inner)));
            self.line("int64_t len;");
            self.line("int64_t cap;");
            self.indent -= 1;
            self.line(&format!("}} {};", vname));
            self.line("");
        }

        // 4b. HashMap[K, V] forward entry & map typedefs (pointer-backed)
        for (k, v) in &self.checked.hashmap_types {
            let hname = Type::HashMap(Box::new(k.clone()), Box::new(v.clone())).mangle_c_ident();
            self.line(&format!("typedef struct Entry_{} Entry_{};", hname, hname));
            self.line("typedef struct {");
            self.indent += 1;
            self.line(&format!("Entry_{}* entries;", hname));
            self.line("int64_t len;");
            self.line("int64_t cap;");
            self.line("int64_t used;");
            self.indent -= 1;
            self.line(&format!("}} {};", hname));
            self.line("");
        }

        // 5. Option/Result types that do not embed incomplete user value structs/enums directly
        let mut emitted_generics = BTreeSet::new();
        for inner in &self.checked.option_types {
            if !uses_incomplete_value_type(inner) {
                self.emit_option_typedef(inner);
                emitted_generics.insert(Type::Option(Box::new(inner.clone())));
            }
        }
        for (ok, err) in &self.checked.result_types {
            if !uses_incomplete_value_type(ok) && !uses_incomplete_value_type(err) {
                self.emit_result_typedef(ok, err);
                emitted_generics.insert(Type::Result(Box::new(ok.clone()), Box::new(err.clone())));
            }
        }

        // 6. Emit user struct & enum definitions in topological dependency order
        let mut user_emitted = BTreeSet::new();
        let mut remaining_structs: Vec<&StructInfo> = self.checked.structs.values().collect();
        let mut remaining_enums: Vec<&EnumInfo> = self.checked.enums.values().collect();

        while !remaining_structs.is_empty() || !remaining_enums.is_empty() {
            let mut progressed = false;
            let mut next_structs = Vec::new();
            for s in remaining_structs {
                if s.fields
                    .iter()
                    .all(|(_, ty)| type_deps_ready(ty, &user_emitted, &emitted_generics))
                {
                    self.emit_struct_typedef(s);
                    user_emitted.insert(s.name.clone());
                    progressed = true;
                } else {
                    next_structs.push(s);
                }
            }
            remaining_structs = next_structs;

            let mut next_enums = Vec::new();
            for e in remaining_enums {
                if e.variants.iter().all(|v| {
                    v.fields
                        .iter()
                        .all(|ty| type_deps_ready(ty, &user_emitted, &emitted_generics))
                }) {
                    self.emit_enum_typedef(e);
                    user_emitted.insert(e.name.clone());
                    progressed = true;
                } else {
                    next_enums.push(e);
                }
            }
            remaining_enums = next_enums;

            if !progressed {
                for s in remaining_structs {
                    self.emit_struct_typedef(s);
                }
                for e in remaining_enums {
                    self.emit_enum_typedef(e);
                }
                break;
            }
        }

        // 7. Remaining Option/Result typedefs
        for inner in &self.checked.option_types {
            let opt = Type::Option(Box::new(inner.clone()));
            if !emitted_generics.contains(&opt) {
                self.emit_option_typedef(inner);
            }
        }
        for (ok, err) in &self.checked.result_types {
            let res = Type::Result(Box::new(ok.clone()), Box::new(err.clone()));
            if !emitted_generics.contains(&res) {
                self.emit_result_typedef(ok, err);
            }
        }
        for (k, v) in &self.checked.hashmap_types {
            let hname = Type::HashMap(Box::new(k.clone()), Box::new(v.clone())).mangle_c_ident();
            self.line(&format!("struct Entry_{} {{", hname));
            self.indent += 1;
            self.line(&format!("{} key;", c_type(k)));
            self.line(&format!("{} val;", c_type(v)));
            self.line("uint8_t state;");
            self.indent -= 1;
            self.line("};");
            self.line("");
        }
        for fty in &self.checked.fn_types {
            if let Type::Fn { params, ret } = fty {
                let fname = fty.mangle_c_ident();
                let mut sig_params = String::from("void*");
                for p in params {
                    sig_params.push_str(", ");
                    sig_params.push_str(&c_type(p));
                }
                self.line("typedef struct {");
                self.indent += 1;
                self.line(&format!("{} (*call)({});", c_type(ret), sig_params));
                self.line("void* env;");
                self.indent -= 1;
                self.line(&format!("}} {};", fname));
                self.line("");
            }
        }

        for (trait_name, methods) in &self.checked.dyn_traits {
            let tsan = sanitize_c_ident(trait_name);
            self.line(&format!("struct VTable_{} {{", tsan));
            self.indent += 1;
            if methods.is_empty() {
                self.line("int _dummy;");
            } else {
                for m in methods {
                    let mut pstrs = vec!["void*".to_string()];
                    for p in &m.params {
                        pstrs.push(c_type(p));
                    }
                    self.line(&format!(
                        "{} (*{})({});",
                        c_type(&m.return_type),
                        c_ident(&m.name),
                        pstrs.join(", ")
                    ));
                }
            }
            self.indent -= 1;
            self.line("};");
            self.line("");
        }

        // 8a. Forward-declare all drop helpers so mutually recursive types (e.g. enum -> Box[enum]) compile cleanly
        for inner in &self.checked.box_types {
            let ty = Type::Box(Box::new(inner.clone()));
            let bname = ty.mangle_c_ident();
            self.line(&format!("static void krypt_drop_{}({}* bp);", bname, bname));
        }
        for inner in &self.checked.vec_types {
            let vname = Type::Vec(Box::new(inner.clone())).mangle_c_ident();
            self.line(&format!("static void krypt_drop_{}({}* v);", vname, vname));
        }
        for (k, v) in &self.checked.hashmap_types {
            let hname = Type::HashMap(Box::new(k.clone()), Box::new(v.clone())).mangle_c_ident();
            self.line(&format!("static void krypt_drop_{}({}* m);", hname, hname));
        }
        for inner in &self.checked.option_types {
            if inner.needs_drop(&self.checked.structs, &self.checked.enums) {
                let name = Type::Option(Box::new(inner.clone())).mangle_c_ident();
                self.line(&format!("static void krypt_drop_{}({}* v);", name, name));
            }
        }
        for (ok, err) in &self.checked.result_types {
            if ok.needs_drop(&self.checked.structs, &self.checked.enums)
                || err.needs_drop(&self.checked.structs, &self.checked.enums)
            {
                let name =
                    Type::Result(Box::new(ok.clone()), Box::new(err.clone())).mangle_c_ident();
                self.line(&format!("static void krypt_drop_{}({}* v);", name, name));
            }
        }
        for s in self.checked.structs.values() {
            let sty = Type::Struct(s.name.clone());
            if sty.needs_drop(&self.checked.structs, &self.checked.enums) {
                let cname = c_ident(&s.name);
                let mname = sty.mangle_c_ident();
                self.line(&format!("static void krypt_drop_{}({}* v);", mname, cname));
            }
        }
        for e in self.checked.enums.values() {
            let ety = Type::Enum(e.name.clone());
            if ety.needs_drop(&self.checked.structs, &self.checked.enums) {
                let cname = c_ident(&e.name);
                let mname = ety.mangle_c_ident();
                self.line(&format!("static void krypt_drop_{}({}* v);", mname, cname));
            }
        }

        // 8b. Emit all drop & collection helper functions (all structs are now complete!)
        for inner in &self.checked.box_types {
            self.emit_box_helpers(inner);
        }
        for inner in &self.checked.vec_types {
            self.emit_vec_helpers(inner);
        }
        for (k, v) in &self.checked.hashmap_types {
            self.emit_hashmap_helpers(k, v);
        }
        for inner in &self.checked.slice_types {
            self.emit_slice_helpers(inner);
        }
        for inner in &self.checked.option_types {
            self.emit_option_drop(inner);
        }
        for (ok, err) in &self.checked.result_types {
            self.emit_result_drop(ok, err);
        }
        for s in self.checked.structs.values() {
            self.emit_struct_drop(s);
        }
        for e in self.checked.enums.values() {
            self.emit_enum_drop(e);
        }
        self.emit_std_helpers();
    }


    pub(super) fn emit_struct_typedef(&mut self, info: &StructInfo) {
        self.line(&format!("struct {} {{", c_ident(&info.name)));
        self.indent += 1;
        for (fname, fty) in &info.fields {
            self.line(&format!("{} {};", c_type(fty), c_ident(fname)));
        }
        self.indent -= 1;
        self.line("};");
        self.line("");
    }

    pub(super) fn emit_struct_drop(&mut self, info: &StructInfo) {
        if Type::Struct(info.name.clone()).needs_drop(&self.checked.structs, &self.checked.enums) {
            let cname = c_ident(&info.name);
            let mname = Type::Struct(info.name.clone()).mangle_c_ident();
            self.line(&format!(
                "static void krypt_drop_{}({}* v) {{",
                mname, cname
            ));
            self.indent += 1;
            for (fname, fty) in &info.fields {
                if fty.needs_drop(&self.checked.structs, &self.checked.enums) {
                    let drop_call = self.drop_expr_for_type(fty, &format!("&v->{}", c_ident(fname)));
                    self.line(&format!("{};", drop_call));
                }
            }
            self.indent -= 1;
            self.line("}");
            self.line("");
        }
    }

    pub(super) fn emit_enum_typedef(&mut self, info: &EnumInfo) {
        let cname = c_ident(&info.name);
        let mut tag_line = String::from("typedef enum { ");
        for (idx, v) in info.variants.iter().enumerate() {
            if idx > 0 {
                tag_line.push_str(", ");
            }
            let _ = write!(tag_line, "{}_Tag_{}", cname, v.name);
        }
        let _ = write!(tag_line, " }} {}_Tag;", cname);
        self.line(&tag_line);

        let has_payload = info.variants.iter().any(|v| !v.fields.is_empty());
        self.line(&format!("struct {} {{", cname));
        self.indent += 1;
        self.line(&format!("{}_Tag tag;", cname));
        if has_payload {
            self.line("union {");
            self.indent += 1;
            for v in &info.variants {
                if !v.fields.is_empty() {
                    let mut fields_str = String::new();
                    for (i, ft) in v.fields.iter().enumerate() {
                        let _ = write!(fields_str, "{} f{}; ", c_type(ft), i);
                    }
                    self.line(&format!("struct {{ {}}} {};", fields_str, c_ident(&v.name)));
                }
            }
            self.indent -= 1;
            self.line("} data;");
        }
        self.indent -= 1;
        self.line("};");
        self.line("");
    }

    pub(super) fn emit_enum_drop(&mut self, info: &EnumInfo) {
        if Type::Enum(info.name.clone()).needs_drop(&self.checked.structs, &self.checked.enums) {
            let cname = c_ident(&info.name);
            let mname = Type::Enum(info.name.clone()).mangle_c_ident();
            self.line(&format!(
                "static void krypt_drop_{}({}* v) {{",
                mname, cname
            ));
            self.indent += 1;
            self.line("switch (v->tag) {");
            self.indent += 1;
            for v in &info.variants {
                if v.fields
                    .iter()
                    .any(|f| f.needs_drop(&self.checked.structs, &self.checked.enums))
                {
                    self.line(&format!("case {}_Tag_{}:", cname, v.name));
                    self.indent += 1;
                    for (i, ft) in v.fields.iter().enumerate() {
                        if ft.needs_drop(&self.checked.structs, &self.checked.enums) {
                            let drop_call = self.drop_expr_for_type(
                                ft,
                                &format!("&v->data.{}.f{}", c_ident(&v.name), i),
                            );
                            self.line(&format!("{};", drop_call));
                        }
                    }
                    self.line("break;");
                    self.indent -= 1;
                }
            }
            self.line("default: break;");
            self.indent -= 1;
            self.line("}");
            self.indent -= 1;
            self.line("}");
            self.line("");
        }
    }

    pub(super) fn emit_option_typedef(&mut self, inner: &Type) {
        let name = Type::Option(Box::new(inner.clone())).mangle_c_ident();
        self.line("typedef struct {");
        self.indent += 1;
        self.line("bool is_some;");
        if *inner != Type::Unit {
            self.line(&format!("{} value;", c_type(inner)));
        }
        self.indent -= 1;
        self.line(&format!("}} {};", name));
        self.line("");
    }

    pub(super) fn emit_option_drop(&mut self, inner: &Type) {
        let name = Type::Option(Box::new(inner.clone())).mangle_c_ident();
        if inner.needs_drop(&self.checked.structs, &self.checked.enums) {
            self.line(&format!("static void krypt_drop_{}({}* v) {{", name, name));
            self.indent += 1;
            self.line("if (v->is_some) {");
            self.indent += 1;
            let drop_call = self.drop_expr_for_type(inner, "&v->value");
            self.line(&format!("{};", drop_call));
            self.line("v->is_some = false;");
            self.indent -= 1;
            self.line("}");
            self.indent -= 1;
            self.line("}");
            self.line("");
        }
    }

    pub(super) fn emit_result_typedef(&mut self, ok: &Type, err: &Type) {
        let name = Type::Result(Box::new(ok.clone()), Box::new(err.clone())).mangle_c_ident();
        self.line("typedef struct {");
        self.indent += 1;
        self.line("bool is_ok;");
        if *ok != Type::Unit || *err != Type::Unit {
            self.line("union {");
            self.indent += 1;
            if *ok != Type::Unit {
                self.line(&format!("{} ok;", c_type(ok)));
            }
            if *err != Type::Unit {
                self.line(&format!("{} err;", c_type(err)));
            }
            self.indent -= 1;
            self.line("} data;");
        }
        self.indent -= 1;
        self.line(&format!("}} {};", name));
        self.line("");
    }

    pub(super) fn emit_result_drop(&mut self, ok: &Type, err: &Type) {
        let name = Type::Result(Box::new(ok.clone()), Box::new(err.clone())).mangle_c_ident();
        if ok.needs_drop(&self.checked.structs, &self.checked.enums)
            || err.needs_drop(&self.checked.structs, &self.checked.enums)
        {
            self.line(&format!("static void krypt_drop_{}({}* v) {{", name, name));
            self.indent += 1;
            if ok.needs_drop(&self.checked.structs, &self.checked.enums) {
                self.line("if (v->is_ok) {");
                self.indent += 1;
                let d = self.drop_expr_for_type(ok, "&v->data.ok");
                self.line(&format!("{};", d));
                self.indent -= 1;
                self.line("}");
            }
            if err.needs_drop(&self.checked.structs, &self.checked.enums) {
                self.line("if (!v->is_ok) {");
                self.indent += 1;
                let d = self.drop_expr_for_type(err, "&v->data.err");
                self.line(&format!("{};", d));
                self.indent -= 1;
                self.line("}");
            }
            self.indent -= 1;
            self.line("}");
            self.line("");
        }
    }

    pub(super) fn emit_box_helpers(&mut self, inner: &Type) {
        let bname = Type::Box(Box::new(inner.clone())).mangle_c_ident();
        let ct = c_type(inner);
        self.line(&format!("static {} krypt_new_{}({} val) {{", bname, bname, ct));
        self.indent += 1;
        self.line(&format!("{} p = ({})malloc(sizeof({}));", bname, bname, ct));
        self.line("*p = val;");
        self.line("return p;");
        self.indent -= 1;
        self.line("}");
        self.line("");

        self.line(&format!("static {} krypt_into_{}({}* bp) {{", ct, bname, bname));
        self.indent += 1;
        self.line(&format!("{} val = **bp;", ct));
        self.line("free(*bp);");
        self.line("*bp = NULL;");
        self.line("return val;");
        self.indent -= 1;
        self.line("}");
        self.line("");

        self.line(&format!("static void krypt_drop_{}({}* bp) {{", bname, bname));
        self.indent += 1;
        self.line("if (bp && *bp) {");
        self.indent += 1;
        if inner.needs_drop(&self.checked.structs, &self.checked.enums) {
            let d = self.drop_expr_for_type(inner, "*bp");
            self.line(&format!("{};", d));
        }
        self.line("free(*bp);");
        self.line("*bp = NULL;");
        self.indent -= 1;
        self.line("}");
        self.indent -= 1;
        self.line("}");
        self.line("");
    }

    pub(super) fn emit_vec_helpers(&mut self, inner: &Type) {
        let vname = Type::Vec(Box::new(inner.clone())).mangle_c_ident();
        let ct = c_type(inner);

        // new
        self.line(&format!("static {} krypt_new_{}(void) {{", vname, vname));
        self.indent += 1;
        self.line(&format!("{} v = {{ NULL, 0, 0 }};", vname));
        self.line("return v;");
        self.indent -= 1;
        self.line("}");
        self.line("");

        // push
        self.line(&format!("static void krypt_push_{}({}* v, {} val) {{", vname, vname, ct));
        self.indent += 1;
        self.line("if (v->len >= v->cap) {");
        self.indent += 1;
        self.line("int64_t new_cap = v->cap == 0 ? 4 : v->cap * 2;");
        self.line(&format!(
            "v->data = ({}*)realloc(v->data, (size_t)new_cap * sizeof({}));",
            ct, ct
        ));
        self.line("v->cap = new_cap;");
        self.indent -= 1;
        self.line("}");
        self.line("v->data[v->len++] = val;");
        self.indent -= 1;
        self.line("}");
        self.line("");

        // Option-returning helpers (pop, get) if Option[inner] exists
        if self.checked.option_types.contains(inner) {
            let opt_name = Type::Option(Box::new(inner.clone())).mangle_c_ident();
            self.line(&format!("static {} krypt_pop_{}({}* v) {{", opt_name, vname, vname));
            self.indent += 1;
            self.line(&format!("{} out;", opt_name));
            self.line("if (v->len == 0) { out.is_some = false; return out; }");
            self.line("out.is_some = true;");
            if *inner != Type::Unit {
                self.line("out.value = v->data[--v->len];");
            } else {
                self.line("--v->len;");
            }
            self.line("return out;");
            self.indent -= 1;
            self.line("}");
            self.line("");

            self.line(&format!(
                "static {} krypt_get_{}(const {}* v, int64_t idx) {{",
                opt_name, vname, vname
            ));
            self.indent += 1;
            self.line(&format!("{} out;", opt_name));
            self.line("if (idx < 0 || idx >= v->len) { out.is_some = false; return out; }");
            self.line("out.is_some = true;");
            if *inner != Type::Unit {
                self.line("out.value = v->data[idx];");
            }
            self.line("return out;");
            self.indent -= 1;
            self.line("}");
            self.line("");
        }

        // Slice helper if Slice[inner] exists
        if self.checked.slice_types.contains(inner) {
            let sl_name = Type::Slice(Box::new(inner.clone())).mangle_c_ident();
            self.line(&format!(
                "static {} krypt_slice_{}(const {}* v) {{",
                sl_name, vname, vname
            ));
            self.indent += 1;
            self.line(&format!("{} s = {{ v->data, v->len }};", sl_name));
            self.line("return s;");
            self.indent -= 1;
            self.line("}");
            self.line("");
        }

        // Bounds-checked borrow helper `.at(idx) -> &T`
        self.line(&format!(
            "static const {}* krypt_at_{}(const {}* v, int64_t idx) {{",
            ct, vname, vname
        ));
        self.indent += 1;
        self.line("krypt_bounds_check(idx, v->len);");
        self.line("return &v->data[idx];");
        self.indent -= 1;
        self.line("}");
        self.line("");

        // clone
        self.line(&format!("static {} krypt_clone_{}(const {}* v) {{", vname, vname, vname));
        self.indent += 1;
        self.line(&format!("{} out = krypt_new_{}();", vname, vname));
        self.line("for (int64_t i = 0; i < v->len; i++) {");
        self.indent += 1;
        if *inner == Type::OwnedString {
            self.line(&format!("krypt_push_{}(&out, krypt_string_clone(&v->data[i]));", vname));
        } else {
            self.line(&format!("krypt_push_{}(&out, v->data[i]);", vname));
        }
        self.indent -= 1;
        self.line("}");
        self.line("return out;");
        self.indent -= 1;
        self.line("}");
        self.line("");

        // drop
        self.line(&format!("static void krypt_drop_{}({}* v) {{", vname, vname));
        self.indent += 1;
        self.line("if (v && v->data) {");
        self.indent += 1;
        if inner.needs_drop(&self.checked.structs, &self.checked.enums) {
            self.line("for (int64_t i = 0; i < v->len; i++) {");
            self.indent += 1;
            let d = self.drop_expr_for_type(inner, "&v->data[i]");
            self.line(&format!("{};", d));
            self.indent -= 1;
            self.line("}");
        }
        self.line("free(v->data);");
        self.line("v->data = NULL;");
        self.line("v->len = 0;");
        self.line("v->cap = 0;");
        self.indent -= 1;
        self.line("}");
        self.indent -= 1;
        self.line("}");
        self.line("");

        if *inner == Type::OwnedString {
            self.line(&format!(
                "static {} krypt_str_split(const char* s, const char* delim) {{",
                vname
            ));
            self.indent += 1;
            self.line(&format!("{} out = krypt_new_{}();", vname, vname));
            self.line("size_t dlen = strlen(delim);");
            self.line("if (dlen == 0) {");
            self.indent += 1;
            self.line(&format!("krypt_push_{}(&out, krypt_string_from(s));", vname));
            self.line("return out;");
            self.indent -= 1;
            self.line("}");
            self.line("const char* cur = s;");
            self.line("const char* found;");
            self.line("while ((found = strstr(cur, delim)) != NULL) {");
            self.indent += 1;
            self.line(&format!(
                "krypt_push_{}(&out, krypt_string_from_len(cur, (size_t)(found - cur)));",
                vname
            ));
            self.line("cur = found + dlen;");
            self.indent -= 1;
            self.line("}");
            self.line(&format!("krypt_push_{}(&out, krypt_string_from(cur));", vname));
            self.line("return out;");
            self.indent -= 1;
            self.line("}");
            self.line("");
        }
    }

    pub(super) fn emit_hashmap_helpers(&mut self, k: &Type, v: &Type) {
        let hname = Type::HashMap(Box::new(k.clone()), Box::new(v.clone())).mangle_c_ident();
        let kc = c_type(k);
        let vc = c_type(v);
        let lookup_kc = if *k == Type::OwnedString {
            "const char*".to_string()
        } else {
            kc.clone()
        };

        let hash_lookup_expr = |var: &str| -> String {
            match k {
                Type::Str | Type::OwnedString => format!("krypt_hash_str({})", var),
                _ => format!("krypt_hash_u64((uint64_t)({}))", var),
            }
        };
        let hash_stored_expr = |var: &str| -> String {
            match k {
                Type::Str => format!("krypt_hash_str({})", var),
                Type::OwnedString => format!("krypt_hash_str(({}).data ? ({}).data : \"\")", var, var),
                _ => format!("krypt_hash_u64((uint64_t)({}))", var),
            }
        };
        let eq_lookup_expr = |a: &str, b: &str| -> String {
            match k {
                Type::Str => format!("strcmp({}, {}) == 0", a, b),
                Type::OwnedString => format!("strcmp(({}).data ? ({}).data : \"\", {}) == 0", a, a, b),
                _ => format!("({}) == ({})", a, b),
            }
        };
        let key_as_lookup = |var: &str| -> String {
            if *k == Type::OwnedString {
                format!("(({}).data ? ({}).data : \"\")", var, var)
            } else {
                var.to_string()
            }
        };

        // new
        self.line(&format!("static {} krypt_new_{}(void) {{", hname, hname));
        self.indent += 1;
        self.line(&format!("{} m = {{ NULL, 0, 0, 0 }};", hname));
        self.line("return m;");
        self.indent -= 1;
        self.line("}");
        self.line("");

        // rehash
        self.line(&format!(
            "static void krypt_rehash_{}({}* m, int64_t new_cap) {{",
            hname, hname
        ));
        self.indent += 1;
        self.line(&format!(
            "Entry_{}* next = (Entry_{}*)calloc((size_t)new_cap, sizeof(Entry_{}));",
            hname, hname, hname
        ));
        self.line("for (int64_t i = 0; i < m->cap; i++) {");
        self.indent += 1;
        self.line("if (m->entries[i].state == 1) {");
        self.indent += 1;
        self.line(&format!(
            "uint64_t h = {};",
            hash_stored_expr("m->entries[i].key")
        ));
        self.line("int64_t idx = (int64_t)(h % (uint64_t)new_cap);");
        self.line("while (next[idx].state == 1) idx = (idx + 1) % new_cap;");
        self.line("next[idx] = m->entries[i];");
        self.indent -= 1;
        self.line("}");
        self.indent -= 1;
        self.line("}");
        self.line("free(m->entries);");
        self.line("m->entries = next;");
        self.line("m->cap = new_cap;");
        self.line("m->used = m->len;");
        self.indent -= 1;
        self.line("}");
        self.line("");

        // find
        self.line(&format!(
            "static int64_t krypt_find_{}(const {}* m, {} key) {{",
            hname, hname, lookup_kc
        ));
        self.indent += 1;
        self.line("if (m->len == 0 || m->cap == 0) return -1;");
        self.line(&format!("uint64_t h = {};", hash_lookup_expr("key")));
        self.line("int64_t idx = (int64_t)(h % (uint64_t)m->cap);");
        self.line("for (int64_t step = 0; step < m->cap; step++) {");
        self.indent += 1;
        self.line("int64_t cur = (idx + step) % m->cap;");
        self.line("uint8_t st = m->entries[cur].state;");
        self.line("if (st == 0) return -1;");
        self.line(&format!(
            "if (st == 1 && {}) return cur;",
            eq_lookup_expr("m->entries[cur].key", "key")
        ));
        self.indent -= 1;
        self.line("}");
        self.line("return -1;");
        self.indent -= 1;
        self.line("}");
        self.line("");

        // insert
        self.line(&format!(
            "static void krypt_insert_{}({}* m, {} key, {} val) {{",
            hname, hname, kc, vc
        ));
        self.indent += 1;
        self.line(&format!(
            "if ((m->used + 1) * 2 >= m->cap) krypt_rehash_{}(m, m->cap == 0 ? 8 : m->cap * 2);",
            hname
        ));
        self.line(&format!("uint64_t h = {};", hash_stored_expr("key")));
        self.line("int64_t idx = (int64_t)(h % (uint64_t)m->cap);");
        self.line("int64_t tomb = -1;");
        self.line("for (int64_t step = 0; step < m->cap; step++) {");
        self.indent += 1;
        self.line("int64_t cur = (idx + step) % m->cap;");
        self.line("uint8_t st = m->entries[cur].state;");
        self.line("if (st == 0) {");
        self.indent += 1;
        self.line("int64_t dst = tomb >= 0 ? tomb : cur;");
        self.line("if (tomb < 0) m->used++;");
        self.line("m->entries[dst].key = key;");
        self.line("m->entries[dst].val = val;");
        self.line("m->entries[dst].state = 1;");
        self.line("m->len++;");
        self.line("return;");
        self.indent -= 1;
        self.line("}");
        self.line("if (st == 2 && tomb < 0) tomb = cur;");
        self.line(&format!(
            "if (st == 1 && {}) {{",
            eq_lookup_expr("m->entries[cur].key", &key_as_lookup("key"))
        ));
        self.indent += 1;
        if v.needs_drop(&self.checked.structs, &self.checked.enums) {
            let dv = self.drop_expr_for_type(v, "&m->entries[cur].val");
            self.line(&format!("{};", dv));
        }
        if k.needs_drop(&self.checked.structs, &self.checked.enums) {
            let dk = self.drop_expr_for_type(k, "&key");
            self.line(&format!("{};", dk));
        }
        self.line("m->entries[cur].val = val;");
        self.line("return;");
        self.indent -= 1;
        self.line("}");
        self.indent -= 1;
        self.line("}");
        self.indent -= 1;
        self.line("}");
        self.line("");

        // contains_key
        self.line(&format!(
            "static bool krypt_contains_{}(const {}* m, {} key) {{",
            hname, hname, lookup_kc
        ));
        self.indent += 1;
        self.line(&format!("return krypt_find_{}(m, key) >= 0;", hname));
        self.indent -= 1;
        self.line("}");
        self.line("");

        // get / remove if Option[V] exists
        if self.checked.option_types.contains(v) {
            let opt_name = Type::Option(Box::new(v.clone())).mangle_c_ident();
            self.line(&format!(
                "static {} krypt_map_get_{}(const {}* m, {} key) {{",
                opt_name, hname, hname, lookup_kc
            ));
            self.indent += 1;
            self.line(&format!("{} out;", opt_name));
            self.line(&format!("int64_t idx = krypt_find_{}(m, key);", hname));
            self.line("if (idx < 0) { out.is_some = false; return out; }");
            self.line("out.is_some = true;");
            if *v != Type::Unit {
                self.line("out.value = m->entries[idx].val;");
            }
            self.line("return out;");
            self.indent -= 1;
            self.line("}");
            self.line("");

            self.line(&format!(
                "static {} krypt_map_remove_{}({}* m, {} key) {{",
                opt_name, hname, hname, lookup_kc
            ));
            self.indent += 1;
            self.line(&format!("{} out;", opt_name));
            self.line(&format!("int64_t idx = krypt_find_{}(m, key);", hname));
            self.line("if (idx < 0) { out.is_some = false; return out; }");
            self.line("out.is_some = true;");
            if *v != Type::Unit {
                self.line("out.value = m->entries[idx].val;");
            }
            if k.needs_drop(&self.checked.structs, &self.checked.enums) {
                let dk = self.drop_expr_for_type(k, "&m->entries[idx].key");
                self.line(&format!("{};", dk));
            }
            self.line("m->entries[idx].state = 2;");
            self.line("m->len--;");
            self.line("return out;");
            self.indent -= 1;
            self.line("}");
            self.line("");
        }

        // drop
        self.line(&format!("static void krypt_drop_{}({}* m) {{", hname, hname));
        self.indent += 1;
        self.line("if (m && m->entries) {");
        self.indent += 1;
        if k.needs_drop(&self.checked.structs, &self.checked.enums)
            || v.needs_drop(&self.checked.structs, &self.checked.enums)
        {
            self.line("for (int64_t i = 0; i < m->cap; i++) {");
            self.indent += 1;
            self.line("if (m->entries[i].state == 1) {");
            self.indent += 1;
            if k.needs_drop(&self.checked.structs, &self.checked.enums) {
                let dk = self.drop_expr_for_type(k, "&m->entries[i].key");
                self.line(&format!("{};", dk));
            }
            if v.needs_drop(&self.checked.structs, &self.checked.enums) {
                let dv = self.drop_expr_for_type(v, "&m->entries[i].val");
                self.line(&format!("{};", dv));
            }
            self.indent -= 1;
            self.line("}");
            self.indent -= 1;
            self.line("}");
        }
        self.line("free(m->entries);");
        self.line("m->entries = NULL;");
        self.line("m->len = 0;");
        self.line("m->cap = 0;");
        self.line("m->used = 0;");
        self.indent -= 1;
        self.line("}");
        self.indent -= 1;
        self.line("}");
        self.line("");
    }

    pub(super) fn emit_slice_helpers(&mut self, inner: &Type) {
        let sl_name = Type::Slice(Box::new(inner.clone())).mangle_c_ident();
        let ct = c_type(inner);
        self.line(&format!(
            "static const {}* krypt_at_{}({} s, int64_t idx) {{",
            ct, sl_name, sl_name
        ));
        self.indent += 1;
        self.line("krypt_bounds_check(idx, s.len);");
        self.line("return &s.ptr[idx];");
        self.indent -= 1;
        self.line("}");
        self.line("");

        if self.checked.option_types.contains(inner) {
            let opt_name = Type::Option(Box::new(inner.clone())).mangle_c_ident();
            self.line(&format!(
                "static {} krypt_get_{}({} s, int64_t idx) {{",
                opt_name, sl_name, sl_name
            ));
            self.indent += 1;
            self.line(&format!("{} out;", opt_name));
            self.line("if (idx < 0 || idx >= s.len) { out.is_some = false; return out; }");
            self.line("out.is_some = true;");
            if *inner != Type::Unit {
                self.line("out.value = s.ptr[idx];");
            }
            self.line("return out;");
            self.indent -= 1;
            self.line("}");
            self.line("");
        }
    }

    pub(super) fn drop_expr_for_type(&self, ty: &Type, ptr_expr: &str) -> String {
        match ty {
            Type::OwnedString => format!("krypt_string_drop({})", ptr_expr),
            Type::Vec(_)
            | Type::Box(_)
            | Type::HashMap(_, _)
            | Type::Struct(_)
            | Type::Enum(_)
            | Type::Option(_)
            | Type::Result(_, _) => {
                format!("krypt_drop_{}({})", ty.mangle_c_ident(), ptr_expr)
            }
            _ => String::new(),
        }
    }

}
