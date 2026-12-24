//! Keeps every file access inside the allowed folders.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::ToolError;

/// Makes the names of temporary files unique.
static STAGED: AtomicU64 = AtomicU64::new(0);

/// The only places that tools may write to or read from.
#[derive(Debug, Clone)]
pub struct Folders {
    /// Exported sounds go here. Also readable.
    pub output: PathBuf,
    /// Additional folder for reading.
    pub input: Option<PathBuf>,
}

fn not_allowed(message: &str) -> ToolError {
    ToolError::new("path_not_allowed", message)
}

fn io_error(error: &std::io::Error) -> ToolError {
    ToolError::new("io_error", format!("Dosya işlemi başarısız: {error}"))
}

/// Device names that Windows reserves in every folder.
fn is_reserved(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    let numbered = ["COM", "LPT"].iter().any(|prefix| {
        upper
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit())
    });
    numbered || matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
}

fn is_valid_segment(segment: &str) -> bool {
    (1..=64).contains(&segment.len())
        && segment
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        && !is_reserved(segment)
}

impl Folders {
    /// Writes one file per extension under `name`, creating folders inside
    /// the output folder as needed.
    pub fn write(
        &self,
        name: &str,
        overwrite: bool,
        files: &[(&str, &[u8])],
    ) -> Result<Vec<PathBuf>, ToolError> {
        let segments: Vec<&str> = name.split('/').collect();
        if !segments.iter().all(|s| is_valid_segment(s)) {
            return Err(not_allowed(
                "name yalnızca harf, rakam, _ ve - içeren, / ile ayrılmış parçalardan oluşabilir",
            )
            .hint("Uzantı yazmayın. Örnek: laser/v2"));
        }
        fs::create_dir_all(&self.output).map_err(|e| io_error(&e))?;
        let mut folder = self.output.canonicalize().map_err(|e| io_error(&e))?;
        let (file, parents) = segments
            .split_last()
            .ok_or_else(|| not_allowed("name boş olamaz"))?;
        for parent in parents {
            folder.push(parent);
            match fs::create_dir(&folder) {
                Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(io_error(&e)),
                _ => {}
            }
            // Does not follow links, so a link cannot lead outside.
            let kind = fs::symlink_metadata(&folder).map_err(|e| io_error(&e))?;
            if !kind.is_dir() {
                return Err(not_allowed(
                    "Çıktı yolu bir sembolik bağ veya dosya içeriyor",
                ));
            }
        }
        let paths: Vec<PathBuf> = files
            .iter()
            .map(|(extension, _)| folder.join(format!("{file}.{extension}")))
            .collect();
        for path in &paths {
            match fs::symlink_metadata(path) {
                Err(_) => {}
                Ok(kind) if !kind.is_file() => {
                    return Err(not_allowed("Çıktı dosyası bir sembolik bağ veya klasör"));
                }
                Ok(_) if !overwrite => {
                    return Err(ToolError::new("file_exists", format!("{name} zaten var"))
                        .hint("Başka bir ad verin veya overwrite kullanın."));
                }
                Ok(_) => {}
            }
        }
        // When overwriting, the old files stay until all new ones are complete.
        let targets: Vec<PathBuf> = if overwrite {
            let id = STAGED.fetch_add(1, Ordering::Relaxed);
            let stage = format!("{}-{id}.tmp", std::process::id());
            files
                .iter()
                .map(|(extension, _)| folder.join(format!("{file}.{extension}.{stage}")))
                .collect()
        } else {
            paths.clone()
        };
        let mut created = 0;
        let result = targets
            .iter()
            .zip(files)
            .try_for_each(|(target, (_, bytes))| {
                // create_new refuses links that appeared in the meantime.
                let mut file = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(target)?;
                created += 1;
                file.write_all(bytes)
            })
            .and_then(|()| {
                let mut moves = targets.iter().zip(&paths).filter(|(from, to)| from != to);
                moves.try_for_each(|(from, to)| fs::rename(from, to))
            });
        if let Err(error) = result {
            for target in &targets[..created] {
                let _ = fs::remove_file(target);
            }
            return Err(io_error(&error));
        }
        Ok(paths)
    }

    /// Resolves a relative path to an existing file in a readable folder.
    pub fn resolve(&self, path: &str) -> Result<PathBuf, ToolError> {
        let relative = Path::new(path);
        let plain = !path.is_empty()
            && !path.contains(['\\', ':', '\0'])
            && relative
                .components()
                .all(|c| matches!(c, Component::Normal(_)));
        if !plain {
            return Err(not_allowed(
                "path izin verilen klasöre göre olmalı; mutlak yol ve .. kullanılamaz",
            ));
        }
        for folder in [Some(&self.output), self.input.as_ref()]
            .into_iter()
            .flatten()
        {
            let Ok(root) = folder.canonicalize() else {
                continue;
            };
            if let Ok(target) = root.join(relative).canonicalize() {
                return if target.starts_with(&root) {
                    Ok(target)
                } else {
                    Err(not_allowed("path izin verilen klasörün dışına çıkıyor"))
                };
            }
        }
        Err(ToolError::new(
            "invalid_audio_file",
            "Dosya izin verilen klasörlerde bulunamadı",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_restricted() {
        for good in ["laser", "v2", "A_b-3"] {
            assert!(is_valid_segment(good), "{good}");
        }
        for bad in [
            "", "..", ".", "a.b", "a b", "con", "NUL", "com1", "ş", "a\\b", "C:",
        ] {
            assert!(!is_valid_segment(bad), "{bad}");
        }
        assert!(!is_valid_segment(&"a".repeat(65)));
    }
}
