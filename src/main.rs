mod cli;
mod tui;
mod vault;

use clap::Parser;
use cli::{Cli, Commands};
use fuzzy_matcher::skim::SkimMatcherV2;
use fuzzy_matcher::FuzzyMatcher;
use std::path::Path;
use vault::{format_size, Vault};

fn main() {
    let cli = Cli::parse();

    match cli.command {
        // No subcommand → launch TUI
        None => {
            if let Err(e) = tui::run_tui() {
                eprintln!("Error: {}", e);
                std::process::exit(1);
            }
        }

        Some(Commands::Add {
            path,
            name,
            category,
            tags,
            description,
            target,
            sensitive,
        }) => {
            let vault = open_vault();
            let source = Path::new(&path);

            if !source.exists() {
                eprintln!("Error: Path '{}' does not exist", path);
                std::process::exit(1);
            }

            let item_name = name.unwrap_or_else(|| {
                source
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string()
            });

            let tag_list: Vec<String> = if tags.is_empty() {
                vec![]
            } else {
                tags.split(',').map(|t| t.trim().to_string()).collect()
            };

            match vault.add(
                source,
                &item_name,
                &category,
                tag_list,
                &description,
                target.as_deref(),
                sensitive,
            ) {
                Ok(item) => {
                    println!("✓ Added '{}' to vault", item.name);
                    println!("  Category: {}", item.category);
                    println!("  Target:   {}", item.target_path);
                    if !item.tags.is_empty() {
                        println!("  Tags:     {}", item.tags.join(", "));
                    }

                    // Auto-update .gitignore in the source repo
                    match vault::auto_update_gitignore(source) {
                        Ok(Some(msg)) => println!("  🛡️  {}", msg),
                        Ok(None) => {} // Not in a git repo or already ignored
                        Err(e) => eprintln!("  ⚠️  Could not update .gitignore: {}", e),
                    }
                }
                Err(e) => {
                    eprintln!("Error adding file: {}", e);
                    std::process::exit(1);
                }
            }
        }

        Some(Commands::List { category, tag }) => {
            let vault = open_vault();
            let manifest = vault.load_manifest().unwrap_or_else(|e| {
                eprintln!("Error loading manifest: {}", e);
                std::process::exit(1);
            });

            let items: Vec<_> = manifest
                .items
                .iter()
                .filter(|item| {
                    if let Some(ref cat) = category {
                        if &item.category != cat {
                            return false;
                        }
                    }
                    if let Some(ref t) = tag {
                        if !item.tags.iter().any(|it| it == t) {
                            return false;
                        }
                    }
                    true
                })
                .collect();

            if items.is_empty() {
                println!("No items found. Add files with: qs add <path>");
                return;
            }

            println!(
                "{:<24} {:<12} {:<20} {:>8}",
                "NAME", "CATEGORY", "TAGS", "SIZE"
            );
            println!("{}", "─".repeat(68));

            for item in &items {
                let icon = if item.sensitive {
                    "🔒"
                } else if item.is_directory {
                    "📁"
                } else {
                    "📄"
                };
                let tags = if item.tags.is_empty() {
                    "-".to_string()
                } else {
                    item.tags.join(",")
                };
                let size = format_size(vault.item_size(item));
                println!(
                    "{} {:<22} {:<12} {:<20} {:>6}",
                    icon, item.name, item.category, tags, size
                );
            }

            println!("\n{} items total", items.len());
        }

        Some(Commands::Import { name, force }) => {
            let vault = open_vault();
            let manifest = vault.load_manifest().unwrap_or_else(|e| {
                eprintln!("Error: {}", e);
                std::process::exit(1);
            });

            let item = find_item(&manifest.items, &name);

            let cwd = std::env::current_dir().unwrap_or_else(|e| {
                eprintln!("Error getting current directory: {}", e);
                std::process::exit(1);
            });

            if force {
                match vault.import_force(&item, &cwd) {
                    Ok(path) => println!("✓ Imported '{}' → {}", item.name, path.display()),
                    Err(e) => {
                        eprintln!("Error importing: {}", e);
                        std::process::exit(1);
                    }
                }
            } else {
                match vault.import(&item, &cwd) {
                    Ok(vault::ImportResult::Success(path)) => {
                        println!("✓ Imported '{}' → {}", item.name, path.display())
                    }
                    Ok(vault::ImportResult::Conflict(path)) => {
                        eprintln!(
                            "Conflict: '{}' already exists. Use --force to overwrite.",
                            path.display()
                        );
                        std::process::exit(1);
                    }
                    Err(e) => {
                        eprintln!("Error importing: {}", e);
                        std::process::exit(1);
                    }
                }
            }
        }

        Some(Commands::Search { query }) => {
            let vault = open_vault();
            let manifest = vault.load_manifest().unwrap_or_else(|e| {
                eprintln!("Error: {}", e);
                std::process::exit(1);
            });

            let matcher = SkimMatcherV2::default();
            let mut results: Vec<_> = manifest
                .items
                .iter()
                .filter_map(|item| {
                    let haystack = format!(
                        "{} {} {} {}",
                        item.name,
                        item.category,
                        item.tags.join(" "),
                        item.description
                    );
                    matcher
                        .fuzzy_match(&haystack, &query)
                        .map(|score| (item, score))
                })
                .collect();

            results.sort_by(|a, b| b.1.cmp(&a.1));

            if results.is_empty() {
                println!("No items matching '{}'", query);
                return;
            }

            for (item, _) in &results {
                let icon = if item.sensitive {
                    "🔒"
                } else if item.is_directory {
                    "📁"
                } else {
                    "📄"
                };
                println!("{} {} [{}]", icon, item.name, item.category);
            }
        }

        Some(Commands::Preview { name }) => {
            let vault = open_vault();
            let manifest = vault.load_manifest().unwrap_or_else(|e| {
                eprintln!("Error: {}", e);
                std::process::exit(1);
            });

            let item = find_item(&manifest.items, &name);

            println!("Name:     {}", item.name);
            println!("Category: {}", item.category);
            println!("Target:   {}", item.target_path);
            if !item.description.is_empty() {
                println!("Desc:     {}", item.description);
            }
            println!("{}", "─".repeat(50));

            match vault.preview(&item) {
                Ok(Some(content)) => println!("{}", content),
                Ok(None) => println!("[Sensitive — content hidden]"),
                Err(e) => eprintln!("Error reading file: {}", e),
            }
        }

        Some(Commands::Remove { name }) => {
            let vault = open_vault();
            let manifest = vault.load_manifest().unwrap_or_else(|e| {
                eprintln!("Error: {}", e);
                std::process::exit(1);
            });

            let item = find_item(&manifest.items, &name);
            let item_name = item.name.clone();
            let item_id = item.id.clone();

            match vault.remove(&item_id) {
                Ok(()) => println!("✓ Removed '{}' from vault", item_name),
                Err(e) => {
                    eprintln!("Error removing: {}", e);
                    std::process::exit(1);
                }
            }
        }
    }
}

fn open_vault() -> Vault {
    Vault::open().unwrap_or_else(|e| {
        eprintln!("Error opening vault: {}", e);
        std::process::exit(1);
    })
}

fn find_item(items: &[vault::VaultItem], name_or_id: &str) -> vault::VaultItem {
    // Try exact ID match first
    if let Some(item) = items.iter().find(|i| i.id == name_or_id) {
        return item.clone();
    }

    // Try exact name match
    if let Some(item) = items.iter().find(|i| i.name == name_or_id) {
        return item.clone();
    }

    // Try case-insensitive name match
    let lower = name_or_id.to_lowercase();
    if let Some(item) = items.iter().find(|i| i.name.to_lowercase() == lower) {
        return item.clone();
    }

    // Try fuzzy match
    let matcher = SkimMatcherV2::default();
    let best = items
        .iter()
        .filter_map(|item| {
            let haystack = format!("{} {}", item.name, item.id);
            matcher
                .fuzzy_match(&haystack, name_or_id)
                .map(|score| (item, score))
        })
        .max_by_key(|(_, score)| *score);

    if let Some((item, _)) = best {
        return item.clone();
    }

    eprintln!("Error: No item found matching '{}'", name_or_id);
    eprintln!("Run 'qs list' to see available items.");
    std::process::exit(1);
}
