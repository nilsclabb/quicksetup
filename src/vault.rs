use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use uuid::Uuid;
use walkdir::WalkDir;

/// Represents the entire vault manifest (index of all stored items)
#[derive(Debug, Serialize, Deserialize, Default)]
pub struct Manifest {
    pub items: Vec<VaultItem>,
}

/// A single item stored in the vault
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultItem {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Relative path inside the vault storage directory
    pub source_path: String,
    /// Default relative path when imported into a project
    pub target_path: String,
    pub tags: Vec<String>,
    pub category: String,
    pub is_directory: bool,
    pub sensitive: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// The vault manages storing and retrieving files
pub struct Vault {
    #[allow(dead_code)]
    pub root: PathBuf,
    pub storage_dir: PathBuf,
    pub manifest_path: PathBuf,
}

impl Vault {
    /// Initialize the vault at ~/.quicksetup/
    pub fn open() -> io::Result<Self> {
        let home = dirs::home_dir().ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "Could not determine home directory")
        })?;

        let root = home.join(".quicksetup");
        let storage_dir = root.join("vault");
        let manifest_path = root.join("manifest.json");

        // Create directories if they don't exist
        fs::create_dir_all(&storage_dir)?;

        // Create manifest if it doesn't exist
        if !manifest_path.exists() {
            let manifest = Manifest { items: vec![] };
            let json = serde_json::to_string_pretty(&manifest)?;
            fs::write(&manifest_path, json)?;
        }

        Ok(Vault {
            root,
            storage_dir,
            manifest_path,
        })
    }

    /// Load the manifest from disk
    pub fn load_manifest(&self) -> io::Result<Manifest> {
        let data = fs::read_to_string(&self.manifest_path)?;
        let manifest: Manifest = serde_json::from_str(&data)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        Ok(manifest)
    }

    /// Save the manifest to disk
    pub fn save_manifest(&self, manifest: &Manifest) -> io::Result<()> {
        let json = serde_json::to_string_pretty(manifest)?;
        fs::write(&self.manifest_path, &json)?;
        Ok(())
    }

    /// Add a file or directory to the vault
    pub fn add(
        &self,
        source: &Path,
        name: &str,
        category: &str,
        tags: Vec<String>,
        description: &str,
        target_path: Option<&str>,
        sensitive: bool,
    ) -> io::Result<VaultItem> {
        let source = source.canonicalize()?;
        let is_directory = source.is_dir();
        let id = Uuid::new_v4().to_string();

        // Determine the storage path inside the vault
        let file_name = source
            .file_name()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Invalid source path"))?
            .to_string_lossy();

        let vault_rel_path = format!("{}/{}", category, file_name);
        let vault_abs_path = self.storage_dir.join(&vault_rel_path);

        // Copy file/directory into the vault
        if is_directory {
            copy_dir_recursive(&source, &vault_abs_path)?;
        } else {
            fs::create_dir_all(vault_abs_path.parent().unwrap())?;
            fs::copy(&source, &vault_abs_path)?;
        }

        // Determine default target path (relative path for import)
        let default_target = target_path.map(|t| t.to_string()).unwrap_or_else(|| {
            // Try to use a sensible default relative path
            file_name.to_string()
        });

        let now = Utc::now();
        let item = VaultItem {
            id,
            name: name.to_string(),
            description: description.to_string(),
            source_path: vault_rel_path,
            target_path: default_target,
            tags,
            category: category.to_string(),
            is_directory,
            sensitive,
            created_at: now,
            updated_at: now,
        };

        // Update manifest
        let mut manifest = self.load_manifest()?;
        manifest.items.push(item.clone());
        self.save_manifest(&manifest)?;

        Ok(item)
    }

    /// Import a vault item into the target directory (usually CWD)
    pub fn import(&self, item: &VaultItem, target_dir: &Path) -> io::Result<ImportResult> {
        let vault_path = self.storage_dir.join(&item.source_path);
        let dest_path = target_dir.join(&item.target_path);

        // Guard against path traversal attacks (e.g. target_path = "../../etc/passwd")
        if !dest_path.starts_with(target_dir) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("Target path escapes project directory: {}", item.target_path),
            ));
        }

        if !vault_path.exists() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("Vault file missing: {}", vault_path.display()),
            ));
        }

        // Check for conflicts
        if dest_path.exists() {
            return Ok(ImportResult::Conflict(dest_path));
        }

        if item.is_directory {
            copy_dir_recursive(&vault_path, &dest_path)?;
        } else {
            if let Some(parent) = dest_path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&vault_path, &dest_path)?;
        }

        Ok(ImportResult::Success(dest_path))
    }

    /// Import with overwrite (force)
    pub fn import_force(&self, item: &VaultItem, target_dir: &Path) -> io::Result<PathBuf> {
        let vault_path = self.storage_dir.join(&item.source_path);
        let dest_path = target_dir.join(&item.target_path);

        if !vault_path.exists() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("Vault file missing: {}", vault_path.display()),
            ));
        }

        if item.is_directory {
            if dest_path.exists() {
                fs::remove_dir_all(&dest_path)?;
            }
            copy_dir_recursive(&vault_path, &dest_path)?;
        } else {
            if let Some(parent) = dest_path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&vault_path, &dest_path)?;
        }

        Ok(dest_path)
    }

    /// Remove an item from the vault
    pub fn remove(&self, item_id: &str) -> io::Result<()> {
        let mut manifest = self.load_manifest()?;
        let item = manifest
            .items
            .iter()
            .find(|i| i.id == item_id)
            .cloned()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Item not found"))?;

        // Remove the stored file/directory
        let vault_path = self.storage_dir.join(&item.source_path);
        if vault_path.exists() {
            if item.is_directory {
                fs::remove_dir_all(&vault_path)?;
            } else {
                fs::remove_file(&vault_path)?;
            }
        }

        // Update manifest
        manifest.items.retain(|i| i.id != item_id);
        self.save_manifest(&manifest)?;

        Ok(())
    }


    /// Get file size for an item
    pub fn item_size(&self, item: &VaultItem) -> u64 {
        let path = self.storage_dir.join(&item.source_path);
        if item.is_directory {
            WalkDir::new(&path)
                .into_iter()
                .filter_map(|e| e.ok())
                .filter(|e| e.file_type().is_file())
                .map(|e| e.metadata().map(|m| m.len()).unwrap_or(0))
                .sum()
        } else {
            fs::metadata(&path).map(|m| m.len()).unwrap_or(0)
        }
    }

    /// Read file content for preview (only for non-sensitive, non-directory items)
    pub fn preview(&self, item: &VaultItem) -> io::Result<Option<String>> {
        if item.sensitive {
            return Ok(None);
        }
        if item.is_directory {
            // List the directory contents
            let path = self.storage_dir.join(&item.source_path);
            let mut entries = Vec::new();
            for entry in WalkDir::new(&path).max_depth(3) {
                let entry = entry?;
                let rel = entry.path().strip_prefix(&path).unwrap_or(entry.path());
                let prefix = if entry.file_type().is_dir() {
                    "📁"
                } else {
                    "📄"
                };
                entries.push(format!("{} {}", prefix, rel.display()));
            }
            return Ok(Some(entries.join("\n")));
        }

        let path = self.storage_dir.join(&item.source_path);
        let content = fs::read_to_string(&path)?;
        // Limit preview to first 50 lines
        let preview: String = content
            .lines()
            .take(50)
            .collect::<Vec<_>>()
            .join("\n");
        Ok(Some(preview))
    }
}

pub enum ImportResult {
    Success(PathBuf),
    Conflict(PathBuf),
}

/// Recursively copy a directory
fn copy_dir_recursive(src: &Path, dst: &Path) -> io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let dest_path = dst.join(entry.file_name());

        if file_type.is_dir() {
            copy_dir_recursive(&entry.path(), &dest_path)?;
        } else {
            fs::copy(entry.path(), &dest_path)?;
        }
    }
    Ok(())
}

/// Format file size in human-readable form
pub fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{}B", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{:.1}KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1}MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// Find the Git repository root for a given path by walking up directories
pub fn find_git_root(path: &Path) -> Option<PathBuf> {
    let mut current = if path.is_file() {
        path.parent()?.to_path_buf()
    } else {
        path.to_path_buf()
    };

    loop {
        if current.join(".git").exists() {
            return Some(current);
        }
        if !current.pop() {
            return None;
        }
    }
}

/// Automatically update the .gitignore of the source repo when adding a file to the vault.
/// This ensures that sensitive/stored files won't be accidentally committed.
pub fn auto_update_gitignore(source_path: &Path) -> io::Result<Option<String>> {
    let canonical = source_path.canonicalize()?;

    let git_root = match find_git_root(&canonical) {
        Some(root) => root,
        None => return Ok(None), // Not in a git repo, nothing to do
    };

    // Calculate the relative path from the git root
    let rel_path = canonical
        .strip_prefix(&git_root)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;

    let gitignore_entry = rel_path.to_string_lossy().to_string();
    let gitignore_path = git_root.join(".gitignore");

    // Read existing .gitignore content (read once, reuse for check + append)
    let mut content = if gitignore_path.exists() {
        fs::read_to_string(&gitignore_path)?
    } else {
        String::new()
    };

    // Check if this entry already exists in .gitignore
    let already_ignored = content.lines().any(|line| {
        let trimmed = line.trim();
        trimmed == gitignore_entry
            || trimmed == format!("/{}", gitignore_entry)
            || trimmed == format!("{}/", gitignore_entry)
            || trimmed == format!("/{}/", gitignore_entry)
    });

    if already_ignored {
        return Ok(None);
    }

    // Ensure there's a newline before our entry
    if !content.is_empty() && !content.ends_with('\n') {
        content.push('\n');
    }

    // Add a comment + the entry
    let entry_line = if source_path.is_dir() {
        format!("{}/", gitignore_entry)
    } else {
        gitignore_entry.clone()
    };

    content.push_str(&format!(
        "\n# Stored in QuickSetup vault\n{}\n",
        entry_line
    ));

    fs::write(&gitignore_path, content)?;

    Ok(Some(format!(
        "Updated .gitignore at {}",
        gitignore_path.display()
    )))
}
