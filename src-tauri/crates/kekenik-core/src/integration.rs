//! Shell-integration scripts, embedded in the binary and (re)written to `<data>/shell-integration/` before a shell starts.
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Bump together with the `kekenik-script-version` header of the three scripts: an installed copy with another version is replaced.
pub const SCRIPT_VERSION: u32 = 3;

const PS1: &str = include_str!("../../../../shell-integration/kekenik.ps1");
const BASH: &str = include_str!("../../../../shell-integration/kekenik.bash");
const BASHRC: &str = include_str!("../../../../shell-integration/kekenik-bashrc.sh");

/// `PROMPT` value for cmd.exe (see shell-integration/kekenik-cmd.txt).
pub const CMD_PROMPT: &str = r"$E]133;D$E\$E]9;9;$P$E\$E]133;A$E\$P$G$E]133;B$E\";

#[derive(Debug, Clone)]
pub struct IntegrationPaths {
    pub dir: PathBuf,
    pub ps1: String,
    pub bash: String,
    pub bashrc: String,
}

impl IntegrationPaths {
    /// Paths as understood by Git Bash / MSYS bash (`C:/Users/x/…`).
    pub fn forward(p: &str) -> String {
        p.replace('\\', "/")
    }
}

fn write_if_changed(path: &Path, content: &str) -> io::Result<()> {
    if fs::read_to_string(path).map(|c| c == content).unwrap_or(false) {
        return Ok(());
    }
    fs::write(path, content)
}

/// Extracts the scripts (only rewriting files whose content changed).
pub fn install(dir: &Path) -> io::Result<IntegrationPaths> {
    fs::create_dir_all(dir)?;
    let ps1 = dir.join("kekenik.ps1");
    let bash = dir.join("kekenik.bash");
    let bashrc = dir.join("kekenik-bashrc.sh");
    write_if_changed(&ps1, PS1)?;
    write_if_changed(&bash, BASH)?;
    write_if_changed(&bashrc, BASHRC)?;
    write_if_changed(&dir.join(".script-version"), &SCRIPT_VERSION.to_string())?;
    Ok(IntegrationPaths {
        dir: dir.to_path_buf(),
        ps1: ps1.to_string_lossy().into_owned(),
        bash: bash.to_string_lossy().into_owned(),
        bashrc: bashrc.to_string_lossy().into_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_carry_the_current_version() {
        let marker = format!("kekenik-script-version: {SCRIPT_VERSION}");
        for (name, text) in [("ps1", PS1), ("bash", BASH), ("bashrc", BASHRC)] {
            assert!(text.lines().take(3).any(|l| l.contains(&marker)), "{name} must declare {marker}");
        }
    }

    #[test]
    fn changed_scripts_are_rewritten() {
        let dir = std::env::temp_dir().join(format!("kekenik-int-old-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("kekenik.ps1"), "# old broken script").unwrap();
        let p = install(&dir).unwrap();
        assert_eq!(fs::read_to_string(&p.ps1).unwrap(), PS1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn scripts_are_embedded_and_installable() {
        assert!(PS1.contains("OSC") || PS1.contains("133"));
        assert!(BASH.contains("__kekenik_precmd"));
        let dir = std::env::temp_dir().join(format!("kekenik-int-{}", std::process::id()));
        let p = install(&dir).unwrap();
        assert!(Path::new(&p.ps1).is_file() && Path::new(&p.bashrc).is_file());
        install(&dir).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }
}
