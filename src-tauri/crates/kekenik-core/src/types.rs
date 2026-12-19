use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileDef {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub command: String,
    #[serde(default)] pub args: Vec<String>,
    #[serde(default)] pub cwd: Option<String>,
    #[serde(default)] pub env: Option<HashMap<String, String>>,
    #[serde(default)] pub icon: Option<String>,
    #[serde(default)] pub color: Option<String>,
    #[serde(default)] pub detected: bool,
    #[serde(default)] pub accent: Option<String>,
    #[serde(default)] pub theme_id: Option<String>,
    #[serde(default)] pub font_size: Option<u32>,
    #[serde(default)] pub hidden: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpawnOptions {
    pub profile_id: String,
    #[serde(default)] pub cwd: Option<String>,
    pub cols: u16,
    pub rows: u16,
    #[serde(default)] pub env: Option<HashMap<String, String>>,
    #[serde(default)] pub profile: Option<ProfileDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitFileChange {
    pub path: String,
    #[serde(default)] pub orig_path: Option<String>,
    pub index: String,
    pub worktree: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitStatus {
    pub root: String,
    pub branch: Option<String>,
    #[serde(default)] pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub detached: bool,
    pub staged: Vec<GitFileChange>,
    pub unstaged: Vec<GitFileChange>,
    pub untracked: Vec<GitFileChange>,
    pub conflicted: Vec<GitFileChange>,
    pub stash_count: usize,
    #[serde(default)] pub operation: Option<String>,
    #[serde(default)] pub head: Option<String>,
    #[serde(default)] pub truncated: Option<usize>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitStatusOptions {
    #[serde(default)] pub untracked: Option<String>,
    #[serde(default)] pub limit: Option<usize>,
    #[serde(default)] pub ignore_submodules: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitLogOptions { #[serde(default)] pub all: Option<bool> }
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitDiffOptions { #[serde(default)] pub context: Option<u32> }
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitCheckoutOptions { #[serde(default)] pub create: Option<bool> }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitBranchInfo {
    pub name: String,
    pub current: bool,
    pub remote: bool,
    #[serde(default)] pub upstream: Option<String>,
    #[serde(default)] pub ahead: Option<u32>,
    #[serde(default)] pub behind: Option<u32>,
    #[serde(default)] pub subject: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitLogEntry {
    pub hash: String,
    pub short: String,
    pub parents: Vec<String>,
    pub refs: Vec<String>,
    pub author: String,
    #[serde(default)] pub email: Option<String>,
    pub date: String,
    pub subject: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenRequest {
    #[serde(default)] pub cwd: Option<String>,
    #[serde(default)] pub profile_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct GitConfig {
    pub executable_path: String,
    pub max_files: Option<usize>,
    pub ignore_submodules: bool,
}
impl Default for GitConfig {
    fn default() -> Self { Self { executable_path: String::new(), max_files: None, ignore_submodules: false } }
}
