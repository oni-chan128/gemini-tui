use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct TabStreamEvent {
    pub tab_id: u64,
    pub event: StreamEvent,
}

#[derive(Debug, Clone)]
pub enum StreamEvent {
    Delta(String),
    Tokens(u64),
    Done,
    Error(String),
}

#[derive(Debug, Clone)]
pub struct ApiMessage {
    pub role: &'static str, // "user" or "model"
    pub text: String,
}

#[derive(Serialize)]
struct GenerateRequest {
    contents: Vec<Content>,
    #[serde(skip_serializing_if = "Option::is_none", rename = "systemInstruction")]
    system_instruction: Option<Content>,
}

#[derive(Serialize)]
struct Content {
    #[serde(skip_serializing_if = "Option::is_none")]
    role: Option<&'static str>,
    parts: Vec<Part>,
}

#[derive(Serialize)]
struct Part {
    text: String,
}

#[derive(Deserialize)]
struct StreamChunk {
    candidates: Option<Vec<Candidate>>,
    #[serde(rename = "usageMetadata")]
    usage_metadata: Option<UsageMetadata>,
    error: Option<ApiError>,
}

#[derive(Deserialize)]
struct Candidate {
    content: Option<RespContent>,
}

#[derive(Deserialize)]
struct RespContent {
    parts: Option<Vec<RespPart>>,
}

#[derive(Deserialize)]
struct RespPart {
    text: Option<String>,
}

#[derive(Deserialize)]
struct UsageMetadata {
    #[serde(rename = "totalTokenCount")]
    total_token_count: Option<u64>,
}

#[derive(Deserialize)]
struct ApiError {
    message: Option<String>,
}

/// Spawn a non-blocking Gemini SSE stream tied to a specific tab.
/// The API key is passed through stdin `--config -` so it never shows in `ps`.
pub fn spawn_gemini_stream(
    tab_id: u64,
    api_key: String,
    model: String,
    system_prompt: Option<String>,
    history: Vec<ApiMessage>,
    tx: Sender<TabStreamEvent>,
    cancel: Arc<AtomicBool>,
) {
    let send = move |event: StreamEvent| {
        let _ = tx.send(TabStreamEvent { tab_id, event });
    };

    std::thread::spawn(move || {
        let contents = history
            .into_iter()
            .map(|m| Content {
                role: Some(m.role),
                parts: vec![Part { text: m.text }],
            })
            .collect();

        let system_instruction = system_prompt
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(|text| Content {
                role: None,
                parts: vec![Part { text }],
            });

        let payload = match serde_json::to_string(&GenerateRequest {
            contents,
            system_instruction,
        }) {
            Ok(p) => p,
            Err(e) => {
                send(StreamEvent::Error(format!("Failed to serialize request: {e}")));
                return;
            }
        };

        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:streamGenerateContent?alt=sse",
            model.trim()
        );

        let mut child = match Command::new("curl")
            .args([
                "-sS",
                "-N",
                "--connect-timeout",
                "10",
                "--max-time",
                "180",
                "--config",
                "-",
                "-H",
                "Content-Type: application/json",
                "--data-binary",
                &payload,
                &url,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                send(StreamEvent::Error(format!("Could not run curl: {e}")));
                return;
            }
        };

        if let Some(mut stdin) = child.stdin.take() {
            let escaped_key = api_key.replace('\\', "\\\\").replace('"', "\\\"");
            let cfg_line = format!("header = \"x-goog-api-key: {}\"\n", escaped_key);
            if let Err(e) = stdin.write_all(cfg_line.as_bytes()) {
                send(StreamEvent::Error(format!("Failed to pass auth header: {e}")));
                let _ = child.kill();
                return;
            }
        }

        let Some(stdout) = child.stdout.take() else {
            send(StreamEvent::Error("No response stream from curl".to_string()));
            let _ = child.kill();
            return;
        };

        let reader = BufReader::new(stdout);
        let mut raw_error_buf = String::new();
        let mut saw_sse_data = false;

        for line_res in reader.lines() {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                send(StreamEvent::Done);
                return;
            }
            let line = match line_res {
                Ok(l) => l,
                Err(e) => {
                    send(StreamEvent::Error(format!("Stream read error: {e}")));
                    break;
                }
            };

            if let Some(json_str) = line.strip_prefix("data: ") {
                saw_sse_data = true;
                if json_str == "[DONE]" {
                    continue;
                }
                if let Ok(chunk) = serde_json::from_str::<StreamChunk>(json_str) {
                    if let Some(err) = chunk.error {
                        let msg = err.message.unwrap_or_else(|| "Gemini API error".to_string());
                        send(StreamEvent::Error(msg));
                        let _ = child.wait();
                        return;
                    }
                    if let Some(cands) = chunk.candidates {
                        for cand in cands {
                            if let Some(parts) = cand.content.and_then(|c| c.parts) {
                                for p in parts {
                                    if let Some(t) = p.text {
                                        if !t.is_empty() {
                                            send(StreamEvent::Delta(t));
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if let Some(tok) = chunk.usage_metadata.and_then(|u| u.total_token_count) {
                        send(StreamEvent::Tokens(tok));
                    }
                }
            } else if !saw_sse_data && !line.trim().is_empty() && raw_error_buf.len() < 4096 {
                raw_error_buf.push_str(&line);
                raw_error_buf.push('\n');
            }
        }

        let status = child.wait();
        if !saw_sse_data {
            if let Ok(chunk) = serde_json::from_str::<StreamChunk>(&raw_error_buf) {
                if let Some(msg) = chunk.error.and_then(|e| e.message) {
                    send(StreamEvent::Error(msg));
                    return;
                }
            }
            if !raw_error_buf.trim().is_empty() {
                send(StreamEvent::Error(raw_error_buf.trim().to_string()));
                return;
            }
            if let Ok(s) = status {
                if !s.success() {
                    send(StreamEvent::Error(format!(
                        "Request failed (exit code {:?}). Check your network or API key.",
                        s.code()
                    )));
                    return;
                }
            }
        }

        send(StreamEvent::Done);
    });
}

/// Instant preview responder when no API key is configured yet.
pub fn spawn_demo_stream(
    tab_id: u64,
    prompt: String,
    model: String,
    tx: Sender<TabStreamEvent>,
    cancel: Arc<AtomicBool>,
) {
    std::thread::spawn(move || {
        let reply = format!(
            "## Gemini × opencode Preview\n\n\
You asked: *\"{prompt}\"*\n\n\
Running in **demo mode** (no API key configured). To switch `{model}` to live streaming:\n\n\
- Run `/key YOUR_GEMINI_API_KEY` right here (masked input, saved with `0600` perms)\n\
- Or export `GEMINI_API_KEY` in your shell before launching\n\n\
```rust\n\
// Fast native startup — independent streaming per tab\n\
fn greet(tab: &str) -> String {{\n\
    format!(\"Ready in {{tab}} ✦\")\n\
}}\n\
```\n\n\
> Try `Ctrl+T` to open another tab, `Ctrl+X` to close (`Ctrl+Z` restores it), or `/theme` to cycle themes."
        );

        let chars: Vec<char> = reply.chars().collect();
        let mut idx = 0;
        let mut count = 0u64;
        while idx < chars.len() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let end = (idx + 6).min(chars.len());
            let chunk: String = chars[idx..end].iter().collect();
            let _ = tx.send(TabStreamEvent {
                tab_id,
                event: StreamEvent::Delta(chunk),
            });
            count += 1;
            if count % 6 == 0 {
                let _ = tx.send(TabStreamEvent {
                    tab_id,
                    event: StreamEvent::Tokens((end / 4) as u64 + 18),
                });
            }
            idx = end;
            std::thread::sleep(Duration::from_millis(14));
        }
        let _ = tx.send(TabStreamEvent {
            tab_id,
            event: StreamEvent::Done,
        });
    });
}
