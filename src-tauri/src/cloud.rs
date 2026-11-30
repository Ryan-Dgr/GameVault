use reqwest::{Client, Method, StatusCode, Url};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{fs, net::Ipv4Addr, path::PathBuf, time::Duration};

const INVALID_ORIGIN: &str = "Enter the HTTPS Tailscale Serve URL for your GameVault Cloud server.";
const MAX_RESPONSE: usize = 4096;
const POWER_UNKNOWN: &str =
    "Power request delivery is unknown. Refresh status before trying again.";

#[derive(Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Reachability {
    Reachable,
    Unreachable,
}

#[derive(Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CloudStatus {
    api_version: u16,
    device_name: String,
    pc: Reachability,
    agent_online: bool,
    sunshine: Reachability,
    moonlight_host: String,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum CloudPowerAction {
    Wake,
    Shutdown,
}

#[derive(Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum CloudPowerResult {
    WakeSent,
    ShutdownQueued,
}

#[derive(Deserialize)]
struct PowerReply {
    result: CloudPowerResult,
}

#[derive(Deserialize)]
struct ErrorReply {
    error: String,
}

pub(crate) fn origin(value: &str) -> Result<Url, String> {
    let value = value.trim();
    let authority = value.strip_prefix("https://").ok_or(INVALID_ORIGIN)?;
    let authority = authority.strip_suffix('/').unwrap_or(authority);
    if value.len() > 275
        || !authority
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b".-:".contains(&b))
    {
        return Err(INVALID_ORIGIN.into());
    }
    let url = Url::parse(value).map_err(|_| INVALID_ORIGIN)?;
    let labels: Vec<_> = url.host_str().unwrap_or_default().split('.').collect();
    if labels.len() != 4
        || labels[2..] != ["ts", "net"]
        || labels.iter().any(|label| {
            label.is_empty() || label.len() > 63 || label.starts_with('-') || label.ends_with('-')
        })
        || url.port() == Some(0)
    {
        return Err(INVALID_ORIGIN.into());
    }
    Ok(url)
}

fn config_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(crate::persistence::data_path(app)?.with_file_name("cloud-origin.json"))
}

async fn parse_response<T: DeserializeOwned>(mut response: reqwest::Response) -> Result<T, String> {
    let mut content = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "Could not read the GameVault Cloud response.")?
    {
        if chunk.len() > MAX_RESPONSE - content.len() {
            return Err("The GameVault Cloud response was too large.".into());
        }
        content.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&content).map_err(|_| "Unexpected GameVault Cloud response.".into())
}

async fn request<T: DeserializeOwned>(
    origin: &Url,
    token: &str,
    method: Method,
    route: &'static str,
    expected: StatusCode,
) -> Result<T, String> {
    let token = token.trim();
    if token.len() != 64
        || !token
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err("Enter the 64-character Cloud operator token.".into());
    }
    let is_power = method == Method::POST;
    let client = Client::builder()
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .connect_timeout(Duration::from_secs(4))
        .timeout(Duration::from_secs(7))
        .build()
        .map_err(|_| "Could not initialize the GameVault Cloud client.")?;
    let mut request = client
        .request(method, origin.join(route).map_err(|_| INVALID_ORIGIN)?)
        .bearer_auth(token);
    if is_power {
        request = request.header("Idempotency-Key", uuid::Uuid::new_v4().to_string());
    }
    let response = request.send().await.map_err(|_| {
        if is_power {
            POWER_UNKNOWN
        } else {
            "Could not connect to GameVault Cloud. Check Tailscale and the server URL."
        }
    })?;
    match response.status() {
        status if status == expected => parse_response(response).await.map_err(|error| {
            if is_power {
                POWER_UNKNOWN.into()
            } else {
                error
            }
        }),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            Err("GameVault Cloud rejected the operator token.".into())
        }
        StatusCode::TOO_MANY_REQUESTS => Err("Wait 30 seconds between power actions.".into()),
        StatusCode::CONFLICT if is_power => {
            let error = parse_response::<ErrorReply>(response)
                .await
                .map_err(|_| POWER_UNKNOWN)?;
            Err(match error.error.as_str() {
                "agentUnreachable" => "The Windows agent is unreachable.",
                "alreadyOnline" => "The Windows agent is already online.",
                _ => "GameVault Cloud could not accept this power request.",
            }
            .into())
        }
        StatusCode::SERVICE_UNAVAILABLE if route == "/v1/power/wake" => {
            let error = parse_response::<ErrorReply>(response)
                .await
                .map_err(|_| POWER_UNKNOWN)?;
            if error.error == "wakeFailed" {
                Err("The server could not send the Wake-on-LAN packet.".into())
            } else {
                Err(POWER_UNKNOWN.into())
            }
        }
        _ if is_power => Err(POWER_UNKNOWN.into()),
        _ => Err("Unexpected GameVault Cloud response. Check the server version.".into()),
    }
}

async fn status(origin: &Url, token: &str) -> Result<CloudStatus, String> {
    let response: CloudStatus =
        request(origin, token, Method::GET, "/v1/status", StatusCode::OK).await?;
    let tailnet_host = response
        .moonlight_host
        .parse::<Ipv4Addr>()
        .is_ok_and(|ip| matches!(ip.octets(), [100, 64..=127, _, _]));
    if response.api_version != 1
        || !tailnet_host
        || !(1..=80).contains(&response.device_name.encode_utf16().count())
    {
        return Err("The server returned incompatible Cloud settings.".into());
    }
    Ok(response)
}

#[tauri::command(async)]
pub fn get_cloud_origin(app: tauri::AppHandle) -> Result<Option<String>, String> {
    match fs::read(config_path(&app)?) {
        Ok(bytes) => {
            let value: String =
                serde_json::from_slice(&bytes).map_err(|_| "Saved Cloud server URL is invalid.")?;
            Ok(Some(origin(&value)?.origin().ascii_serialization()))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err("Could not read the saved Cloud server URL.".into()),
    }
}

#[tauri::command]
pub async fn cloud_connect(
    app: tauri::AppHandle,
    server: String,
    token: String,
) -> Result<CloudStatus, String> {
    let server = origin(&server)?;
    let result = status(&server, &token).await?;
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = serde_json::to_vec(&server.origin().ascii_serialization())
            .map_err(|e| e.to_string())?;
        crate::persistence::atomic_write(&config_path(&app)?, &bytes)?;
        Ok(result)
    })
    .await
    .map_err(|_| "GameVault Cloud request could not finish.")?
}

#[tauri::command]
pub async fn cloud_status(server: String, token: String) -> Result<CloudStatus, String> {
    status(&origin(&server)?, &token).await
}

#[tauri::command]
pub async fn cloud_power(
    server: String,
    token: String,
    action: CloudPowerAction,
) -> Result<CloudPowerResult, String> {
    let route = match action {
        CloudPowerAction::Wake => "/v1/power/wake",
        CloudPowerAction::Shutdown => "/v1/power/shutdown",
    };
    let reply: PowerReply = request(
        &origin(&server)?,
        &token,
        Method::POST,
        route,
        StatusCode::ACCEPTED,
    )
    .await?;
    match (&action, &reply.result) {
        (CloudPowerAction::Wake, CloudPowerResult::WakeSent)
        | (CloudPowerAction::Shutdown, CloudPowerResult::ShutdownQueued) => Ok(reply.result),
        _ => Err(POWER_UNKNOWN.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_accepts_tailscale_https_origins() {
        for valid in [
            "https://omen.tail42.ts.net",
            "https://omen.tail42.ts.net:8443/",
        ] {
            assert!(origin(valid).is_ok(), "{valid}");
        }
        for invalid in [
            "http://omen.tail42.ts.net",
            "https://omen.tail42.ts.net@evil.test",
            "https://evil.test/omen.tail42.ts.net",
            "https://omen.tail42.ts.net.evil.test",
            "https://omen.tail42.ts.net/path",
            "https://omen.tail42.ts.net?",
            "https://omen.tail42.ts.net//",
            "https://omen.tail42.ts.net/%2e%2e",
            "https://omen.tail42.ts.net\\",
            "https://omen.tail42.ts.net:0",
        ] {
            assert!(origin(invalid).is_err(), "{invalid}");
        }
    }
}
