use std::path::{Path, PathBuf};

use clap::{Args, Parser, Subcommand, ValueEnum};
use pathdiff::diff_paths;

use crate::error::{MemoirError, Result};
use crate::model::{
    AddRequest, IssueList, ListOptions, MemoryEntry, SearchHit, SearchOptions, SortBy,
    UpdateRequest,
};
use crate::service::MemoirService;

#[derive(Debug, Parser)]
#[command(name = "memoir", version, about = "Local markdown memory manager")]
struct Cli {
    #[arg(long, global = true)]
    root: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    Init(InitArgs),
    Add(AddArgs),
    Remove(RemoveArgs),
    List(ListArgs),
    Update(UpdateArgs),
    Search(SearchArgs),
    Check,
}

#[derive(Debug, Args)]
struct InitArgs {
    path: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct AddArgs {
    #[arg(long)]
    filepath: PathBuf,
    #[arg(long)]
    title: String,
    #[arg(long)]
    summary: Option<String>,
    #[arg(long)]
    date: Option<String>,
    #[arg(long)]
    category: Option<String>,
}

#[derive(Debug, Args)]
struct RemoveArgs {
    #[arg(long)]
    id: String,
}

#[derive(Debug, Clone, ValueEnum)]
enum SortByArg {
    Date,
    Title,
    Path,
}

#[derive(Debug, Args)]
struct ListArgs {
    #[arg(long, default_value_t = 20)]
    limit: usize,
    #[arg(long)]
    category: Option<String>,
    #[arg(long, value_enum, default_value_t = SortByArg::Date)]
    sort_by: SortByArg,
}

#[derive(Debug, Args)]
struct UpdateArgs {
    #[arg(long)]
    id: String,
    #[arg(long)]
    title: Option<String>,
    #[arg(long)]
    summary: Option<String>,
    #[arg(long)]
    clear_summary: bool,
    #[arg(long)]
    date: Option<String>,
    #[arg(long)]
    category: Option<String>,
    #[arg(long)]
    clear_category: bool,
    #[arg(long)]
    filepath: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct SearchArgs {
    #[arg(required = true, num_args = 1.., value_name = "KEYWORD")]
    keywords: Vec<String>,
    #[arg(long, default_value_t = 20)]
    limit: usize,
    #[arg(long)]
    category: Option<String>,
}

pub fn run() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Init(args) => run_init(cli.root, args),
        Command::Add(args) => run_add(cli.root, args),
        Command::Remove(args) => run_remove(cli.root, args),
        Command::List(args) => run_list(cli.root, args),
        Command::Update(args) => run_update(cli.root, args),
        Command::Search(args) => run_search(cli.root, args),
        Command::Check => run_check(cli.root),
    }
}

fn run_init(root: Option<PathBuf>, args: InitArgs) -> Result<()> {
    let root = resolve_init_root(root, args.path)?;
    let service = MemoirService::init(&root)?;
    println!("initialized {}", display_path(service.root())?);
    Ok(())
}

fn run_add(root: Option<PathBuf>, args: AddArgs) -> Result<()> {
    let service = open_service(root)?;
    let entry = service.add(AddRequest {
        filepath: args.filepath,
        title: args.title,
        summary: args.summary,
        date: args.date,
        category: args.category,
    })?;
    print_action_entry("已添加", &entry);
    Ok(())
}

fn run_remove(root: Option<PathBuf>, args: RemoveArgs) -> Result<()> {
    let service = open_service(root)?;
    let entry = service.remove(&args.id)?;
    print_action_entry("已删除", &entry);
    Ok(())
}

fn run_list(root: Option<PathBuf>, args: ListArgs) -> Result<()> {
    let service = open_service(root)?;
    let entries = service.list(ListOptions {
        limit: args.limit,
        category: args.category,
        sort_by: match args.sort_by {
            SortByArg::Date => SortBy::Date,
            SortByArg::Title => SortBy::Title,
            SortByArg::Path => SortBy::Path,
        },
    })?;
    for (index, entry) in entries.iter().enumerate() {
        print_ranked_entry(index + 1, entry, None);
    }
    Ok(())
}

fn run_update(root: Option<PathBuf>, args: UpdateArgs) -> Result<()> {
    let service = open_service(root)?;
    let entry = service.update(
        &args.id,
        UpdateRequest {
            title: args.title,
            summary: args.summary,
            clear_summary: args.clear_summary,
            date: args.date,
            category: args.category,
            clear_category: args.clear_category,
            filepath: args.filepath,
        },
    )?;
    print_action_entry("已更新", &entry);
    Ok(())
}

fn run_search(root: Option<PathBuf>, args: SearchArgs) -> Result<()> {
    let service = open_service(root)?;
    let entries = service.search(SearchOptions {
        keywords: args.keywords,
        limit: args.limit,
        category: args.category,
    })?;
    for (index, hit) in entries.iter().enumerate() {
        print_search_hit(index + 1, hit);
    }
    Ok(())
}

fn run_check(root: Option<PathBuf>) -> Result<()> {
    let service = open_service(root)?;
    let report = service.check()?;
    if report.issues.is_empty() {
        println!("ok: {} files checked", report.checked_files);
        Ok(())
    } else {
        Err(MemoirError::ValidationFailed(IssueList(report.issues)))
    }
}

fn open_service(root: Option<PathBuf>) -> Result<MemoirService> {
    let root = resolve_root(root)?;
    MemoirService::open(root)
}

fn resolve_root(root: Option<PathBuf>) -> Result<PathBuf> {
    let cwd = std::env::current_dir().map_err(|err| MemoirError::io(".", err))?;
    Ok(match root {
        Some(root) if root.is_absolute() => root,
        Some(root) => cwd.join(root),
        None => cwd.join(".memoir"),
    })
}

fn resolve_init_root(root: Option<PathBuf>, path: Option<PathBuf>) -> Result<PathBuf> {
    let cwd = std::env::current_dir().map_err(|err| MemoirError::io(".", err))?;
    if let Some(root) = root {
        return Ok(if root.is_absolute() { root } else { cwd.join(root) });
    }

    let base = match path {
        Some(path) if path.is_absolute() => path,
        Some(path) => cwd.join(path),
        None => cwd.clone(),
    };

    Ok(if base.file_name().and_then(|name| name.to_str()) == Some(".memoir") {
        base
    } else {
        base.join(".memoir")
    })
}

fn print_ranked_entry(index: usize, entry: &MemoryEntry, score: Option<usize>) {
    match score {
        Some(score) => println!("[{index}] {} (score: {score})", entry.title),
        None => println!("[{index}] {}", entry.title),
    }
    println!("    ID: {}", entry.id);
    println!("    路径: {}", entry.path.display());
    println!("    摘要: {}", entry.summary);
    println!("    时间: {}", entry.date);
    println!();
}

fn print_search_hit(index: usize, hit: &SearchHit) {
    print_ranked_entry(index, &hit.entry, Some(hit.score));
}

fn print_action_entry(action: &str, entry: &MemoryEntry) {
    println!("{action}: {}", entry.title);
    println!("    ID: {}", entry.id);
    println!("    路径: {}", entry.path.display());
    println!("    摘要: {}", entry.summary);
    println!("    时间: {}", entry.date);
}

fn display_path(path: &Path) -> Result<String> {
    let cwd = std::env::current_dir().map_err(|err| MemoirError::io(".", err))?;
    Ok(diff_paths(path, cwd)
        .unwrap_or_else(|| path.to_path_buf())
        .display()
        .to_string())
}
