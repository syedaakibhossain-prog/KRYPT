use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct KryptManifest {
    pub name: String,
    pub version: String,
    pub entry: String,
    pub libs: Vec<String>,
    pub cc_flags: Vec<String>,
}

impl Default for KryptManifest {
    fn default() -> Self {
        Self {
            name: "krypt_app".to_string(),
            version: "0.1.0".to_string(),
            entry: "src/main.kr".to_string(),
            libs: Vec::new(),
            cc_flags: Vec::new(),
        }
    }
}

pub fn find_manifest(start_dir: &Path) -> Option<(PathBuf, KryptManifest)> {
    let mut dir = Some(start_dir.to_path_buf());
    while let Some(d) = dir {
        let candidate = d.join("krypt.toml");
        if candidate.is_file() {
            if let Ok(content) = fs::read_to_string(&candidate) {
                if let Ok(manifest) = parse_manifest(&content) {
                    return Some((d, manifest));
                }
            }
        }
        dir = d.parent().map(|p| p.to_path_buf());
    }
    None
}

pub fn parse_manifest(content: &str) -> Result<KryptManifest, String> {
    let mut manifest = KryptManifest::default();
    let mut section = String::new();

    for raw_line in content.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_string();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();

        match (section.as_str(), key) {
            ("package", "name") => manifest.name = unquote(val),
            ("package", "version") => manifest.version = unquote(val),
            ("package", "entry") => manifest.entry = unquote(val),
            ("build", "libs") => manifest.libs = parse_string_array(val),
            ("build", "cc_flags") => manifest.cc_flags = parse_string_array(val),
            _ => {}
        }
    }

    Ok(manifest)
}

pub fn init_project(dir: &Path, name: &str) -> Result<(), String> {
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
        "[package]\nname = \"{}\"\nversion = \"0.1.0\"\nentry = \"src/main.kr\"\n\n[build]\nlibs = []\ncc_flags = []\n",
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

fn unquote(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        trimmed[1..trimmed.len() - 1].to_string()
    } else {
        trimmed.to_string()
    }
}

fn parse_string_array(s: &str) -> Vec<String> {
    let inner = s.trim().trim_start_matches('[').trim_end_matches(']');
    inner
        .split(',')
        .map(|part| unquote(part))
        .filter(|part| !part.is_empty())
        .collect()
}
