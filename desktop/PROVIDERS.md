# Desktop model providers

The Tauri window saves provider/model/base URL and an OpenCode-import marker in its own application configuration folder. No raw API key, OAuth credential, or OpenCode auth file is copied. Provide the credential in the GUI for the current session; the launcher passes it only through the selected brain child process environment. Do not log that environment. Freefall 0.3.1 still owns provider inference, screen handling and action safety.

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

Freefall automatically reads global OpenCode model metadata, including standard configuration locations, the XDG configuration path, explicitly configured OPENCODE_CONFIG paths and inline configuration, and uses the bounded local public cache only to enrich models explicitly configured or reported by the running server or installed CLI. A read-only catalog request can also use an existing local OpenCode server without a password. If this is unavailable or authentication is required, enable Installed OpenCode model sync once to allow Freefall to call the trusted installed OpenCode resolver automatically: V2 `opencode api GET /api/model`, V1 `opencode models --verbose`, with a bounded ID-only fallback. The resolved package, protocol, model ID, capabilities and endpoint are projected without copying credentials. OpenCode itself may load its plugins, start its service and access the network; Freefall sends no task, opens no screen capture and copies no credentials. Uncheck the setting to disable future CLI runs.

The composer model button opens a searchable inline picker, without leaving the current task. The inventory includes explicitly configured or live model references up to 20,000, including models that require unsupported transports or lack screen-image support. Select any compatible model directly to save its provider, endpoint and model. The selected transport still needs its own credential if required. Public cache-only models and unconnected server providers never appear. The adapter resolves explicit supported chat-completions endpoints and model aliases from OpenCode metadata; unsupported transports, missing endpoints, provider restrictions and image-input limitations are identified individually. Model metadata and provider authentication are separate. The identity list does not prove Freefall inference or authentication compatibility. OpenCode auth files, service files and credential stores are not read. No request headers, request bodies, environment or file substitutions are imported. Project-local config is not automatically scanned except explicit configured paths, and an authenticated or nonstandard local server may require the opt-in CLI list. Rescan refreshes the available metadata, and direct selection revalidates the current inventory snapshot.

## Reference verification (2026-12-24)

- Upstream Freefall tag v0.3.1: `src/freefall/providers/__init__.py`, `config.py`, `providers/openai_compatible.py`, and `providers/chatgpt.py`.
- OpenCode official [configuration](https://opencode.ai/docs/config/), [models](https://opencode.ai/docs/models/), [provider transport](https://opencode.ai/docs/providers/), and [migration](https://opencode.ai/docs/migrate-v1) docs.
- Kimi [quickstart](https://platform.kimi.ai/docs/get-your-api-key), Claude [models](https://platform.claude.com/docs/en/models/overview), Google Cloud [OpenAI compatibility](https://docs.cloud.google.com/gemini/platform/models/start/openai), [Grok Chat Completions API](https://docs.grok.com/developers/rest-api-reference/inference/chat-completions), [Grok streaming documentation](https://docs.grok.com/developers/model-capabilities/text/streaming), and [Vertex streaming image Chat Completions sample](https://docs.cloud.google.com/vertex-ai/generative-ai/docs/samples/generativeaionvertexai-gemini-chat-completions-streaming-image).

No credentials or external provider calls are needed to test the settings and import logic. Live provider connectivity was not verified.

OpenCode direct transport compatibility uses a vendored subset of the upstream generated capability table, pinned at [16cf4bee](https://github.com/anomalyco/opencode/blob/16cf4bee32b7d609fbd7e6116464d10e2fff60dc/packages/core/src/provider-packages.generated.ts). Only individually reviewed standard Bearer/Chat Completions drivers are directly selectable. The driver source defines exact default endpoints; custom gateway overrides are preserved, and an absent endpoint falls back to the source default only for the exact canonical provider. Nonstandard paths, custom request settings, other protocols, unavailable models and OpenCode-only free offerings are not silently converted. API-key transports still need their own session key; OpenCode credentials are not copied. This is model metadata compatibility, not a live authentication or inference test.

The revision 5 regression uses actual resolved OpenCode 2.4.5 metadata from an isolated configured DeepSeek gateway, plus the pinned upstream Freefall Chat Completions provider against a local fixture: the resolved model ID and endpoint, synthetic image payload, keyless local and bearer-authenticated requests, and streamed text response were verified. No live third-party inference or user credentials were used.
