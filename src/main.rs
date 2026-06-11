mod auth;
mod mcp;

use anyhow::Result;
use clap::{Parser, Subcommand};
use serde_json::json;

#[derive(Parser)]
#[command(name = "granola", about = "CLI client for Granola MCP server")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Authenticate with Granola
    Login,
    /// Remove stored credentials
    Logout,
    /// List available MCP tools
    Tools {
        #[arg(long)]
        json: bool,
    },
    /// Call an MCP tool by name
    Call {
        tool: String,
        #[arg(long, default_value = "{}")]
        json: String,
    },
    /// List meetings
    Meetings {
        #[arg(long)]
        range: Option<String>,
        #[arg(long)]
        folder: Option<String>,
    },
    /// Get meetings by ID
    Get {
        #[arg(required = true)]
        meeting_ids: Vec<String>,
    },
    /// Get transcript for a meeting
    Transcript {
        meeting_id: String,
    },
    /// Query meetings
    Query {
        text: String,
    },
    /// List meeting folders
    Folders,
    /// Get account info
    Whoami,
}

#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

async fn run() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Login => auth::login().await?,
        Command::Logout => auth::logout().await?,
        Command::Tools { json: as_json } => {
            let client = mcp::connect().await?;
            let tools = client.peer().list_all_tools().await?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&tools)?);
            } else {
                for tool in tools {
                    println!(
                        "{} — {}",
                        tool.name,
                        tool.description.as_deref().unwrap_or("")
                    );
                }
            }
        }
        Command::Call { tool, json } => {
            let args: serde_json::Value = serde_json::from_str(&json)
                .map_err(|e| anyhow::anyhow!("invalid JSON args: {e}"))?;
            let client = mcp::connect().await?;
            mcp::call_tool_json(&client, &tool, args).await?;
        }
        Command::Meetings { range, folder } => {
            let mut args = serde_json::Map::new();
            if let Some(r) = range {
                args.insert("time_range".into(), json!(r));
            }
            if let Some(f) = folder {
                args.insert("folder_id".into(), json!(f));
            }
            let client = mcp::connect().await?;
            mcp::call_tool_json(&client, "list_meetings", json!(args)).await?;
        }
        Command::Get { meeting_ids } => {
            let client = mcp::connect().await?;
            mcp::call_tool_json(
                &client,
                "get_meetings",
                json!({ "meeting_ids": meeting_ids }),
            )
            .await?;
        }
        Command::Transcript { meeting_id } => {
            let client = mcp::connect().await?;
            mcp::call_tool_json(
                &client,
                "get_meeting_transcript",
                json!({ "meeting_id": meeting_id }),
            )
            .await?;
        }
        Command::Query { text } => {
            let client = mcp::connect().await?;
            mcp::call_tool_json(
                &client,
                "query_granola_meetings",
                json!({ "query": text }),
            )
            .await?;
        }
        Command::Folders => {
            let client = mcp::connect().await?;
            mcp::call_tool_json(&client, "list_meeting_folders", json!({})).await?;
        }
        Command::Whoami => {
            let client = mcp::connect().await?;
            mcp::call_tool_json(&client, "get_account_info", json!({})).await?;
        }
    }
    Ok(())
}
