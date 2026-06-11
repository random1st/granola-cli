use std::{fs, path::PathBuf};

use anyhow::{Context, Result};
use async_trait::async_trait;
use rmcp::transport::auth::{AuthError, AuthorizationManager, CredentialStore, StoredCredentials};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
};
use url::Url;

const MCP_SERVER_URL: &str = "https://mcp.granola.ai/mcp";
const CALLBACK_HTML: &str = include_str!("auth/callback.html");

fn credentials_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from(".config"))
        .join("granola-cli")
        .join("credentials.json")
}

#[derive(Clone)]
pub struct FileCredentialStore {
    path: PathBuf,
}

impl FileCredentialStore {
    pub fn new() -> Self {
        Self {
            path: credentials_path(),
        }
    }
}

fn internal(e: impl ToString) -> AuthError {
    AuthError::InternalError(e.to_string())
}

#[async_trait]
impl CredentialStore for FileCredentialStore {
    async fn load(&self) -> std::result::Result<Option<StoredCredentials>, AuthError> {
        if !self.path.exists() {
            return Ok(None);
        }
        let data = fs::read_to_string(&self.path).map_err(internal)?;
        let creds: StoredCredentials = serde_json::from_str(&data).map_err(internal)?;
        Ok(Some(creds))
    }

    async fn save(&self, credentials: StoredCredentials) -> std::result::Result<(), AuthError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(internal)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(parent, fs::Permissions::from_mode(0o700)).map_err(internal)?;
            }
        }
        let data = serde_json::to_string_pretty(&credentials).map_err(internal)?;
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options
            .open(&self.path)
            .and_then(|mut f| {
                use std::io::Write;
                f.write_all(data.as_bytes())
            })
            .map_err(internal)?;
        // mode() above only applies on create; fix up pre-existing files
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&self.path, fs::Permissions::from_mode(0o600)).map_err(internal)?;
        }
        Ok(())
    }

    async fn clear(&self) -> std::result::Result<(), AuthError> {
        if self.path.exists() {
            fs::remove_file(&self.path).map_err(internal)?;
        }
        Ok(())
    }
}

pub async fn login() -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .context("failed to bind callback listener")?;
    let port = listener.local_addr()?.port();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");

    let mut oauth_state = rmcp::transport::auth::OAuthState::new(MCP_SERVER_URL, None)
        .await
        .context("failed to initialize OAuth state")?;

    let store = FileCredentialStore::new();
    if let rmcp::transport::auth::OAuthState::Unauthorized(ref mut manager) = oauth_state {
        manager.set_credential_store(store);
    }

    oauth_state
        .start_authorization(&[], &redirect_uri, Some("granola-cli"))
        .await
        .context("failed to start authorization")?;

    let auth_url = oauth_state
        .get_authorization_url()
        .await
        .context("failed to get authorization URL")?;

    eprintln!("Opening browser for authorization...");
    eprintln!("If the browser does not open, visit:\n{auth_url}");
    let _ = open::that(&auth_url);

    let (mut stream, _) = listener
        .accept()
        .await
        .context("failed to accept connection")?;
    let (reader, mut writer) = stream.split();
    let mut buf_reader = BufReader::new(reader);
    let mut request_line = String::new();
    buf_reader
        .read_line(&mut request_line)
        .await
        .context("failed to read HTTP request")?;

    let path = request_line
        .split_whitespace()
        .nth(1)
        .unwrap_or("/")
        .to_string();

    let response_body = CALLBACK_HTML;
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        response_body.len(),
        response_body
    );
    writer
        .write_all(response.as_bytes())
        .await
        .context("failed to write callback response")?;

    let full_url = format!("http://127.0.0.1:{port}{path}");
    let parsed = Url::parse(&full_url).context("failed to parse callback URL")?;

    let mut code = String::new();
    let mut state_param = String::new();

    for (key, value) in parsed.query_pairs() {
        match key.as_ref() {
            "code" => code = value.into_owned(),
            "state" => state_param = value.into_owned(),
            _ => {}
        }
    }

    anyhow::ensure!(!code.is_empty(), "no authorization code in callback");

    oauth_state
        .handle_callback(&code, &state_param)
        .await
        .context("failed to complete authorization")?;

    println!("Logged in.");
    Ok(())
}

pub async fn logout() -> Result<()> {
    let store = FileCredentialStore::new();
    store.clear().await.map_err(|e| anyhow::anyhow!("{e}"))?;
    println!("Logged out.");
    Ok(())
}

pub async fn build_manager() -> Result<AuthorizationManager> {
    let mut manager = AuthorizationManager::new(MCP_SERVER_URL)
        .await
        .context("failed to create authorization manager")?;
    manager.set_credential_store(FileCredentialStore::new());
    let found = manager
        .initialize_from_store()
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    if !found {
        anyhow::bail!("not logged in, run `granola login`");
    }
    Ok(manager)
}
