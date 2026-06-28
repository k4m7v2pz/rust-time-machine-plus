/// TimeMachine Plus — Rust port
///
/// Usage:
///   timemachineplus [COMMAND]
///
/// Commands:
///   backup           Run a full backup (default)
///   checkdata        Check backup data integrity
///   checkdatawithhash  Check backup data integrity (with MD5 verification)
///   delete <root_id>  Delete all backups for a source root by ID
use clap::{Parser, Subcommand};
use log::error;

mod app;
mod config;
mod copier;
mod hasher;
mod models;
mod scanner;
mod tracker;

#[derive(Parser)]
#[command(name = "timemachineplus", version, about = "Apple TimeMachine re-implementation in Rust")]
struct Cli {
    /// Path to configuration file
    #[arg(short, long, default_value = "config.toml")]
    config: String,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Run a full backup (default if no subcommand given)
    Backup,
    /// Check backup data integrity (file existence + size)
    Checkdata,
    /// Check backup data integrity with MD5 verification
    Checkdatawithhash,
    /// Delete all backups for a source root by its ID
    Delete {
        /// Source root ID
        root_id: i64,
    },
}

fn main() {
    let cli = Cli::parse();

    // Load config
    let cfg = match config::Config::load(&cli.config) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Error: {}", e);
            eprintln!(
                "Tip: Copy config.toml.example to config.toml and edit it for your environment."
            );
            std::process::exit(1);
        }
    };

    // Init logger
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(&cfg.log_level))
        .format_timestamp_secs()
        .init();

    // Create backup service
    let mut service = match app::BackupService::new(&cfg) {
        Ok(s) => s,
        Err(e) => {
            error!("Failed to initialize backup service: {}", e);
            std::process::exit(1);
        }
    };

    // Dispatch command
    let result = match cli.command.unwrap_or(Commands::Backup) {
        Commands::Backup => service.run_backup(),
        Commands::Checkdata => service.check_data(false),
        Commands::Checkdatawithhash => service.check_data(true),
        Commands::Delete { root_id } => service.delete_by_root_id(root_id),
    };

    if let Err(e) = result {
        error!("Command failed: {}", e);
        std::process::exit(1);
    }
}
