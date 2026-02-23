use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "qs",
    about = "QuickSetup — Your personal developer file vault",
    long_about = "A global CLI tool to store, organize, and import reusable files across projects.\nRun `qs` without arguments to launch the interactive TUI."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Add a file or directory to your vault
    Add {
        /// Path to file or directory to store
        path: String,

        /// Name for the vault item
        #[arg(short, long)]
        name: Option<String>,

        /// Category (e.g., credentials, configs, ci, agents, templates)
        #[arg(short, long, default_value = "general")]
        category: String,

        /// Comma-separated tags
        #[arg(short, long, default_value = "")]
        tags: String,

        /// Description of the item
        #[arg(short, long, default_value = "")]
        description: String,

        /// Target path when imported (relative to project root)
        #[arg(long)]
        target: Option<String>,

        /// Mark as sensitive (will be hidden in previews)
        #[arg(short, long, default_value_t = false)]
        sensitive: bool,
    },

    /// List all items in your vault
    List {
        /// Filter by category
        #[arg(short, long)]
        category: Option<String>,

        /// Filter by tag
        #[arg(short, long)]
        tag: Option<String>,
    },

    /// Import a vault item into the current directory
    Import {
        /// Name or ID of the item to import
        name: String,

        /// Force overwrite existing files
        #[arg(short, long, default_value_t = false)]
        force: bool,
    },

    /// Search vault items by fuzzy match
    Search {
        /// Search query
        query: String,
    },

    /// Preview the contents of a vault item
    Preview {
        /// Name or ID of the item to preview
        name: String,
    },

    /// Remove an item from the vault
    Remove {
        /// Name or ID of the item to remove
        name: String,
    },
}
