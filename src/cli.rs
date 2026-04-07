use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

use crate::error::{MemoirError, Result};
use crate::model::{AddRequest, ImportRequest, ListOptions, SearchOptions, UpdateRequest};
use crate::service::{MemoirService, default_root};

#[derive(Debug, Parser)]
#[command(name = "memoir", version, about = "Local markdown memory manager")]
struct Cli {
    #[arg(long, global = true, env = "MEMOIR_ROOT")]
    root: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    Init(InitArgs),
    Add(AddArgs),
    Search(SearchArgs),
    List(ListArgs),
    Show(ShowArgs),
    Update(UpdateArgs),
    Delete(DeleteArgs),
    Import(ImportArgs),
    Tags,
    Stats,
}

#[derive(Debug, Args)]
struct InitArgs {
    path: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct AddArgs {
    #[arg(long)]
    title: Option<String>,
    #[arg(long)]
    summary: Option<String>,
    #[arg(long)]
    content: PathBuf,
    #[arg(long = "tags")]
    tags: Vec<String>,
}

#[derive(Debug, Args)]
struct SearchArgs {
    query: String,
    #[arg(long = "tags")]
    tags: Vec<String>,
    #[arg(long, default_value_t = 20)]
    limit: usize,
}

#[derive(Debug, Args)]
struct ListArgs {
    #[arg(long = "tags")]
    tags: Vec<String>,
    #[arg(long, default_value_t = 20)]
    limit: usize,
    #[arg(long, default_value_t = 0)]
    offset: usize,
}

#[derive(Debug, Args)]
struct ShowArgs {
    id: String,
}

#[derive(Debug, Args)]
struct UpdateArgs {
    id: String,
    #[arg(long)]
    title: Option<String>,
    #[arg(long)]
    summary: Option<String>,
    #[arg(long)]
    content: Option<PathBuf>,
    #[arg(long = "tags")]
    tags: Vec<String>,
    #[arg(long)]
    clear_tags: bool,
}

#[derive(Debug, Args)]
struct DeleteArgs {
    id: String,
}

#[derive(Debug, Args)]
struct ImportArgs {
    dir: PathBuf,
    #[arg(long, default_value = "**/*.md")]
    pattern: String,
    #[arg(long = "tags")]
    tags: Vec<String>,
}

pub fn run() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Init(args) => run_init(cli.root, args),
        Command::Add(args) => run_add(cli.root, args),
        Command::Search(args) => run_search(cli.root, args),
        Command::List(args) => run_list(cli.root, args),
        Command::Show(args) => run_show(cli.root, args),
        Command::Update(args) => run_update(cli.root, args),
        Command::Delete(args) => run_delete(cli.root, args),
        Command::Import(args) => run_import(cli.root, args),
        Command::Tags => run_tags(cli.root),
        Command::Stats => run_stats(cli.root),
    }
}

fn run_init(root: Option<PathBuf>, args: InitArgs) -> Result<()> {
    let root = args.path.or(root).map(Ok).unwrap_or_else(default_root)?;
    let service = MemoirService::open(&root)?;
    println!("initialized memoir at {}", service.root().display());
    println!("docs: {}", service.docs_dir().display());
    Ok(())
}

fn run_add(root: Option<PathBuf>, args: AddArgs) -> Result<()> {
    let mut service = open_service(root)?;
    let memory = service.add(AddRequest {
        title: args.title,
        summary: args.summary,
        content_path: args.content,
        tags: args.tags,
    })?;
    println!("added {}", &memory.id[..8]);
    println!("{}", memory.title);
    Ok(())
}

fn run_search(root: Option<PathBuf>, args: SearchArgs) -> Result<()> {
    let service = open_service(root)?;
    let hits = service.search(
        &args.query,
        SearchOptions {
            tags: args.tags,
            limit: args.limit,
        },
    )?;
    for (index, hit) in hits.iter().enumerate() {
        println!(
            "[{}] {} (score: {:.2})",
            index + 1,
            hit.memory.title,
            hit.score
        );
        println!("    ID: {}", &hit.memory.id[..8]);
        println!(
            "    标签: {}",
            join_or_dash(
                &hit.memory
                    .tags
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>()
            )
        );
        println!("    来源: {}", hit.memory.source);
        println!("    摘要: {}", hit.snippet);
        println!("    时间: {}", hit.memory.updated_at);
        println!();
    }
    Ok(())
}

fn run_list(root: Option<PathBuf>, args: ListArgs) -> Result<()> {
    let service = open_service(root)?;
    let memories = service.list(ListOptions {
        tags: args.tags,
        limit: args.limit,
        offset: args.offset,
    })?;
    for (index, memory) in memories.iter().enumerate() {
        println!("[{}] {}", index + 1, memory.title);
        println!("    ID: {}", &memory.id[..8]);
        println!(
            "    标签: {}",
            join_or_dash(&memory.tags.iter().map(String::as_str).collect::<Vec<_>>())
        );
        println!("    来源: {}", memory.source);
        println!("    摘要: {}", memory.summary);
        println!("    时间: {}", memory.updated_at);
        println!();
    }
    Ok(())
}

fn run_show(root: Option<PathBuf>, args: ShowArgs) -> Result<()> {
    let service = open_service(root)?;
    let memory = service.show(&args.id)?;
    println!("{}", service.render_markdown(&memory)?);
    Ok(())
}

fn run_update(root: Option<PathBuf>, args: UpdateArgs) -> Result<()> {
    if args.clear_tags && !args.tags.is_empty() {
        return Err(MemoirError::EmptyUpdate);
    }

    let mut service = open_service(root)?;
    let tags = if args.clear_tags {
        Some(Vec::new())
    } else if !args.tags.is_empty() {
        Some(args.tags)
    } else {
        None
    };
    let memory = service.update(
        &args.id,
        UpdateRequest {
            title: args.title,
            summary: args.summary,
            content_path: args.content,
            tags,
        },
    )?;
    println!("updated {}", &memory.id[..8]);
    println!("{}", memory.title);
    Ok(())
}

fn run_delete(root: Option<PathBuf>, args: DeleteArgs) -> Result<()> {
    let mut service = open_service(root)?;
    let memory = service.delete(&args.id)?;
    println!("deleted {}", &memory.id[..8]);
    Ok(())
}

fn run_import(root: Option<PathBuf>, args: ImportArgs) -> Result<()> {
    let mut service = open_service(root)?;
    let report = service.import(ImportRequest {
        dir: args.dir,
        pattern: args.pattern,
        tags: args.tags,
    })?;
    println!("imported: {}", report.imported.len());
    println!("failed: {}", report.failed.len());
    for failure in report.failed {
        eprintln!("{}: {}", failure.path.display(), failure.error);
    }
    Ok(())
}

fn run_tags(root: Option<PathBuf>) -> Result<()> {
    let service = open_service(root)?;
    for tag in service.tag_counts()? {
        println!("{}\t{}", tag.tag, tag.count);
    }
    Ok(())
}

fn run_stats(root: Option<PathBuf>) -> Result<()> {
    let service = open_service(root)?;
    let stats = service.stats()?;
    println!("memories: {}", stats.memory_count);
    println!("tags: {}", stats.tag_count);
    println!("docs: {}", stats.docs_dir.display());
    for tag in stats.top_tags {
        println!("{}\t{}", tag.tag, tag.count);
    }
    Ok(())
}

fn open_service(root: Option<PathBuf>) -> Result<MemoirService> {
    let root = root.map(Ok).unwrap_or_else(default_root)?;
    MemoirService::open(root)
}

fn join_or_dash(values: &[&str]) -> String {
    if values.is_empty() {
        "-".to_string()
    } else {
        values.join(", ")
    }
}
