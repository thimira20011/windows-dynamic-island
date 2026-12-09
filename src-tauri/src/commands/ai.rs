//! Local BYOK AI Chat IPC commands with DPAPI-encrypted key storage, same-origin key protection,
//! and monotonic stream generation guards.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use island_core::{
    AiMessage, AiProviderConfig, AiStreamEvent, AiThread, ChatRequestMessage, IslandStore,
    StoredAiConfig, extract_url_origin, resolve_chat_completions_url, stream_openai_chat,
    test_openai_connection,
};
use tauri::{AppHandle, Emitter, State};

use crate::crypto;
use crate::state::AppState;

const AI_CONFIG_KEY: &str = "ai_provider_config";

fn load_stored_ai_config(store: &IslandStore) -> StoredAiConfig {
    store
        .get_kv_raw(AI_CONFIG_KEY)
        .ok()
        .flatten()
        .and_then(|(json, _)| serde_json::from_str::<StoredAiConfig>(&json).ok())
        .unwrap_or_default()
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn get_ai_config(state: State<'_, AppState>) -> Result<AiProviderConfig, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?;
    Ok(load_stored_ai_config(&store).to_public())
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn save_ai_config(
    base_url: String,
    model: String,
    system_prompt: String,
    new_api_key: Option<String>,
    clear_api_key: bool,
    state: State<'_, AppState>,
) -> Result<AiProviderConfig, String> {
    let _ = resolve_chat_completions_url(&base_url).map_err(|e| e.to_string())?;
    let store = state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?;
    let mut cfg = load_stored_ai_config(&store);
    cfg.base_url = base_url.trim().to_owned();
    cfg.model = model.trim().to_owned();
    cfg.system_prompt = system_prompt.trim().to_owned();

    if clear_api_key {
        cfg.encrypted_api_key = None;
    } else if let Some(raw_key) = new_api_key.map(|s| s.trim().to_owned())
        && !raw_key.is_empty()
    {
        cfg.encrypted_api_key = Some(crypto::encrypt_secret(&raw_key)?);
    }

    let json = serde_json::to_string(&cfg).map_err(|e| e.to_string())?;
    store
        .set_kv_raw(AI_CONFIG_KEY, &json)
        .map_err(|e| e.to_string())?;
    Ok(cfg.to_public())
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn list_ai_threads(state: State<'_, AppState>) -> Result<Vec<AiThread>, String> {
    state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?
        .list_ai_threads()
        .map_err(|e| e.to_string())
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn create_ai_thread(title: String, state: State<'_, AppState>) -> Result<AiThread, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?;
    let model = load_stored_ai_config(&store).model;
    store
        .create_ai_thread(&title, &model)
        .map_err(|e| e.to_string())
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn delete_ai_thread(id: i64, state: State<'_, AppState>) -> Result<Vec<AiThread>, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?;
    store.delete_ai_thread(id).map_err(|e| e.to_string())?;
    store.list_ai_threads().map_err(|e| e.to_string())
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn list_ai_messages(
    thread_id: i64,
    state: State<'_, AppState>,
) -> Result<Vec<AiMessage>, String> {
    state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?
        .list_ai_messages(thread_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn send_ai_message(
    thread_id: i64,
    prompt: String,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<AiMessage, String> {
    let clean_prompt = prompt.trim().to_owned();
    if clean_prompt.is_empty() {
        return Err("message cannot be empty".into());
    }

    // 1. Persist user message & load context + config (release store lock before `.await`!).
    let (cfg, req_messages) = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        let cfg = load_stored_ai_config(&store);
        let existing = store
            .list_ai_messages(thread_id)
            .map_err(|e| e.to_string())?;
        if existing.is_empty() {
            let short_title: String = clean_prompt.chars().take(36).collect();
            let _ = store.touch_ai_thread(thread_id, Some(&short_title), &cfg.model);
        }
        let _ = store
            .append_ai_message(thread_id, "user", &clean_prompt)
            .map_err(|e| e.to_string())?;

        let mut msgs = Vec::with_capacity(existing.len() + 2);
        if !cfg.system_prompt.trim().is_empty() {
            msgs.push(ChatRequestMessage {
                role: "system".into(),
                content: cfg.system_prompt.clone(),
            });
        }
        for m in existing.into_iter().rev().take(16).rev() {
            msgs.push(ChatRequestMessage {
                role: m.role,
                content: m.content,
            });
        }
        msgs.push(ChatRequestMessage {
            role: "user".into(),
            content: clean_prompt,
        });
        (cfg, msgs)
    };

    // 2. Decrypt DPAPI key on demand right before making the outbound streaming request.
    let api_key = match cfg.encrypted_api_key.as_deref() {
        Some(ct) if !ct.is_empty() => Some(crypto::decrypt_secret(ct)?),
        _ => None,
    };

    // 3. Allocate a monotonic generation + dedicated per-stream cancel flag so cancelling or
    // starting a new message cleanly aborts any previous stream without clobbering events.
    let my_gen = state.ai_stream_generation.fetch_add(1, Ordering::AcqRel) + 1;
    let cancel_flag = Arc::new(AtomicBool::new(false));
    if let Ok(mut guard) = state.ai_stream_cancel.lock() {
        guard.store(true, Ordering::Release);
        *guard = Arc::clone(&cancel_flag);
    }

    let gen_counter = Arc::clone(&state.ai_stream_generation);
    let app_for_stream = app.clone();
    let stream_res = stream_openai_chat(
        &cfg.base_url,
        &cfg.model,
        api_key.as_deref(),
        &req_messages,
        &cancel_flag,
        move |delta| {
            if gen_counter.load(Ordering::Acquire) == my_gen {
                let _ = app_for_stream.emit(
                    "island://ai-stream",
                    AiStreamEvent {
                        thread_id,
                        delta: delta.to_owned(),
                        done: false,
                        error: None,
                    },
                );
            }
        },
    )
    .await;

    let is_current = state.ai_stream_generation.load(Ordering::Acquire) == my_gen;

    match stream_res {
        Ok(full_reply) => {
            let saved = {
                let store = state
                    .store
                    .lock()
                    .map_err(|_| "store lock poisoned".to_owned())?;
                store
                    .append_ai_message(thread_id, "assistant", &full_reply)
                    .map_err(|e| e.to_string())?
            };
            if is_current {
                let _ = app.emit(
                    "island://ai-stream",
                    AiStreamEvent {
                        thread_id,
                        delta: String::new(),
                        done: true,
                        error: None,
                    },
                );
            }
            Ok(saved)
        }
        Err(err) => {
            let msg = err.to_string();
            if is_current {
                let _ = app.emit(
                    "island://ai-stream",
                    AiStreamEvent {
                        thread_id,
                        delta: String::new(),
                        done: true,
                        error: Some(msg.clone()),
                    },
                );
            }
            Err(msg)
        }
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn cancel_ai_stream(state: State<'_, AppState>) {
    state.ai_stream_generation.fetch_add(1, Ordering::AcqRel);
    if let Ok(guard) = state.ai_stream_cancel.lock() {
        guard.store(true, Ordering::Release);
    }
}

#[tauri::command]
pub async fn test_ai_connection(
    base_url: String,
    model: String,
    override_api_key: Option<String>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let key = if let Some(k) = override_api_key.map(|s| s.trim().to_owned())
        && !k.is_empty()
    {
        Some(k)
    } else {
        // Security boundary: only attach the persisted DPAPI key when the tested URL shares the
        // exact same origin as the saved endpoint, preventing exfiltration to arbitrary hosts.
        let stored_cfg = {
            let store = state
                .store
                .lock()
                .map_err(|_| "store lock poisoned".to_owned())?;
            load_stored_ai_config(&store)
        };
        let requested_origin = extract_url_origin(&base_url);
        let saved_origin = extract_url_origin(&stored_cfg.base_url);
        let same_origin = requested_origin.is_some() && requested_origin == saved_origin;
        if same_origin {
            match stored_cfg.encrypted_api_key.as_deref() {
                Some(ct) if !ct.is_empty() => Some(crypto::decrypt_secret(ct)?),
                _ => None,
            }
        } else {
            None
        }
    };

    test_openai_connection(&base_url, &model, key.as_deref())
        .await
        .map_err(|e| e.to_string())
}
