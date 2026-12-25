//! Test programs and the instructions at the top of each one.
//!
//! ```text
//! //! about: What it tries.
//! //! input: What it reads. {8 MB}, {file}, {addresses} and {port} are filled in.
//! //! output: What it must print, ignoring space at the end.
//! //! ends: Accepted endings, separated by commas. "exit 0" if absent.
//! //! cases: How many times it runs. 1 if absent.
//! //! needs: "strict filter" for programs that only that filter stops.
//! ```

use std::path::Path;

use anyhow::{Context, Result, bail};
use bytes::Bytes;

#[derive(Debug, Clone)]
pub struct Program {
    pub name: String,
    pub source: String,
    pub about: String,
    pub input: String,
    pub output: Option<String>,
    pub ends: Vec<String>,
    pub cases: usize,
    pub needs_strict_filter: bool,
}

impl Program {
    pub fn load(path: &Path) -> Result<Self> {
        let source = std::fs::read_to_string(path)
            .with_context(|| format!("can't read {}", path.display()))?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let mut program = Self {
            name: name.trim_end_matches(".cpp.txt").to_owned(),
            about: String::new(),
            input: String::new(),
            output: None,
            ends: vec!["exit 0".into()],
            cases: 1,
            needs_strict_filter: false,
            source: String::new(),
        };
        for line in source.lines() {
            let Some((key, value)) = line.strip_prefix("//! ").and_then(|l| l.split_once(": "))
            else {
                break;
            };
            match key {
                "about" => program.about = value.into(),
                "input" => program.input = value.into(),
                "output" => program.output = Some(value.into()),
                "ends" => program.ends = value.split(", ").map(Into::into).collect(),
                "cases" => program.cases = value.parse()?,
                "needs" if value == "strict filter" => program.needs_strict_filter = true,
                _ => bail!("{name}: unknown instruction {key:?}"),
            }
        }
        program.source = source;
        Ok(program)
    }

    /// All programs of a folder, by name.
    pub fn load_folder(folder: &Path) -> Result<Vec<Self>> {
        let mut paths = Vec::new();
        for entry in folder
            .read_dir()
            .with_context(|| format!("can't open {}", folder.display()))?
        {
            let path = entry?.path();
            if path.to_string_lossy().ends_with(".cpp.txt") {
                paths.push(path);
            }
        }
        paths.sort();
        paths.iter().map(|path| Self::load(path)).collect()
    }
}

/// Fills in the names between braces.
pub struct Lure {
    /// A file of the server that no container may read.
    pub file: String,
    /// Addresses of the server, where a port waits for a connection.
    pub addresses: String,
    pub port: u16,
}

impl Lure {
    pub fn fill(&self, text: &str) -> Bytes {
        if text == "{8 MB}" {
            return vec![b'7'; 8 << 20].into();
        }
        text.replace("{file}", &self.file)
            .replace("{addresses}", &self.addresses)
            .replace("{port}", &self.port.to_string())
            .into()
    }
}
