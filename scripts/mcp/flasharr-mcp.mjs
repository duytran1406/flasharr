#!/usr/bin/env node
/**
 * Flasharr v3 Model Context Protocol (MCP) Server — Zero-Dependency Node 20/22 Stdio Server.
 *
 * Exposes 15 purpose-built Flasharr tools (10 read-only live diagnostic/monitor tools, 4 offline
 * local-repo vibecoding & guardrail tools, and 1 opt-in env-gated `flasharr_safe_action`),
 * plus 5 MCP Resources and 4 MCP Prompts.
 *
 * Environment variables:
 *   FLASHARR_MCP_URL              Default Flasharr URL (default: http://127.0.0.1:8484)
 *   FLASHARR_MCP_API_KEY          Header API key sent via X-Api-Key (recommended)
 *   FLASHARR_MCP_BEARER_TOKEN     Optional Authorization: Bearer token
 *   FLASHARR_MCP_SESSION_COOKIE   Optional flasharr_session cookie
 *   FLASHARR_MCP_REMOTE_USER      Optional M10 trusted-proxy Remote-User header
 *   FLASHARR_MCP_USERNAME         Optional lazy-login username (with FLASHARR_MCP_PASSWORD)
 *   FLASHARR_MCP_PASSWORD         Optional lazy-login password
 *   FLASHARR_MCP_TLS_CA_FILE      Optional custom PEM CA bundle for HTTPS/WSS reverse proxies
 *   FLASHARR_MCP_ALLOW_ACTIONS    Set to "true" to enable flasharr_safe_action (default: false)
 *   FLASHARR_MCP_PROTECTED_HOSTS  Comma-separated hosts blocked from mutations (default: 192.168.1.112:8484)
 *   FLASHARR_MCP_REPO_ROOT        Optional path to Flasharr checkout (auto-detected from script path)
 */

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { createFlasharrClient } from './client.mjs';
import { createLiveTools } from './tools-live.mjs';
import {
  createLocalTools,
  createMcpPrompts,
  createMcpResources,
} from './tools-local.mjs';

const SERVER_NAME = 'flasharr-mcp';
const SERVER_VERSION = '3.0.0';
const SUPPORTED_PROTOCOL_VERSIONS = new Set([
  '2025-06-18',
  '2025-03-26',
  '2024-11-05',
]);
const DEFAULT_PROTOCOL_VERSION = '2025-03-26';
const VALID_LOG_LEVELS = new Set([
  'debug',
  'info',
  'notice',
  'warning',
  'error',
  'critical',
  'alert',
  'emergency',
]);
const MAX_STDIO_FRAME_BYTES = 32 * 1024 * 1024;

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const DEFAULT_REPO_ROOT = path.resolve(__dirname, '..', '..');

export function resolveRepoRoot(env = process.env) {
  const candidate = env.FLASHARR_MCP_REPO_ROOT
    ? path.resolve(String(env.FLASHARR_MCP_REPO_ROOT))
    : DEFAULT_REPO_ROOT;
  return candidate;
}

function isValidJsonRpcId(id) {
  return (
    id === null ||
    typeof id === 'string' ||
    (typeof id === 'number' && Number.isFinite(id))
  );
}

/**
 * Creates an in-memory MCP JSON-RPC 2.0 dispatcher for Flasharr.
 */
export function createFlasharrMcpServer({ env = process.env, client: customClient } = {}) {
  const repoRoot = resolveRepoRoot(env);
  const client = customClient || createFlasharrClient(env);

  const tools = [
    ...createLiveTools(client),
    ...createLocalTools({ repoRoot, client }),
  ];
  const toolMap = new Map(tools.map((t) => [t.name, t]));
  const { resources, readResource } = createMcpResources(repoRoot);
  const { prompts, getPrompt } = createMcpPrompts();

  let logLevel = 'info';

  function rpcResult(id, result) {
    return { jsonrpc: '2.0', id, result };
  }

  function rpcError(id, code, message, data) {
    return {
      jsonrpc: '2.0',
      id,
      error: {
        code,
        message,
        ...(data !== undefined ? { data } : {}),
      },
    };
  }

  async function handleSingleMessage(msg) {
    if (!msg || typeof msg !== 'object' || Array.isArray(msg)) {
      return rpcError(null, -32600, 'Invalid Request: expected JSON-RPC 2.0 object.');
    }

    const hasId = Object.prototype.hasOwnProperty.call(msg, 'id');
    const id = hasId ? msg.id : null;
    if (hasId && !isValidJsonRpcId(id)) {
      return rpcError(
        null,
        -32600,
        'Invalid Request: `id` must be a string, finite number, or null.',
      );
    }

    if (msg.jsonrpc !== '2.0' || typeof msg.method !== 'string' || !msg.method) {
      return rpcError(hasId ? id : null, -32600, 'Invalid Request: missing jsonrpc="2.0" or method.');
    }

    // Notifications (no `id` property) must never produce a JSON-RPC response.
    if (!hasId) {
      return null;
    }

    if (
      msg.params !== undefined &&
      msg.params !== null &&
      (typeof msg.params !== 'object' || Array.isArray(msg.params))
    ) {
      return rpcError(id, -32602, 'Invalid params: `params` must be a JSON object when provided.');
    }

    const method = msg.method;
    const params = msg.params ?? {};

    if (method === 'initialize') {
      const requestedVersion =
        typeof params?.protocolVersion === 'string' ? params.protocolVersion.trim() : '';
      const negotiatedVersion = SUPPORTED_PROTOCOL_VERSIONS.has(requestedVersion)
        ? requestedVersion
        : DEFAULT_PROTOCOL_VERSION;

      return rpcResult(id, {
        protocolVersion: negotiatedVersion,
        capabilities: {
          tools: { listChanged: false },
          resources: { subscribe: false, listChanged: false },
          prompts: { listChanged: false },
          logging: {},
        },
        serverInfo: {
          name: SERVER_NAME,
          version: SERVER_VERSION,
        },
        instructions:
          `Flasharr v3 MCP server connected (default target: ${client.config.defaultBaseUrl}, ` +
          `actions_enabled: ${client.config.allowActions}, repo: ${repoRoot}). ` +
          'Use read-only live tools (`flasharr_health_monitor`, `flasharr_doctor`, `flasharr_logs_query`, `flasharr_ws_replay`, ' +
          '`flasharr_library_debug`, `flasharr_search_explain`, `flasharr_acquisitions_inspect`, `flasharr_plugin_probe`, ' +
          '`flasharr_dubbing_debug`, `flasharr_config_inspect`) for runtime health & debugging, and offline tools ' +
          '(`flasharr_api_contract`, `flasharr_ui_kit`, `flasharr_check_fast`, `flasharr_ui_probe`) for full-stack Rust + Svelte 5 vibecoding.',
      });
    }

    if (method === 'ping') {
      return rpcResult(id, {});
    }

    if (method === 'logging/setLevel') {
      const requestedLevel =
        typeof params?.level === 'string' ? params.level.trim().toLowerCase() : '';
      if (!VALID_LOG_LEVELS.has(requestedLevel)) {
        return rpcError(
          id,
          -32602,
          `Invalid params: level must be one of ${[...VALID_LOG_LEVELS].join(', ')}.`,
        );
      }
      logLevel = requestedLevel;
      return rpcResult(id, {});
    }

    if (method === 'tools/list') {
      return rpcResult(id, {
        tools: tools.map((t) => ({
          name: t.name,
          description: t.description,
          inputSchema: t.inputSchema,
          ...(t.annotations ? { annotations: t.annotations } : {}),
        })),
      });
    }

    if (method === 'tools/call') {
      const toolName = typeof params?.name === 'string' ? params.name.trim() : '';
      if (!toolName) {
        return rpcError(id, -32602, 'Invalid params: tools/call requires a string `name`.');
      }
      const tool = toolMap.get(toolName);
      if (!tool) {
        return rpcError(id, -32602, `Unknown tool "${toolName}".`);
      }
      const rawArgs = params?.arguments;
      if (
        rawArgs !== undefined &&
        rawArgs !== null &&
        (typeof rawArgs !== 'object' || Array.isArray(rawArgs))
      ) {
        return rpcError(
          id,
          -32602,
          'Invalid params: `arguments` must be a JSON object when provided.',
        );
      }

      try {
        const result = await tool.handler(rawArgs ?? {});
        return rpcResult(id, result);
      } catch (err) {
        const safeMessage = client.scrub(err?.message || String(err));
        return rpcResult(id, {
          content: [{ type: 'text', text: JSON.stringify({ error: safeMessage }, null, 2) }],
          isError: true,
        });
      }
    }

    if (method === 'resources/list') {
      return rpcResult(id, { resources });
    }

    if (method === 'resources/templates/list') {
      return rpcResult(id, { resourceTemplates: [] });
    }

    if (method === 'resources/read') {
      const uri = typeof params?.uri === 'string' ? params.uri.trim() : '';
      if (!uri) {
        return rpcError(id, -32602, 'Invalid params: resources/read requires `uri`.');
      }
      const content = readResource(uri);
      if (!content) {
        return rpcError(id, -32002, `Resource not found: ${uri}`, { uri });
      }
      return rpcResult(id, { contents: [content] });
    }

    if (method === 'prompts/list') {
      return rpcResult(id, { prompts });
    }

    if (method === 'prompts/get') {
      const name = typeof params?.name === 'string' ? params.name.trim() : '';
      if (!name) {
        return rpcError(id, -32602, 'Invalid params: prompts/get requires `name`.');
      }
      const promptArgs = params?.arguments ?? {};
      if (typeof promptArgs !== 'object' || Array.isArray(promptArgs) || promptArgs === null) {
        return rpcError(id, -32602, 'Invalid params: `arguments` must be an object.');
      }
      const promptResult = getPrompt(name, promptArgs);
      if (!promptResult) {
        return rpcError(id, -32602, `Unknown prompt "${name}".`);
      }
      return rpcResult(id, promptResult);
    }

    return rpcError(id, -32601, `Method not found: ${method}`);
  }

  async function handleParsedPayload(payload) {
    if (Array.isArray(payload)) {
      if (payload.length === 0) {
        return rpcError(null, -32600, 'Invalid Request: empty JSON-RPC batch.');
      }
      const responses = await Promise.all(payload.map((item) => handleSingleMessage(item)));
      const nonNull = responses.filter((r) => r !== null);
      return nonNull.length > 0 ? nonNull : null;
    }
    return handleSingleMessage(payload);
  }

  return {
    repoRoot,
    client,
    tools,
    resources,
    prompts,
    getLogLevel: () => logLevel,
    handleParsedPayload,
  };
}

/**
 * Streaming byte-accurate Stdio JSON-RPC parser supporting BOTH:
 * 1. Official MCP newline-delimited JSON (`{"jsonrpc":"2.0",...}\n`), and
 * 2. Base-Protocol / LSP-style `Content-Length` (and optional `Content-Type`) headers.
 *
 * Operates strictly on raw `Buffer` slices so multi-byte UTF-8 characters split
 * across chunks are never corrupted.
 */
export function createStdioFrameParser({ onFrame, onParseError }) {
  let buf = Buffer.alloc(0);

  function push(chunk) {
    const incoming = Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk);
    if (incoming.length === 0) return;
    if (buf.length + incoming.length > MAX_STDIO_FRAME_BYTES) {
      buf = Buffer.alloc(0);
      onParseError(new Error('Stdio JSON-RPC frame exceeded 32 MiB limit.'), 'newline');
      return;
    }
    buf = buf.length === 0 ? incoming : Buffer.concat([buf, incoming]);
    drain();
  }

  function drain() {
    while (buf.length > 0) {
      // Strip leading CR/LF/whitespace padding between frames.
      let start = 0;
      while (
        start < buf.length &&
        (buf[start] === 0x0a || buf[start] === 0x0d || buf[start] === 0x20 || buf[start] === 0x09)
      ) {
        start += 1;
      }
      if (start > 0) {
        buf = buf.subarray(start);
      }
      if (buf.length === 0) return;

      // Detect HTTP-style header framing (`Content-Length:` or `Content-Type:` first).
      const prefix = buf.subarray(0, Math.min(buf.length, 16)).toString('ascii').toLowerCase();
      const partialHeaderPrefix =
        !prefix.includes('\n') &&
        ('content-length:'.startsWith(prefix) || 'content-type:'.startsWith(prefix));
      if (
        partialHeaderPrefix &&
        !prefix.startsWith('content-length:') &&
        !prefix.startsWith('content-type:')
      ) {
        // Wait for enough bytes to disambiguate `Content-Length:` / `Content-Type:`.
        return;
      }

      if (prefix.startsWith('content-length:') || prefix.startsWith('content-type:')) {
        let sepIdx = buf.indexOf('\r\n\r\n');
        let sepLen = 4;
        const lfSepIdx = buf.indexOf('\n\n');
        if (lfSepIdx !== -1 && (sepIdx === -1 || lfSepIdx < sepIdx)) {
          sepIdx = lfSepIdx;
          sepLen = 2;
        }
        if (sepIdx === -1) {
          // Header block not complete yet.
          return;
        }

        const headerText = buf.subarray(0, sepIdx).toString('ascii');
        const m = headerText.match(/(?:^|\r?\n)content-length\s*:\s*(\d+)\s*(?:\r?\n|$)/i);
        if (!m) {
          buf = buf.subarray(sepIdx + sepLen);
          onParseError(new Error('Malformed Content-Length header.'), 'content-length');
          continue;
        }
        const contentLength = Number(m[1]);
        if (!Number.isSafeInteger(contentLength) || contentLength > MAX_STDIO_FRAME_BYTES) {
          buf = Buffer.alloc(0);
          onParseError(new Error('Content-Length exceeds maximum frame size.'), 'content-length');
          return;
        }
        const bodyStart = sepIdx + sepLen;
        if (buf.length < bodyStart + contentLength) {
          // Wait for full UTF-8 byte payload.
          return;
        }

        const bodyText = buf.subarray(bodyStart, bodyStart + contentLength).toString('utf8');
        buf = buf.subarray(bodyStart + contentLength);
        dispatchRawJson(bodyText, 'content-length');
        continue;
      }

      // Standard MCP newline-delimited JSON framing (`\n`).
      const nlIdx = buf.indexOf(0x0a);
      if (nlIdx === -1) {
        return;
      }
      let lineEnd = nlIdx;
      if (lineEnd > 0 && buf[lineEnd - 1] === 0x0d) {
        lineEnd -= 1;
      }
      const lineText = buf.subarray(0, lineEnd).toString('utf8').trim();
      buf = buf.subarray(nlIdx + 1);
      if (!lineText) continue;
      dispatchRawJson(lineText, 'newline');
    }
  }

  function flushRemainder() {
    const trailing = buf.toString('utf8').trim();
    buf = Buffer.alloc(0);
    if (trailing) {
      dispatchRawJson(trailing, 'newline');
    }
  }

  function dispatchRawJson(rawJson, mode) {
    let parsed;
    try {
      parsed = JSON.parse(rawJson);
    } catch (err) {
      onParseError(err, mode);
      return;
    }
    onFrame(parsed, mode);
  }

  return { push, flushRemainder };
}

export function encodeStdioFrame(responseObj, mode = 'newline') {
  const json = JSON.stringify(responseObj);
  if (mode === 'content-length') {
    const byteLen = Buffer.byteLength(json, 'utf8');
    return `Content-Length: ${byteLen}\r\n\r\n${json}`;
  }
  return `${json}\n`;
}

/**
 * Starts the Stdio MCP loop on `inputStream` / `outputStream`.
 */
export function startStdioServer({
  inputStream = process.stdin,
  outputStream = process.stdout,
  env = process.env,
} = {}) {
  const server = createFlasharrMcpServer({ env });
  const inFlight = new Set();
  let inputEnded = false;
  let outputBroken = false;

  outputStream.on?.('error', () => {
    outputBroken = true;
  });
  inputStream.on?.('error', () => {
    inputEnded = true;
  });

  const writeResponse = (obj, mode) => {
    if (!obj || outputBroken || outputStream.destroyed || outputStream.writableEnded) return;
    try {
      outputStream.write(encodeStdioFrame(obj, mode));
    } catch {
      outputBroken = true;
    }
  };

  const maybeFinish = () => {
    if (inputEnded && inFlight.size === 0 && outputStream === process.stdout) {
      // Allow stdout buffer to flush cleanly before process naturally terminates.
      inputStream.removeAllListeners('data');
    }
  };

  const parser = createStdioFrameParser({
    onFrame(payload, mode) {
      const task = server
        .handleParsedPayload(payload)
        .then((response) => {
          writeResponse(response, mode);
        })
        .catch((err) => {
          writeResponse(
            {
              jsonrpc: '2.0',
              id: null,
              error: {
                code: -32603,
                message: server.client.scrub(err?.message || 'Internal MCP server error'),
              },
            },
            mode,
          );
        })
        .finally(() => {
          inFlight.delete(task);
          maybeFinish();
        });
      inFlight.add(task);
    },
    onParseError(_err, mode) {
      writeResponse(
        {
          jsonrpc: '2.0',
          id: null,
          error: {
            code: -32700,
            message: 'Parse error: invalid JSON received on MCP stdio stream.',
          },
        },
        mode,
      );
    },
  });

  inputStream.on('data', (chunk) => parser.push(chunk));
  inputStream.on('end', () => {
    inputEnded = true;
    parser.flushRemainder();
    maybeFinish();
  });

  return server;
}

function printHelp() {
  process.stdout.write(
    `${SERVER_NAME} v${SERVER_VERSION} — Flasharr Model Context Protocol (MCP) Stdio Server\n\n` +
      `Usage:\n` +
      `  node scripts/mcp/flasharr-mcp.mjs              Start MCP JSON-RPC 2.0 server over stdio\n` +
      `  node scripts/mcp/flasharr-mcp.mjs --self-test  Verify tools, routes, and UI token parsing\n` +
      `  node scripts/mcp/flasharr-mcp.mjs --version    Print server version\n` +
      `  node scripts/mcp/flasharr-mcp.mjs --help       Show this help text\n\n` +
      `Environment:\n` +
      `  FLASHARR_MCP_URL              Target Flasharr URL (default: http://127.0.0.1:8484)\n` +
      `  FLASHARR_MCP_API_KEY          Header API key sent via X-Api-Key\n` +
      `  FLASHARR_MCP_TLS_CA_FILE      Optional custom PEM CA bundle for HTTPS/WSS\n` +
      `  FLASHARR_MCP_ALLOW_ACTIONS    Set "true" to enable flasharr_safe_action (default: false)\n` +
      `  FLASHARR_MCP_PROTECTED_HOSTS  Comma-separated hosts blocked from mutations (default: 192.168.1.112:8484)\n` +
      `  FLASHARR_MCP_REPO_ROOT        Path to Flasharr repo root\n`,
  );
}

async function runSelfTest() {
  const srv = createFlasharrMcpServer();
  const initRes = await srv.handleParsedPayload({
    jsonrpc: '2.0',
    id: 1,
    method: 'initialize',
    params: {
      protocolVersion: '2025-03-26',
      capabilities: {},
      clientInfo: { name: 'self-test', version: '1.0' },
    },
  });
  const listRes = await srv.handleParsedPayload({
    jsonrpc: '2.0',
    id: 2,
    method: 'tools/list',
  });
  const routesExists = fs.existsSync(
    path.join(srv.repoRoot, 'backend/crates/server/src/http/routes/mod.rs'),
  );
  const summary = {
    ok: true,
    server: initRes.result.serverInfo,
    protocolVersion: initRes.result.protocolVersion,
    defaultBaseUrl: srv.client.config.defaultBaseUrl,
    allowActions: srv.client.config.allowActions,
    repoRoot: srv.repoRoot,
    routesFileFound: routesExists,
    toolCount: listRes.result.tools.length,
    tools: listRes.result.tools.map((t) => t.name),
    resources: srv.resources.map((r) => r.uri),
    prompts: srv.prompts.map((p) => p.name),
  };
  process.stdout.write(`${JSON.stringify(summary, null, 2)}\n`);
}

// Entrypoint guard: resolve symlinks on both argv[1] and __filename so symlinked workspaces work.
let isDirectExecution = false;
if (process.argv[1]) {
  try {
    isDirectExecution = fs.realpathSync(process.argv[1]) === fs.realpathSync(__filename);
  } catch {
    isDirectExecution = path.resolve(process.argv[1]) === path.resolve(__filename);
  }
}

if (isDirectExecution) {
  const arg = process.argv[2] || '';
  if (arg === '--help' || arg === '-h') {
    printHelp();
    process.exit(0);
  }
  if (arg === '--version' || arg === '-v') {
    process.stdout.write(`${SERVER_NAME} ${SERVER_VERSION}\n`);
    process.exit(0);
  }
  if (arg === '--self-test') {
    runSelfTest().catch((err) => {
      process.stderr.write(`Self-test failed: ${err?.message || err}\n`);
      process.exit(1);
    });
  } else {
    // Route any accidental console.* calls to stderr so stdout stays 100% pure JSON-RPC.
    const toStderr = (...items) => {
      process.stderr.write(`${items.map((x) => String(x)).join(' ')}\n`);
    };
    console.log = toStderr;
    console.info = toStderr;
    console.warn = toStderr;
    console.debug = toStderr;

    startStdioServer();
  }
}
