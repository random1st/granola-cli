use anyhow::{Context, Result};
use rmcp::{
    model::{CallToolRequestParams, ClientInfo},
    transport::{
        auth::AuthClient, streamable_http_client::StreamableHttpClientTransportConfig,
        StreamableHttpClientTransport,
    },
    ServiceExt,
};
use serde_json::Value;

const MCP_SERVER_URL: &str = "https://mcp.granola.ai/mcp";

pub async fn connect(
) -> Result<rmcp::service::RunningService<rmcp::service::RoleClient, rmcp::model::ClientInfo>> {
    let manager = crate::auth::build_manager().await?;
    let client = AuthClient::new(reqwest::Client::default(), manager);
    let transport = StreamableHttpClientTransport::with_client(
        client,
        StreamableHttpClientTransportConfig::with_uri(MCP_SERVER_URL),
    );
    let service = ClientInfo::default()
        .serve(transport)
        .await
        .context("failed to connect to Granola MCP server")?;
    Ok(service)
}

pub async fn call_tool_json(
    client: &rmcp::service::RunningService<rmcp::service::RoleClient, rmcp::model::ClientInfo>,
    name: &str,
    args: Value,
) -> Result<()> {
    let args_obj = args.as_object().cloned().unwrap_or_default();

    let result = client
        .peer()
        .call_tool(CallToolRequestParams::new(name.to_owned()).with_arguments(args_obj))
        .await
        .context("tool call failed")?;

    let is_error = result.is_error.unwrap_or(false);

    if result.content.is_empty() {
        if let Some(structured) = result.structured_content {
            println!("{}", serde_json::to_string_pretty(&structured)?);
        }
        anyhow::ensure!(!is_error, "tool reported an error (see output above)");
        return Ok(());
    }

    for item in &result.content {
        use rmcp::model::RawContent;
        match &item.raw {
            RawContent::Text(t) => match serde_json::from_str::<Value>(&t.text) {
                Ok(v) => println!("{}", serde_json::to_string_pretty(&v)?),
                Err(_) => println!("{}", t.text),
            },
            _ => {
                println!("{}", serde_json::to_string_pretty(item)?);
            }
        }
    }
    anyhow::ensure!(!is_error, "tool reported an error (see output above)");
    Ok(())
}
