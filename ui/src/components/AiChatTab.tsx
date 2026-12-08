import {
  Bot,
  Check,
  ClipboardPaste,
  Copy,
  KeyRound,
  Loader2,
  Plus,
  Send,
  Settings2,
  Trash2,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  copyPlainText,
  createAiThread,
  deleteAiThread,
  getAiConfig,
  listAiMessages,
  listAiThreads,
  saveAiConfig,
  sendAiMessage,
} from "../lib/bridge";
import type { AiMessage, AiProviderConfig, AiThread, ClipboardItem } from "../types";

interface AiChatTabProps {
  streamingThreadId: number | null;
  streamingText: string;
  latestClipboard: ClipboardItem | null;
  onStartStreaming: (threadId: number) => void;
  onNotice: (msg: string) => void;
}

const PROVIDER_PRESETS = [
  { label: "Ollama", baseUrl: "http://localhost:11434/v1", model: "llama3.2" },
  { label: "OpenAI", baseUrl: "https://api.openai.com/v1", model: "gpt-4o-mini" },
  { label: "OpenRouter", baseUrl: "https://openrouter.ai/api/v1", model: "openai/gpt-4o-mini" },
  { label: "Groq", baseUrl: "https://api.groq.com/openai/v1", model: "llama-3.3-70b-versatile" },
  { label: "DeepSeek", baseUrl: "https://api.deepseek.com/v1", model: "deepseek-chat" },
] as const;

export function AiChatTab({
  streamingThreadId,
  streamingText,
  latestClipboard,
  onStartStreaming,
  onNotice,
}: AiChatTabProps) {
  const [config, setConfig] = useState<AiProviderConfig | null>(null);
  const [showConfig, setShowConfig] = useState(false);
  const [baseUrl, setBaseUrl] = useState("http://localhost:11434/v1");
  const [model, setModel] = useState("llama3.2");
  const [systemPrompt, setSystemPrompt] = useState("");
  const [apiKeyDraft, setApiKeyDraft] = useState("");

  const [threads, setThreads] = useState<AiThread[]>([]);
  const [activeThreadId, setActiveThreadId] = useState<number | null>(null);
  const [messages, setMessages] = useState<AiMessage[]>([]);
  const [prompt, setPrompt] = useState("");
  const [sending, setSending] = useState(false);
  const [copiedId, setCopiedId] = useState<number | null>(null);

  const listEndRef = useRef<HTMLDivElement | null>(null);

  const refreshThreads = useCallback(async (selectId?: number) => {
    const list = await listAiThreads();
    setThreads(list);
    if (selectId !== undefined) {
      setActiveThreadId(selectId);
    } else if (list.length > 0) {
      setActiveThreadId((prev) => prev ?? list[0].id);
    } else {
      setActiveThreadId(null);
      setMessages([]);
    }
  }, []);

  useEffect(() => {
    void getAiConfig().then((cfg) => {
      setConfig(cfg);
      setBaseUrl(cfg.baseUrl);
      setModel(cfg.model);
      setSystemPrompt(cfg.systemPrompt);
    });
    void refreshThreads();
  }, [refreshThreads]);

  useEffect(() => {
    if (activeThreadId === null) {
      setMessages([]);
      return;
    }
    void listAiMessages(activeThreadId).then(setMessages);
  }, [activeThreadId]);

  useEffect(() => {
    listEndRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [messages, streamingText]);

  const handleSend = async () => {
    const clean = prompt.trim();
    if (!clean || sending) return;
    setSending(true);
    setPrompt("");
    try {
      let tid = activeThreadId;
      if (tid === null) {
        const created = await createAiThread(clean.slice(0, 36));
        tid = created.id;
        setActiveThreadId(tid);
      }
      setMessages((prev) => [
        ...prev,
        {
          id: -Date.now(),
          threadId: tid,
          role: "user",
          content: clean,
          createdAt: Math.floor(Date.now() / 1000),
        },
      ]);
      onStartStreaming(tid);
      await sendAiMessage(tid, clean);
      const updated = await listAiMessages(tid);
      setMessages(updated);
      await refreshThreads(tid);
    } catch (e) {
      onNotice(String(e));
    } finally {
      setSending(false);
    }
  };

  if (showConfig) {
    return (
      <div className="tab-enter flex h-full flex-col gap-2.5">
        <div className="flex items-center justify-between">
          <span className="text-[12px] font-semibold text-[var(--island-text-primary)]">
            AI Provider (BYOK · Windows DPAPI Encrypted)
          </span>
          <button
            type="button"
            onClick={() => setShowConfig(false)}
            className="cursor-pointer rounded-lg px-2.5 py-1 text-[11px] font-semibold text-[var(--island-text-secondary)] hover:bg-[var(--island-surface-hover)]"
          >
            Back to Chat
          </button>
        </div>

        <div className="flex flex-wrap gap-1.5">
          {PROVIDER_PRESETS.map((p) => (
            <button
              key={p.label}
              type="button"
              onClick={() => {
                setBaseUrl(p.baseUrl);
                setModel(p.model);
              }}
              className="cursor-pointer rounded-full px-2.5 py-1 text-[10.5px] font-semibold text-[var(--island-text-secondary)] transition-colors hover:bg-[var(--island-surface-active)] hover:text-[var(--island-text-primary)]"
              style={{
                backgroundColor:
                  baseUrl === p.baseUrl ? "var(--island-surface-active)" : "var(--island-surface)",
                border: "1px solid var(--island-hairline)",
              }}
            >
              {p.label}
            </button>
          ))}
        </div>

        <div className="grid grid-cols-2 gap-2">
          <label className="flex flex-col gap-1 text-[10.5px] text-[var(--island-text-secondary)]">
            Base URL (OpenAI-compatible)
            <input
              type="text"
              value={baseUrl}
              onChange={(e) => setBaseUrl(e.target.value)}
              className="h-8 rounded-lg border border-[var(--island-hairline)] bg-[var(--island-surface)] px-2.5 text-[11.5px] text-[var(--island-text-primary)] outline-none focus:border-sky-400/60"
            />
          </label>
          <label className="flex flex-col gap-1 text-[10.5px] text-[var(--island-text-secondary)]">
            Model ID
            <input
              type="text"
              value={model}
              onChange={(e) => setModel(e.target.value)}
              className="h-8 rounded-lg border border-[var(--island-hairline)] bg-[var(--island-surface)] px-2.5 text-[11.5px] text-[var(--island-text-primary)] outline-none focus:border-sky-400/60"
            />
          </label>
        </div>

        <label className="flex flex-col gap-1 text-[10.5px] text-[var(--island-text-secondary)]">
          <span className="inline-flex items-center gap-1.5">
            <KeyRound className="h-3 w-3 text-emerald-400" />
            API Key {config?.hasApiKey ? "(Saved encrypted via Windows DPAPI)" : "(Optional for Ollama)"}
          </span>
          <input
            type="password"
            value={apiKeyDraft}
            onChange={(e) => setApiKeyDraft(e.target.value)}
            placeholder={
              config?.hasApiKey ? "Leave blank to keep existing encrypted key" : "sk-... (optional for local Ollama)"
            }
            className="h-8 rounded-lg border border-[var(--island-hairline)] bg-[var(--island-surface)] px-2.5 text-[11.5px] text-[var(--island-text-primary)] outline-none focus:border-sky-400/60"
          />
        </label>

        <div className="mt-auto flex items-center justify-between gap-2">
          {config?.hasApiKey ? (
            <button
              type="button"
              onClick={() => {
                void saveAiConfig({
                  baseUrl,
                  model,
                  systemPrompt,
                  newApiKey: null,
                  clearApiKey: true,
                })
                  .then((saved) => {
                    setConfig(saved);
                    onNotice("Cleared saved API key");
                  })
                  .catch((e) => onNotice(String(e)));
              }}
              className="cursor-pointer rounded-lg px-2.5 py-1.5 text-[11px] font-medium text-rose-400 hover:bg-rose-500/15"
            >
              Clear Key
            </button>
          ) : (
            <span />
          )}

          <button
            type="button"
            onClick={() => {
              void saveAiConfig({
                baseUrl,
                model,
                systemPrompt,
                newApiKey: apiKeyDraft.trim() ? apiKeyDraft.trim() : null,
                clearApiKey: false,
              })
                .then((saved) => {
                  setConfig(saved);
                  setApiKeyDraft("");
                  setShowConfig(false);
                  onNotice(`Saved AI config (${saved.model})`);
                })
                .catch((e) => onNotice(String(e)));
            }}
            className="cursor-pointer rounded-lg bg-sky-500 px-3.5 py-1.5 text-[11.5px] font-bold text-black hover:bg-sky-400"
          >
            Save Provider
          </button>
        </div>
      </div>
    );
  }

  return (
    <div className="tab-enter grid h-full min-h-0 grid-cols-[152px_minmax(0,1fr)] gap-2.5">
      {/* Left Thread Rail */}
      <div
        className="flex min-h-0 flex-col gap-1.5 rounded-[14px] p-2"
        style={{
          backgroundColor: "var(--island-surface)",
          border: "1px solid var(--island-hairline)",
        }}
      >
        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={() => {
              void createAiThread("New chat").then((t) => refreshThreads(t.id));
            }}
            className="flex flex-1 cursor-pointer items-center justify-center gap-1 rounded-lg bg-white/8 py-1.5 text-[11px] font-semibold text-[var(--island-text-primary)] hover:bg-white/14"
          >
            <Plus className="h-3 w-3" />
            New
          </button>
          <button
            type="button"
            onClick={() => setShowConfig(true)}
            className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg text-[var(--island-text-secondary)] hover:bg-white/10 hover:text-[var(--island-text-primary)]"
            title="Provider & DPAPI API Key Settings"
          >
            <Settings2 className="h-3.5 w-3.5" />
          </button>
        </div>

        <div className="no-scrollbar flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto">
          {threads.length === 0 ? (
            <div className="px-1.5 py-4 text-center text-[10.5px] text-[var(--island-text-muted)]">
              No chats yet
            </div>
          ) : (
            threads.map((t) => (
              <div
                key={t.id}
                className="group flex items-center gap-1 rounded-lg px-2 py-1.5 text-[11px] transition-colors"
                style={{
                  backgroundColor:
                    activeThreadId === t.id ? "var(--island-surface-active)" : "transparent",
                }}
              >
                <button
                  type="button"
                  onClick={() => setActiveThreadId(t.id)}
                  className="min-w-0 flex-1 cursor-pointer truncate text-left font-medium text-[var(--island-text-primary)]"
                >
                  {t.title}
                </button>
                <button
                  type="button"
                  onClick={() => {
                    void deleteAiThread(t.id).then((rest) => {
                      setThreads(rest);
                      if (activeThreadId === t.id) {
                        setActiveThreadId(rest[0]?.id ?? null);
                      }
                    });
                  }}
                  className="hidden cursor-pointer text-[var(--island-text-muted)] hover:text-rose-400 group-hover:block"
                  title="Delete thread"
                >
                  <Trash2 className="h-3 w-3" />
                </button>
              </div>
            ))
          )}
        </div>

        <div className="truncate border-t border-[var(--island-hairline)] pt-1.5 text-[10px] text-[var(--island-text-muted)]">
          {config?.model || "llama3.2"}
        </div>
      </div>

      {/* Right Chat Workspace */}
      <div className="flex min-h-0 min-w-0 flex-col gap-2">
        <div
          className="no-scrollbar flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto rounded-[14px] p-2.5"
          style={{
            backgroundColor: "var(--island-surface)",
            border: "1px solid var(--island-hairline)",
          }}
        >
          {messages.length === 0 && !streamingText ? (
            <div className="flex flex-1 flex-col items-center justify-center gap-1.5 text-center">
              <Bot className="h-5 w-5 text-sky-400" />
              <div className="text-[12px] font-semibold text-[var(--island-text-primary)]">
                Local & BYOK AI Assistant
              </div>
              <div className="max-w-[290px] text-[10.5px] text-[var(--island-text-muted)]">
                Connected to <span className="font-mono-tabular text-[var(--island-text-secondary)]">{config?.model}</span>. Click the gear icon to switch between Ollama, OpenAI, OpenRouter, Groq, or DeepSeek.
              </div>
            </div>
          ) : (
            <>
              {messages.map((m) => (
                <div
                  key={m.id}
                  className={`group flex flex-col gap-1 rounded-[11px] px-2.5 py-2 text-[11.5px] leading-relaxed ${
                    m.role === "user"
                      ? "ml-8 bg-sky-500/15 text-[var(--island-text-primary)]"
                      : "mr-4 bg-white/[0.04] text-[var(--island-text-primary)]"
                  }`}
                >
                  <div className="flex items-center justify-between gap-2 text-[9.5px] font-semibold tracking-wide text-[var(--island-text-muted)] uppercase">
                    <span>{m.role === "user" ? "You" : config?.model || "Assistant"}</span>
                    {m.role === "assistant" && (
                      <button
                        type="button"
                        onClick={() => {
                          void copyPlainText(m.content);
                          setCopiedId(m.id);
                          window.setTimeout(() => setCopiedId(null), 1200);
                        }}
                        className="inline-flex cursor-pointer items-center gap-1 text-[var(--island-text-muted)] hover:text-[var(--island-text-primary)]"
                      >
                        {copiedId === m.id ? (
                          <Check className="h-2.5 w-2.5 text-emerald-400" />
                        ) : (
                          <Copy className="h-2.5 w-2.5" />
                        )}
                        Copy
                      </button>
                    )}
                  </div>
                  <div className="whitespace-pre-wrap break-words">{m.content}</div>
                </div>
              ))}
              {streamingThreadId === activeThreadId && streamingText && (
                <div className="mr-4 rounded-[11px] bg-white/[0.04] px-2.5 py-2 text-[11.5px] leading-relaxed whitespace-pre-wrap text-[var(--island-text-primary)]">
                  {streamingText}
                  <span className="ml-0.5 inline-block h-3 w-1.5 animate-pulse bg-sky-400 align-middle" />
                </div>
              )}
              <div ref={listEndRef} />
            </>
          )}
        </div>

        {/* Composer */}
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void handleSend();
          }}
          className="flex items-center gap-1.5"
        >
          {latestClipboard && (
            <button
              type="button"
              onClick={() =>
                setPrompt((prev) =>
                  prev
                    ? `${prev}\n\n${latestClipboard.contentText}`
                    : latestClipboard.contentText
                )
              }
              className="flex h-9 shrink-0 cursor-pointer items-center gap-1 rounded-[11px] border border-[var(--island-hairline)] bg-[var(--island-surface)] px-2 text-[10.5px] font-medium text-[var(--island-text-secondary)] hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)]"
              title="Attach latest clipboard text as context"
            >
              <ClipboardPaste className="h-3.5 w-3.5" />
              Clip
            </button>
          )}
          <input
            type="text"
            value={prompt}
            onChange={(e) => setPrompt(e.target.value)}
            placeholder="Ask anything... (Enter to stream)"
            className="h-9 min-w-0 flex-1 rounded-[11px] border border-[var(--island-hairline)] bg-[var(--island-surface)] px-3 text-[12px] text-[var(--island-text-primary)] outline-none placeholder:text-[var(--island-text-muted)] focus:border-sky-400/60"
          />
          <button
            type="submit"
            disabled={sending || !prompt.trim()}
            className="flex h-9 w-9 shrink-0 cursor-pointer items-center justify-center rounded-[11px] bg-sky-500 text-black transition-opacity hover:bg-sky-400 disabled:opacity-40"
            aria-label="Send message"
          >
            {sending ? <Loader2 className="h-4 w-4 animate-spin" /> : <Send className="h-4 w-4" />}
          </button>
        </form>
      </div>
    </div>
  );
}
