// Release builds on Windows use the GUI subsystem so no console window appears.
// Debug builds keep the console so `tracing` output is visible when run from a terminal.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    glassdock::run()
}
