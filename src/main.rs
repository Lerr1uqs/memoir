fn main() {
    if let Err(err) = memoir::cli::run() {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}
