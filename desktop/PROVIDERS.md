# Desktop model providers

The Tauri window saves provider/model/base URL and an OpenCode-import marker in its own application configuration folder. Manual provider API keys remain session-only. OpenCode managed compatibility is described separately below and requires explicit approval. Provide the credential in the GUI for the current session; the launcher passes it only through the selected brain child process environment. Do not log that environment. Freefall 0.3.1 still owns provider inference, screen handling and action safety.

| Selection | Existing Freefall transport | Credential |
| --- | --- | --- |
| OpenAI | `openai:<model>` (Responses API) | OpenAI API key |
| ChatGPT plan | `chatgpt:<model>` (upstream trusted Codex CLI) | Codex browser sign-in from Settings (CLI must be installed); no API key or imported login |
| Claude | `anthropic:<model>` | Anthropic API key |
| DeepSeek | `deepseek:<model>` | DeepSeek API key; model must support screen images |
| Grok | `openai-compatible:<model>` with `https://api.grok.com/v1` (also accepts official legacy hostname `https://api.x.ai/v1`) | xAI API key |
| Kimi | `openai-compatible:<model>` with `https://api.moonshot.ai/v1` | Moonshot API key |
| Gemini | `gemini:<model>` | Google AI Studio Gemini key |
| Vertex / Gemini Platform | `openai-compatible:google/<gemini-model>` with `https://aiplatform.googleapis.com/v1/projects/PROJECT/locations/LOCATION/endpoints/openapi` (or a regional Google `LOCATION-aiplatform.googleapis.com` hostname) | Short-lived Google Cloud access token, entered manually; no OAuth refresh or service-account import |
| OpenRouter | `openrouter:<model>` | OpenRouter key |
| Vercel AI Gateway | `vercel:<model>` | AI Gateway key |
| Ollama, LM Studio, vLLM | Existing respective `ollama:`, `lmstudio:`, `vllm:` adapters | Optional server-specific bearer key |
| Custom | `openai-compatible:<model>` | Optional separate endpoint bearer key |

A model selector is not a verified account connection. The model must actually support the upstream screen-image payload and streaming. Grok’s Chat Completions API is deprecated in favor of Responses; this shell intentionally reuses existing compatibility transport. The compatible transports reuse the upstream planner and its request format rather than claiming full provider-native feature parity. Vertex requires a valid project/region, enabled service, model ID, permissions and a fresh token; its token normally expires. The application's model settings do not change Freefall's separate action-risk decider or safety flags. Configure the upstream decider appropriately for your environment; no confirmation bypass is added.

## ChatGPT plan

Settings can check a trusted installed Codex CLI and, after explicit confirmation, launch its official browser sign-in with a bounded 180-second wait and cancellation. The application never reads Codex credential files, logs CLI output, or installs the CLI. A missing CLI is reported as a prerequisite. Status is reduced to a fixed category; its output is discarded. A browser step may not open on a headless machine; login was not attempted during development.

## OpenCode

The composer model picker lists compatible configured or live model references. Enable synchronization to explicitly authorize the trusted installed OpenCode runtime and model inventory. Registry metadata can enrich known models, but does not establish a connected account. Missing endpoints, unsupported modalities or authentication, and changed model identity fail closed.

The verified OpenCode 2.6.7 route uses its local authenticated service, with a new dedicated empty task session and deny-all permissions. It calls transient generation only, not the normal agent/tool loop. Its configured providers and plugins may affect routing; the user sees the declared recipient and accepts a separate per-task disclosure before capture or inference. Original Freefall screen-sharing consent remains required. Stop cancels and cleans up the owned session.

For verified legacy OpenCode 2.3.0, a compatible packaged 2.6.7 runtime can use an approved private temporary copy of only the selected connection settings and applicable saved API-key, inline-key or approved environment-key connection. No chat history is imported and Freefall does not upgrade the installed OpenCode. The source credential store is opened read-only when applicable. Unsupported authentication and options fail closed. Disabling synchronization cleans up owned runtime/profile state. Manual API providers remain separate.

These routes are verified for pinned runtime versions and supported selected connections only. Synthetic native tests do not establish universal third-party model reliability.

## Reference verification (2026-12-24)

- Upstream Freefall tag v0.3.1: `src/freefall/providers/__init__.py`, `config.py`, `providers/openai_compatible.py`, and `providers/chatgpt.py`.
- OpenCode official [configuration](https://opencode.ai/docs/config/), [models](https://opencode.ai/docs/models/), [provider transport](https://opencode.ai/docs/providers/), and [migration](https://opencode.ai/docs/migrate-v1) docs.
- Kimi [quickstart](https://platform.kimi.ai/docs/get-your-api-key), Claude [models](https://platform.claude.com/docs/en/models/overview), Google Cloud [OpenAI compatibility](https://docs.cloud.google.com/gemini/platform/models/start/openai), [Grok Chat Completions API](https://docs.grok.com/developers/rest-api-reference/inference/chat-completions), [Grok streaming documentation](https://docs.grok.com/developers/model-capabilities/text/streaming), and [Vertex streaming image Chat Completions sample](https://docs.cloud.google.com/vertex-ai/generative-ai/docs/samples/generativeaionvertexai-gemini-chat-completions-streaming-image).

No credentials or external provider calls are needed to test the settings and import logic. Live provider connectivity was not verified.

OpenCode direct transport compatibility uses a vendored subset of the upstream generated capability table, pinned at [16cf4bee](https://github.com/anomalyco/opencode/blob/16cf4bee32b7d609fbd7e6116464d10e2fff60dc/packages/core/src/provider-packages.generated.ts). Only individually reviewed standard Bearer/Chat Completions drivers are directly selectable. The driver source defines exact default endpoints; custom gateway overrides are preserved, and an absent endpoint falls back to the source default only for the exact canonical provider. Nonstandard paths, custom request settings, other protocols, unavailable models and OpenCode-only free offerings are not silently converted. Manually configured API-key transports still need their own session key. See the separately authorized managed compatibility behavior above. Model metadata compatibility does not certify third-party inference.

The revision 5 regression uses actual resolved OpenCode 2.4.5 metadata from an isolated configured DeepSeek gateway, plus the pinned upstream Freefall Chat Completions provider against a local fixture: the resolved model ID and endpoint, synthetic image payload, keyless local and bearer-authenticated requests, and streamed text response were verified. No live third-party inference or user credentials were used.
