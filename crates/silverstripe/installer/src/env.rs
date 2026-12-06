//! The project's .env (the same variables as .env.example of silverstripe/installer, filled in)

use std::path::Path;

/// The settings written to `.env`.
#[derive(Debug, Clone)]
pub struct EnvOptions {
    /// `SS_DATABASE_SERVER`.
    pub db_host: String,
    /// `SS_DATABASE_PORT`.
    pub db_port: u16,
    /// `SS_DATABASE_USERNAME`.
    pub db_user: String,
    /// `SS_DATABASE_PASSWORD`.
    pub db_password: String,
    /// `SS_DATABASE_NAME` (empty when `None`).
    pub db_name: Option<String>,
    /// `SS_DEFAULT_ADMIN_USERNAME`.
    pub admin_username: String,
    /// `SS_DEFAULT_ADMIN_PASSWORD` (empty when `None`).
    pub admin_password: Option<String>,
    /// `SS_ENVIRONMENT_TYPE` (`dev`, `test` or `live`).
    pub env_type: String,
}

impl Default for EnvOptions {
    fn default() -> Self {
        EnvOptions {
            db_host: "127.0.0.1".into(),
            db_port: 3306,
            db_user: "root".into(),
            db_password: String::new(),
            db_name: None,
            admin_username: "admin".into(),
            admin_password: None,
            env_type: "dev".into(),
        }
    }
}

/// `my-site` → `ss_my_site`
pub fn database_name_for(dir: &Path) -> String {
    let name = dir.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut s: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    s = s.trim_matches('_').to_string();
    if s.is_empty() {
        s = "silverstripe".into();
    }
    format!("ss_{s}")
}

/// 16 characters from /dev/urandom (the time as a fallback)
pub fn random_password() -> String {
    const ALPHABET: &[u8] = b"abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut bytes = [0u8; 16];
    let ok = std::fs::File::open("/dev/urandom").and_then(|mut f| std::io::Read::read_exact(&mut f, &mut bytes)).is_ok();
    if !ok {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = (t >> ((i % 8) * 8)) as u8 ^ (i as u8).wrapping_mul(97);
        }
    }
    bytes.iter().map(|b| ALPHABET[*b as usize % ALPHABET.len()] as char).collect()
}

/// A value in double quotes as .env.example writes them
fn quote(v: &str) -> String {
    format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The contents of `.env` for the options.
pub fn render(o: &EnvOptions) -> String {
    format!(
        "# For a complete list of core environment variables see
# https://docs.silverstripe.org/en/getting_started/environment_management/#core-environment-variables

# DB credentials
SS_DATABASE_CLASS=\"MySQLDatabase\"
SS_DATABASE_SERVER={}
SS_DATABASE_PORT={}
SS_DATABASE_USERNAME={}
SS_DATABASE_PASSWORD={}
SS_DATABASE_NAME={}

# WARNING: in a live environment, change this to \"live\" instead of dev
SS_ENVIRONMENT_TYPE={}

# The first administrator (created by `ss-rust sake db:build`, log in at /admin)
SS_DEFAULT_ADMIN_USERNAME={}
SS_DEFAULT_ADMIN_PASSWORD={}
",
        quote(&o.db_host),
        quote(&o.db_port.to_string()),
        quote(&o.db_user),
        quote(&o.db_password),
        quote(o.db_name.as_deref().unwrap_or_default()),
        quote(&o.env_type),
        quote(&o.admin_username),
        quote(o.admin_password.as_deref().unwrap_or_default()),
    )
}

/// Writes `.env` into the project folder.
pub fn write_env(base: &Path, o: &EnvOptions) -> Result<(), String> {
    let path = base.join(".env");
    std::fs::write(&path, render(o)).map_err(|e| format!("{}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn names() {
        assert_eq!(super::database_name_for(std::path::Path::new("/x/My-Site")), "ss_my_site");
        assert_eq!(super::random_password().len(), 16);
    }
}
