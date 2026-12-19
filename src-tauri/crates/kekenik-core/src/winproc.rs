//! Small process helpers shared by git / profile detection / taskkill.
use std::process::Command;

/// `CREATE_NO_WINDOW`: never flash a console window when the GUI app spawns a console tool.
pub fn no_window(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}
