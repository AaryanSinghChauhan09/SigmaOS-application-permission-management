#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-application-permission-management: Flatpak permission
//! management via `flatpak permission-*`.
//!
//! Real implementation over `flatpak` (`SIGMAOS_FLATPAK`
//! overridable): list permission tables and entries, show an app's
//! permissions, set/unset permissions via `flatpak permission-set`
//! and `flatpak override`. Fail-fast on backend errors.

use std::fmt;
use std::path::PathBuf;
use std::process::Command;

#[derive(Debug)]
pub enum PermError {
    BackendNotFound,
    BackendFailed { args: Vec<String>, stderr: String },
    Parse(String),
    UnknownTable(String),
}

impl fmt::Display for PermError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BackendNotFound => write!(f, "flatpak not found"),
            Self::BackendFailed { args, stderr } => {
                write!(f, "flatpak {} failed: {}", args.join(" "), stderr.trim())
            }
            Self::Parse(m) => write!(f, "flatpak output parse error: {m}"),
            Self::UnknownTable(t) => write!(f, "unknown permission table: {t}"),
        }
    }
}

impl std::error::Error for PermError {}

/// Standard Flatpak permission tables.
pub const TABLES: &[&str] = &["table", "devices", "filesystems", "network", "system"];

/// One permission entry row from `flatpak permission-list <table>`.
#[derive(Debug, Clone)]
pub struct Permission {
    /// First column (e.g. "bluetooth", "camera", "filesystem home").
    pub id: String,
    /// Remaining columns (app id, talk name, devices, ...).
    pub fields: Vec<String>,
    /// Raw line for fidelity.
    pub raw: String,
}

/// Flatpak backend.
pub struct PermissionManager {
    bin: PathBuf,
}

impl PermissionManager {
    /// `$SIGMAOS_FLATPAK` override, else `flatpak` on PATH.
    pub fn new() -> Self {
        let bin = std::env::var_os("SIGMAOS_FLATPAK")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("flatpak"));
        Self { bin }
    }

    fn run(&self, args: &[&str]) -> Result<String, PermError> {
        let out = Command::new(&self.bin)
            .args(args)
            .output()
            .map_err(|_| PermError::BackendNotFound)?;
        if !out.status.success() {
            return Err(PermError::BackendFailed {
                args: args.iter().map(|s| s.to_string()).collect(),
                stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            });
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn valid_table(table: &str) -> Result<(), PermError> {
        if TABLES.contains(&table) {
            Ok(())
        } else {
            Err(PermError::UnknownTable(table.to_string()))
        }
    }

    /// `flatpak permission-list` — all tables' entries.
    pub fn list_all(&self) -> Result<Vec<(String, Vec<Permission>)>, PermError> {
        let mut out = Vec::new();
        for table in TABLES {
            let entries = self.list(table)?;
            if !entries.is_empty() {
                out.push((table.to_string(), entries));
            }
        }
        Ok(out)
    }

    /// `flatpak permission-list <table>` — entries for one table.
    pub fn list(&self, table: &str) -> Result<Vec<Permission>, PermError> {
        Self::valid_table(table)?;
        let text = self.run(&["permission-list", table])?;
        Ok(parse_permission_list(&text))
    }

    /// `flatpak permission-show <app-id>` — all permissions for an app.
    pub fn show(&self, app_id: &str) -> Result<String, PermError> {
        self.run(&["permission-show", app_id])
    }

    /// `flatpak permission-set <table> <id> <app> [values...]`.
    /// Empty `values` resets the permission to default.
    pub fn set(
        &self,
        table: &str,
        id: &str,
        app_id: &str,
        values: &[String],
    ) -> Result<(), PermError> {
        Self::valid_table(table)?;
        let mut args = vec![
            "permission-set".to_string(),
            table.to_string(),
            id.to_string(),
            app_id.to_string(),
        ];
        args.extend(values.iter().cloned());
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        self.run(&refs).map(|_| ())
    }

    /// Remove an override for an app: `flatpak override --user --reset <app>`.
    pub fn reset(&self, app_id: &str) -> Result<(), PermError> {
        self.run(&["override", "--user", "--reset", app_id])
            .map(|_| ())
    }

    /// `flatpak list --app` — installed flatpak apps.
    pub fn apps(&self) -> Result<Vec<String>, PermError> {
        let text = self.run(&["list", "--app", "--columns=application"])?;
        Ok(text
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty() && !l.starts_with("Application"))
            .collect())
    }
}

impl Default for PermissionManager {
    fn default() -> Self {
        Self::new()
    }
}

/// Parse `flatpak permission-list` tabular output.
/// Header row contains column names; data rows are whitespace/tab
/// separated with the first field being the permission id.
pub fn parse_permission_list(text: &str) -> Vec<Permission> {
    let mut perms = Vec::new();
    let mut lines = text.lines().peekable();
    // Skip header if present.
    if let Some(first) = lines.peek() {
        if first.to_lowercase().contains("id") || first.contains('\t') && first.contains("APP") {
            lines.next();
        }
    }
    for line in lines {
        let t = line.trim_end();
        if t.trim().is_empty() {
            continue;
        }
        // Fields are tab-separated in flatpak output.
        let fields: Vec<String> = t
            .split('\t')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if fields.is_empty() {
            continue;
        }
        // Some flatpak versions space-separate; fall back to 2+ spaces.
        let fields = if fields.len() == 1 && t.contains("  ") {
            t.split_whitespace()
                .map(|s| s.to_string())
                .collect::<Vec<_>>()
        } else {
            fields
        };
        perms.push(Permission {
            id: fields[0].clone(),
            fields: fields[1..].to_vec(),
            raw: t.to_string(),
        });
    }
    perms
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_permission_list() {
        let text =
            "ID\tAPP\tTALK_NAME\nbluetooth\torg.foo.Bar\tbluetoothd\ncamera\torg.foo.Bar\t-\n";
        let perms = parse_permission_list(text);
        assert_eq!(perms.len(), 2);
        assert_eq!(perms[0].id, "bluetooth");
        assert_eq!(perms[0].fields[0], "org.foo.Bar");
        assert_eq!(perms[1].fields[1], "-");
    }

    #[test]
    fn test_parse_no_header() {
        let text = "filesystem\thost\nnetwork\thost\n";
        let perms = parse_permission_list(text);
        assert_eq!(perms.len(), 2);
        assert_eq!(perms[0].id, "filesystem");
    }

    #[test]
    fn test_unknown_table_rejected() {
        let m = PermissionManager::new();
        assert!(matches!(m.list("bogus"), Err(PermError::UnknownTable(_))));
    }

    #[test]
    fn test_backend_missing() {
        std::env::set_var("SIGMAOS_FLATPAK", "/nonexistent/flatpak");
        let m = PermissionManager::new();
        assert!(matches!(m.list("table"), Err(PermError::BackendNotFound)));
        std::env::remove_var("SIGMAOS_FLATPAK");
    }
}
