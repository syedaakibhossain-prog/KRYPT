use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct KryptManifest {
    pub name: String,
    pub version: String,
    pub entry: String,
    pub libs: Vec<String>,
    pub dependencies: BTreeMap<String, String>,
    pub cc_flags: Vec<String>,
}

impl Default for KryptManifest {
    fn default() -> Self {
        Self {
            name: "krypt_app".to_string(),
            version: "0.1.0".to_string(),
            entry: "src/main.kr".to_string(),
            libs: Vec::new(),
            dependencies: BTreeMap::new(),
            cc_flags: Vec::new(),
        }
    }
}

pub fn find_manifest(start_dir: &Path) -> Result<Option<(PathBuf, KryptManifest)>, String> {
    for dir in start_dir.ancestors() {
        let file = dir.join("krypt.toml");
        if file
            .try_exists()
            .map_err(|e| format!("{}: {e}", file.display()))?
        {
            return read_manifest(dir).map(|m| Some((dir.to_path_buf(), m)));
        }
    }
    Ok(None)
}

fn read_manifest(dir: &Path) -> Result<KryptManifest, String> {
    let path = dir.join("krypt.toml");
    fs::read_to_string(&path)
        .map_err(|e| e.to_string())
        .and_then(|text| parse_manifest(&text))
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn validate_name(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.starts_with('-')
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
    {
        return Err("package name must contain only ASCII letters, digits, '_' or '-'".into());
    }
    Ok(())
}

// The manifest dialect has single-line literal strings, including Windows paths.
fn quoted(text: &str) -> Result<(&str, &str), String> {
    let text = text.trim_start();
    let quote = text
        .chars()
        .next()
        .filter(|c| matches!(c, '"' | '\''))
        .ok_or("expected a quoted string")?;
    let (value, rest) = text[1..].split_once(quote).ok_or("unterminated string")?;
    if value.is_empty() || value.chars().any(char::is_control) {
        return Err("expected a nonempty string without control characters".into());
    }
    Ok((value, rest.trim_start()))
}

fn end(rest: &str) -> Result<(), String> {
    if rest.is_empty() || rest.starts_with('#') {
        Ok(())
    } else {
        Err("unexpected trailing text".into())
    }
}

fn array(text: &str) -> Result<Vec<String>, String> {
    let mut rest = text
        .strip_prefix('[')
        .ok_or("expected a string array")?
        .trim_start();
    let mut result = Vec::new();
    loop {
        if let Some(tail) = rest.strip_prefix(']') {
            end(tail.trim_start())?;
            return Ok(result);
        }
        let (value, tail) = quoted(rest)?;
        result.push(value.to_string());
        rest = if tail.starts_with(']') {
            tail
        } else {
            tail.strip_prefix(',')
                .ok_or("expected ',' or ']'")?
                .trim_start()
        };
    }
}

pub fn parse_manifest(content: &str) -> Result<KryptManifest, String> {
    let mut m = KryptManifest::default();
    let mut section = "";
    let mut seen = BTreeSet::new();
    for (i, raw) in content.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parse = || -> Result<(), String> {
            if line.starts_with('[') {
                let header = line.split('#').next().unwrap().trim();
                section = match header {
                    "[package]" => "package",
                    "[build]" => "build",
                    "[dependencies]" => "dependencies",
                    _ => return Err(format!("unknown section '{header}'")),
                };
                if !seen.insert((section, "")) {
                    return Err(format!("duplicate section {header}"));
                }
                return Ok(());
            }
            let (key, value) = line.split_once('=').ok_or("expected key = value")?;
            let (key, value) = (key.trim(), value.trim());
            if !seen.insert((section, key)) {
                return Err(format!("duplicate key '{key}'"));
            }
            let literal = || -> Result<String, String> {
                let (val, tail) = quoted(value)?;
                end(tail)?;
                Ok(val.to_string())
            };
            match (section, key) {
                ("package", "name") => {
                    m.name = literal()?;
                    validate_name(&m.name)?;
                }
                ("package", "version") => {
                    m.version = literal()?;
                    let parts: Vec<_> = m.version.split('.').collect();
                    if parts.len() != 3
                        || parts
                            .iter()
                            .any(|x| x.is_empty() || !x.bytes().all(|c| c.is_ascii_digit()))
                    {
                        return Err("version must be three numeric components, e.g. 1.2.0".into());
                    }
                }
                ("package", "entry") => {
                    m.entry = literal()?;
                    let entry = Path::new(&m.entry);
                    if entry.extension().and_then(|v| v.to_str()) != Some("kr")
                        || entry.components().any(|c| {
                            !matches!(
                                c,
                                std::path::Component::CurDir | std::path::Component::Normal(_)
                            )
                        })
                    {
                        return Err("entry must be a relative .kr file inside the package".into());
                    }
                }
                ("build", "libs") => m.libs = array(value)?,
                ("build", "cc_flags") => m.cc_flags = array(value)?,
                ("dependencies", alias) => {
                    if alias == "std"
                        || !matches!(crate::lexer::lex(alias).as_deref(),
                        Ok([crate::token::Token { kind: crate::token::TokenKind::Ident(id), .. }, ..]) if id == alias)
                    {
                        return Err(format!("invalid dependency name '{alias}'"));
                    }
                    let path = literal()?;
                    if path.starts_with(['/', '\\']) || path.contains(':') {
                        return Err("dependencies require a relative package directory".into());
                    }
                    m.dependencies.insert(alias.into(), path);
                }
                _ => return Err(format!("unknown key '{key}' in [{section}]")),
            }
            Ok(())
        };
        parse().map_err(|e| format!("line {}: {e}", i + 1))?;
    }
    Ok(m)
}

pub fn init_project(dir: &Path, name: &str) -> Result<(), String> {
    validate_name(name)?;
    if dir.join("src/main.kr").exists() {
        return Err("refusing to replace existing src/main.kr".into());
    }
    if !dir.exists() {
        fs::create_dir_all(dir).map_err(|e| format!("failed to create directory: {}", e))?;
    }
    let toml_path = dir.join("krypt.toml");
    if toml_path.exists() {
        return Err(format!("'{}' already exists", toml_path.display()));
    }

    let src_dir = dir.join("src");
    fs::create_dir_all(&src_dir).map_err(|e| format!("failed to create src/: {}", e))?;

    let toml_content = format!(
        "[package]\nname = \"{}\"\nversion = \"0.1.0\"\nentry = \"src/main.kr\"\n\n[build]\nlibs = []\ncc_flags = []\n\n[dependencies]\n",
        name
    );
    fs::write(&toml_path, toml_content)
        .map_err(|e| format!("failed to write krypt.toml: {}", e))?;

    let main_kr = format!(
        "def main() -> i64:\n    println(\"Hello from {}!\")\n    return 0\n",
        name
    );
    fs::write(src_dir.join("main.kr"), main_kr)
        .map_err(|e| format!("failed to write src/main.kr: {}", e))?;

    let gitignore_path = dir.join(".gitignore");
    if !gitignore_path.exists() {
        let _ = fs::write(gitignore_path, "/target/\n*.exe\n*.out\n");
    }

    Ok(())
}

#[derive(Default)]
pub struct Packages {
    root: String,
    // Canonical directories are used only for resolution, never persisted.
    nodes: BTreeMap<String, (PathBuf, KryptManifest)>,
}

impl Packages {
    pub fn resolve(dir: &Path, manifest: KryptManifest) -> Result<Self, String> {
        let mut graph = Self {
            root: manifest.name.clone(),
            ..Self::default()
        };
        let root = dir.canonicalize().map_err(|e| e.to_string())?;
        graph.visit(root, manifest, &mut Vec::new())?;
        Ok(graph)
    }

    fn visit(
        &mut self,
        dir: PathBuf,
        m: KryptManifest,
        stack: &mut Vec<String>,
    ) -> Result<(), String> {
        if stack.contains(&m.name) {
            return Err(format!(
                "dependency cycle: {} -> {}",
                stack.join(" -> "),
                m.name
            ));
        }
        if let Some((other, _)) = self.nodes.get(&m.name) {
            if other == &dir {
                return Ok(());
            }
            return Err(format!("conflicting directories for package '{}'", m.name));
        }
        if !stack.is_empty() {
            if !m.libs.is_empty() || !m.cc_flags.is_empty() {
                return Err(format!("dependency '{}' must be source-only. Configure native flags in the root package",m.name));
            }
            if !dir.join(&m.entry).is_file() {
                return Err(format!(
                    "missing entry '{}' for dependency '{}'",
                    m.entry, m.name
                ));
            }
        }
        stack.push(m.name.clone());
        for (name, relative) in &m.dependencies {
            let child = dir
                .join(relative)
                .canonicalize()
                .map_err(|e| format!("dependency '{name}' at '{relative}': {e}"))?;
            let dep = read_manifest(&child)?;
            if &dep.name != name {
                return Err(format!(
                    "dependency '{name}' declares package '{}'",
                    dep.name
                ));
            }
            self.visit(child, dep, stack)?;
        }
        stack.pop();
        self.nodes.insert(m.name.clone(), (dir, m));
        Ok(())
    }

    pub fn module_root(&self, owner: Option<&str>) -> Option<PathBuf> {
        let (dir, manifest) = self.nodes.get(owner?)?;
        Some(dir.join(&manifest.entry).parent()?.to_path_buf())
    }

    pub fn dependency(&self, owner: Option<&str>, name: &str) -> Option<PathBuf> {
        let (_, m) = self.nodes.get(owner.unwrap_or(&self.root))?;
        m.dependencies.get(name)?;
        let (dir, child) = self.nodes.get(name)?;
        Some(dir.join(&child.entry))
    }

    pub fn lock_text(&self) -> String {
        use std::fmt::Write;
        let mut text = format!("# krypt.lock v1\nroot {}\n", self.root);
        for (name, (_, m)) in &self.nodes {
            writeln!(text, "package {name} {} {:?}", m.version, m.entry).unwrap();
            for (dep, relative) in &m.dependencies {
                writeln!(text, "  dependency {dep} {relative:?}").unwrap();
            }
            if !m.libs.is_empty() || !m.cc_flags.is_empty() {
                writeln!(text, "  build {:?} {:?}", m.libs, m.cc_flags).unwrap();
            }
        }
        text
    }

    pub fn verify_lock(&self, dir: &Path) -> Result<(), String> {
        let path = dir.join("krypt.lock");
        let lock = fs::read_to_string(&path)
            .map_err(|e| format!("{}: {e}. Run 'kryptc lock'", path.display()))?;
        if lock.replace("\r\n", "\n") != self.lock_text() {
            return Err("stale krypt.lock. Run 'kryptc lock' and review the changes".into());
        }
        Ok(())
    }
}
