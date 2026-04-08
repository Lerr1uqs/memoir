fn main() {
    if let Err(err) = memoir::cli::run() {
        eprintln!("{err}");
        std::process::exit(1);
    }
}
