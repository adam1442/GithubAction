//! Minimal command-line parsing. A full parser crate is deliberately avoided to keep the binary
//! small; GlassDock only needs a handful of flags.

/// Parsed command-line options.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CliArgs {
    /// `--settings`: open the settings window at startup.
    pub open_settings: bool,
    /// `--remove-startup`: delete the per-user Windows startup entry and exit (used by uninstallers).
    pub remove_startup: bool,
    /// `--help` / `-h`.
    pub show_help: bool,
    /// `--version` / `-V`.
    pub show_version: bool,
    /// Arguments that were not recognised (logged, never fatal).
    pub unknown: Vec<String>,
}

impl CliArgs {
    /// Parses arguments **excluding** the program name.
    pub fn parse<I: IntoIterator<Item = String>>(args: I) -> Self {
        let mut parsed = Self::default();
        for arg in args {
            match arg.as_str() {
                "--settings" => parsed.open_settings = true,
                "--remove-startup" => parsed.remove_startup = true,
                "--help" | "-h" => parsed.show_help = true,
                "--version" | "-V" => parsed.show_version = true,
                _ => parsed.unknown.push(arg),
            }
        }
        parsed
    }

    /// Help text for `--help`.
    pub const HELP: &'static str = "GlassDock - floating application dock\n\n\
        USAGE: glassdock [OPTIONS]\n\n\
        OPTIONS:\n  --settings        Open the settings window at startup\n  \
        --remove-startup  Remove the Windows startup entry and exit (for uninstallers)\n  \
        -h, --help   Print this help\n  -V, --version Print the version\n\n\
        Create a file named `portable.flag` next to the executable to enable portable mode.";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_known_and_unknown_flags() {
        let args =
            CliArgs::parse(["--settings", "-V", "--bogus", "--remove-startup"].map(String::from));
        assert!(args.remove_startup);
        assert!(args.open_settings && args.show_version && !args.show_help);
        assert_eq!(args.unknown, vec!["--bogus".to_string()]);
    }
}
