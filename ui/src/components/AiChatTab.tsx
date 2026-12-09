import {
  AlertCircle,
  Bot,
  Check,
  CheckCircle2,
  ClipboardPaste,
  Copy,
  KeyRound,
  Loader2,
  PlugZap,
  Plus,
  Send,
  Settings2,
  Square,
  Trash2,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  cancelAiStream,
  copyPlainText,
  createAiThread,
  deleteAiThread,
  getAiConfig,
  listAiMessages,
  listAiThreads,
  saveAiConfig,
  sendAiMessage,
  testAiConnection,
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
  {
    label: "Gemini",
    baseUrl: "https://generativelanguage.googleapis.com/v1beta/openai",
    model: "gemini-2.5-flash",
    needsKey: true,
  },
  {
    label: "OpenAI",
    baseUrl: "https://api.openai.com/v1",
    model: "gpt-4o-mini",
    needsKey: true,
  },
  {
    label: "OpenRouter",
    baseUrl: "https://openrouter.ai/api/v1",
    model: "openai/gpt-4o-mini",
    needsKey: true,
  },
  {
    label: "Groq",
    baseUrl: "https://api.groq.com/openai/v1",
    model: "llama-3.3-70b-versatile",
    needsKey: true,
  },
  {
    label: "DeepSeek",
    baseUrl: "https://api.deepseek.com/v1",
    model: "deepseek-chat",
    needsKey: true,
  },
  {
    label: "Ollama",
    baseUrl: "http://localhost:11434/v1",
    model: "llama3.2",
    needsKey: false,
  },
  {
    label: "LM Studio",
    baseUrl: "http://localhost:1234/v1",
    model: "local-model",
    needsKey: false,
  },
] as const;

function renderFormattedContent(content: string, onCopyCode: (code: string) => void) {
  // Split fenced ```code``` blocks from prose without heavy markdown libraries.
  const parts = content.split(/(```[\s\S]*?```)/g);
  return parts.map((segment, idx) => {
    if (segment.startsWith("```") && segment.endsWith("```")) {
      const inner = segment.slice(3, -3);
      const firstNl = inner.indexOf("\n");
      const lang = firstNl > -1 ? inner.slice(0, firstNl).trim() : "";
      const code = firstNl > -1 ? inner.slice(firstNl + 1).trimEnd() : inner.trim();
      return (
        <div
          key={idx}
          className="my-1.5 overflow-hidden rounded-[9px]"
          style={{
            backgroundColor: "var(--island-code-bg)",
            border: "1px solid var(--island-code-border)",
          }}
        >
          <div
            className="flex items-center justify-between px-2.5 py-1 text-[10.5px]"
            style={{
              borderBottom: "1px solid var(--island-code-border)",
              color: "var(--island-text-muted)",
            }}
          >
            <span className="font-mono-tabular uppercase">{lang || "code"}</span>
            <button
              type="button"
              onClick={() => onCopyCode(code)}
              className="island-focus-ring inline-flex cursor-pointer items-center gap-1 rounded px-1 text-[var(--island-text-secondary)] hover:text-[var(--island-text-primary)]"
            >
              <Copy className="h-2.5 w-2.5" />
              Copy
            </button>
          </div>
          <pre
            className="island-scroll overflow-x-auto p-2.5 font-mono-tabular text-[11px] leading-snug"
            style={{ color: "var(--island-code-fg)" }}
          >
            <code>{code}</code>
          </pre>
        </div>
      );
    }

    // Inline `code` and **bold** spans inside prose
    const inlineTokens = segment.split(/(`[^`]+`|\*\*[^*]+\*\*)/g);
    return (
      <span key={idx} className="whitespace-pre-wrap break-words">
        {inlineTokens.map((tok, ti) => {
          if (tok.startsWith("`") && tok.endsWith("`") && tok.length > 2) {
            return (
              <code
                key={ti}
                className="font-mono-tabular rounded px-1 py-[1px] text-[10.5px]"
                style={{
                  backgroundColor: "var(--island-inline-code-bg)",
                  color: "var(--island-inline-code-fg)",
                }}
              >
                {tok.slice(1, -1)}
              </code>
            );
          }
          if (tok.startsWith("**") && tok.endsWith("**") && tok.length > 4) {
            return (
              <strong key={ti} className="font-semibold text-[var(--island-text-primary)]">
                {tok.slice(2, -2)}
              </strong>
            );
          }
          return tok;
        })}
      </span>
    );
  });
}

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
  const [testing, setTesting] = useState(false);
  const [testResult, setTestResult] = useState<{ ok: boolean; msg: string } | null>(null);

  const [threads, setThreads] = useState<AiThread[]>([]);
  const [activeThreadId, setActiveThreadId] = useState<number | null>(null);
  const [messages, setMessages] = useState<AiMessage[]>([]);
  const [prompt, setPrompt] = useState("");
  const [sending, setSending] = useState(false);
  const [chatError, setChatError] = useState<string | null>(null);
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
    setChatError(null);
    void listAiMessages(activeThreadId).then(setMessages);
  }, [activeThreadId]);

  useEffect(() => {
    listEndRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [messages, streamingText, chatError]);

  const handleSend = async () => {
    const clean = prompt.trim();
    if (!clean || sending) return;
    setSending(true);
    setChatError(null);
    setPrompt("");
    let tid = activeThreadId;
    try {
      if (tid === null) {
        const created = await createAiThread(clean.slice(0, 36));
        tid = created.id;
        setActiveThreadId(tid);
      }
      const ensuredTid: number = tid;
      setMessages((prev) => [
        ...prev,
        {
          id: -Date.now(),
          threadId: ensuredTid,
          role: "user",
          content: clean,
          createdAt: Math.floor(Date.now() / 1000),
        },
      ]);
      onStartStreaming(ensuredTid);
      await sendAiMessage(ensuredTid, clean);
      const updated = await listAiMessages(ensuredTid);
      setMessages(updated);
      await refreshThreads(ensuredTid);
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      setChatError(msg);
      if (tid !== null) {
        void listAiMessages(tid).then(setMessages);
        void refreshThreads(tid);
      }
    } finally {
      setSending(false);
    }
  };

  if (showConfig) {
    return (
      <div className="tab-enter flex h-full flex-col gap-2">
        <div className="flex items-center justify-between">
          <span className="text-[12px] font-semibold text-[var(--island-text-primary)]">
            AI Provider (BYOK · Windows DPAPI Encrypted)
          </span>
          <button
            type="button"
            onClick={() => {
              setTestResult(null);
              setShowConfig(false);
            }}
            className="cursor-pointer rounded-lg px-2.5 py-1 text-[11px] font-semibold text-[var(--island-text-secondary)] hover:bg-[var(--island-surface-hover)]"
          >
            Back to Chat
          </button>
        </div>

        <div className="flex flex-wrap gap-1.5">
          {PROVIDER_PRESETS.map((p) => {
            const active = baseUrl.trim().toLowerCase() === p.baseUrl.toLowerCase();
            return (
              <button
                key={p.label}
                type="button"
                onClick={() => {
                  setBaseUrl(p.baseUrl);
                  setModel(p.model);
                  setTestResult(null);
                }}
                className="cursor-pointer rounded-full px-2.5 py-1 text-[10.5px] font-semibold transition-colors hover:bg-[var(--island-surface-active)] hover:text-[var(--island-text-primary)]"
                style={{
                  backgroundColor: active
                    ? "var(--island-badge-info-bg)"
                    : "var(--island-surface)",
                  color: active ? "var(--island-badge-info-fg)" : "var(--island-text-secondary)",
                  border: active
                    ? "1px solid var(--island-badge-info-border)"
                    : "1px solid var(--island-hairline)",
                }}
              >
                {p.label}
              </button>
            );
          })}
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
            API Key{" "}
            {config?.hasApiKey
              ? "(Encrypted via Windows DPAPI)"
              : "(Required for Gemini / OpenAI / OpenRouter / Groq / DeepSeek)"}
          </span>
          <input
            type="password"
            value={apiKeyDraft}
            onChange={(e) => setApiKeyDraft(e.target.value)}
            placeholder={
              config?.hasApiKey
                ? "Leave blank to keep saved encrypted key"
                : "Paste API key (optional for Ollama / LM Studio)"
            }
            className="h-8 rounded-lg border border-[var(--island-hairline)] bg-[var(--island-surface)] px-2.5 text-[11.5px] text-[var(--island-text-primary)] outline-none focus:border-sky-400/60"
          />
        </label>

        {testResult && (
          <div
            className="flex items-center gap-1.5 rounded-lg px-2.5 py-1.5 text-[11px]"
            style={{
              backgroundColor: testResult.ok
                ? "var(--island-badge-ok-bg)"
                : "var(--island-badge-danger-bg)",
              border: `1px solid ${testResult.ok ? "var(--island-badge-ok-border)" : "var(--island-badge-danger-border)"}`,
              color: testResult.ok
                ? "var(--island-badge-ok-fg)"
                : "var(--island-badge-danger-fg)",
            }}
          >
            {testResult.ok ? (
              <CheckCircle2 className="h-3.5 w-3.5 shrink-0" />
            ) : (
              <AlertCircle className="h-3.5 w-3.5 shrink-0" />
            )}
            <span className="min-w-0 truncate">{testResult.msg}</span>
          </div>
        )}

        <div className="mt-auto flex items-center justify-between gap-2">
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              disabled={testing}
              onClick={() => {
                setTesting(true);
                setTestResult(null);
                void testAiConnection({
                  baseUrl,
                  model,
                  overrideApiKey: apiKeyDraft.trim() ? apiKeyDraft.trim() : null,
                })
                  .then((okMsg) => setTestResult({ ok: true, msg: okMsg }))
                  .catch((err) => setTestResult({ ok: false, msg: String(err) }))
                  .finally(() => setTesting(false));
              }}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg border border-[var(--island-hairline)] bg-[var(--island-surface)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--island-text-primary)] hover:bg-[var(--island-surface-hover)] disabled:opacity-50"
            >
              {testing ? (
                <Loader2 className="h-3 w-3 animate-spin" />
              ) : (
                <PlugZap className="h-3 w-3" style={{ color: "var(--island-accent-sky)" }} />
              )}
              Test Connection
            </button>
            {config?.hasApiKey && (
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
                className="cursor-pointer rounded-lg px-2 py-1.5 text-[11px] font-medium hover:opacity-85"
                style={{ color: "var(--island-danger)" }}
              >
                Clear Key
              </button>
            )}
          </div>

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
                  setChatError(null);
                  setTestResult(null);
                  setShowConfig(false);
                  onNotice(`Saved AI provider (${saved.model})`);
                })
                .catch((e) => setTestResult({ ok: false, msg: String(e) }));
            }}
            className="island-focus-ring cursor-pointer rounded-lg px-3.5 py-1.5 text-[11.5px] font-bold text-white transition-opacity hover:opacity-90"
            style={{ backgroundColor: "var(--island-accent-sky)" }}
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
              setChatError(null);
              void createAiThread("New chat").then((t) => refreshThreads(t.id));
            }}
            className="island-focus-ring flex flex-1 cursor-pointer items-center justify-center gap-1 rounded-lg py-1.5 text-[11px] font-semibold text-[var(--island-text-primary)] transition-colors hover:bg-[var(--island-surface-hover)]"
            style={{ backgroundColor: "var(--island-surface-active)" }}
          >
            <Plus className="h-3 w-3" />
            New
          </button>
          <button
            type="button"
            onClick={() => setShowConfig(true)}
            className="island-focus-ring flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg text-[var(--island-text-secondary)] hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)]"
            title="Configure AI Provider & API Key"
            aria-label="Configure AI Provider"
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

        <button
          type="button"
          onClick={() => setShowConfig(true)}
          className="flex cursor-pointer items-center justify-between gap-1 border-t border-[var(--island-hairline)] pt-1.5 text-left text-[10px] text-[var(--island-text-muted)] hover:text-[var(--island-text-primary)]"
          title="Click to configure model & API key"
        >
          <span className="truncate">{config?.model || "llama3.2"}</span>
          <span
            className="h-1.5 w-1.5 shrink-0 rounded-full"
            style={{
              backgroundColor:
                config?.hasApiKey || config?.baseUrl.includes("localhost")
                  ? "#34d399"
                  : "#fbbf24",
            }}
          />
        </button>
      </div>

      {/* Right Chat Workspace */}
      <div className="flex min-h-0 min-w-0 flex-col gap-2">
        <div
          className="island-scroll flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto rounded-[14px] p-2.5"
          style={{
            backgroundColor: "var(--island-surface)",
            border: "1px solid var(--island-hairline)",
          }}
        >
          {messages.length === 0 && !streamingText && !chatError ? (
            <div className="flex flex-1 flex-col items-center justify-center gap-2 text-center">
              <Bot className="h-5 w-5" style={{ color: "var(--island-accent-sky)" }} />
              <div className="text-[12px] font-semibold text-[var(--island-text-primary)]">
                Local & BYOK AI Assistant
              </div>
              <div className="max-w-[310px] text-[10.5px] leading-relaxed text-[var(--island-text-muted)]">
                Provider: <span className="font-mono-tabular text-[var(--island-text-secondary)]">{config?.model}</span>.
                Supports Gemini, OpenAI, OpenRouter, Groq, DeepSeek, Ollama, and LM Studio.
              </div>
              <button
                type="button"
                onClick={() => setShowConfig(true)}
                className="island-focus-ring cursor-pointer rounded-full px-3 py-1 text-[10.5px] font-semibold transition-opacity hover:opacity-85"
                style={{
                  backgroundColor: "var(--island-badge-info-bg)",
                  border: "1px solid var(--island-badge-info-border)",
                  color: "var(--island-badge-info-fg)",
                }}
              >
                Configure Provider & Test Connection
              </button>
            </div>
          ) : (
            <>
              {messages.map((m) => (
                <div
                  key={m.id}
                  className={`group flex flex-col gap-1 rounded-[11px] px-2.5 py-2 text-[11.5px] leading-relaxed text-[var(--island-text-primary)] ${
                    m.role === "user" ? "ml-8" : "mr-3"
                  }`}
                  style={
                    m.role === "user"
                      ? {
                          backgroundColor: "var(--island-badge-info-bg)",
                          border: "1px solid var(--island-badge-info-border)",
                        }
                      : {
                          backgroundColor: "var(--island-card-subtle)",
                          border: "1px solid var(--island-hairline)",
                        }
                  }
                >
                  <div className="flex items-center justify-between gap-2 text-[10.5px] font-semibold tracking-wide text-[var(--island-text-muted)] uppercase">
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
                          <Check className="h-2.5 w-2.5" style={{ color: "var(--island-ok)" }} />
                        ) : (
                          <Copy className="h-2.5 w-2.5" />
                        )}
                        Copy
                      </button>
                    )}
                  </div>
                  <div>
                    {renderFormattedContent(m.content, (code) => {
                      void copyPlainText(code);
                      onNotice("Code copied to clipboard");
                    })}
                  </div>
                </div>
              ))}
              {streamingThreadId === activeThreadId && streamingText && (
                <div
                  className="mr-3 rounded-[11px] px-2.5 py-2 text-[11.5px] leading-relaxed text-[var(--island-text-primary)]"
                  style={{
                    backgroundColor: "var(--island-card-subtle)",
                    border: "1px solid var(--island-hairline)",
                  }}
                >
                  {renderFormattedContent(streamingText, (code) => {
                    void copyPlainText(code);
                    onNotice("Code copied to clipboard");
                  })}
                  <span
                    className="ml-0.5 inline-block h-3 w-1.5 animate-pulse align-middle"
                    style={{ backgroundColor: "var(--island-accent-sky)" }}
                  />
                </div>
              )}
              {chatError && (
                <div
                  className="flex flex-col gap-1.5 rounded-[11px] px-3 py-2 text-[11px]"
                  style={{
                    backgroundColor: "var(--island-badge-danger-bg)",
                    border: "1px solid var(--island-badge-danger-border)",
                    color: "var(--island-badge-danger-fg)",
                  }}
                >
                  <div className="flex items-start gap-1.5">
                    <AlertCircle
                      className="mt-0.5 h-3.5 w-3.5 shrink-0"
                      style={{ color: "var(--island-danger)" }}
                    />
                    <span className="leading-snug">{chatError}</span>
                  </div>
                  <div className="flex items-center gap-2 pl-5">
                    <button
                      type="button"
                      onClick={() => setShowConfig(true)}
                      className="cursor-pointer rounded-md px-2 py-0.5 text-[10.5px] font-semibold transition-opacity hover:opacity-85"
                      style={{
                        backgroundColor: "var(--island-badge-danger-border)",
                        color: "var(--island-badge-danger-fg)",
                      }}
                    >
                      Configure Provider
                    </button>
                    <button
                      type="button"
                      onClick={() => setChatError(null)}
                      className="cursor-pointer text-[10.5px] opacity-80 hover:opacity-100"
                    >
                      Dismiss
                    </button>
                  </div>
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
          {latestClipboard && latestClipboard.kind === "text" && (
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
          {sending ? (
            <button
              type="button"
              onClick={() => void cancelAiStream()}
              className="island-focus-ring flex h-9 w-9 shrink-0 cursor-pointer items-center justify-center rounded-[11px] transition-opacity hover:opacity-85"
              style={{
                backgroundColor: "var(--island-badge-danger-bg)",
                border: "1px solid var(--island-badge-danger-border)",
                color: "var(--island-badge-danger-fg)",
              }}
              title="Stop generating"
              aria-label="Stop generating"
            >
              <Square className="h-3.5 w-3.5 fill-current" />
            </button>
          ) : (
            <button
              type="submit"
              disabled={!prompt.trim()}
              className="island-focus-ring flex h-9 w-9 shrink-0 cursor-pointer items-center justify-center rounded-[11px] text-white transition-opacity hover:opacity-90 disabled:opacity-40"
              style={{ backgroundColor: "var(--island-accent-sky)" }}
              aria-label="Send message"
            >
              <Send className="h-4 w-4" />
            </button>
          )}
        </form>
      </div>
    </div>
  );
}
