mod academies;
mod ai;
mod app;
pub mod database;
pub mod generation;
mod help;
mod interaction;
pub mod learning;
mod navigation;
mod settings;
mod theme;
mod ui;

fn main() {
    if let Err(error) = run() {
        eprintln!("Fanger Academy failed to start: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let database = database::Database::open_default()?;
    app::run(database)?;
    Ok(())
}
