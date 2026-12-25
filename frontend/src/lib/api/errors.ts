/**
 * Errors of the API client.
 *
 * Every failed call becomes one `ApiError`, built from the server's standard
 * error body `{"error": {"code", "message", "details"}}` (docs/refactor/adr/0005).
 */

import type { ErrorCode } from './generated/ErrorCode';
import type { ErrorResponse } from './generated/ErrorResponse';
import type { JsonValue } from './generated/serde_json/JsonValue';

/**
 * The server's error codes, plus two the client adds itself:
 * `network_error` when the server could not be reached, and
 * `unexpected_response` when a reply did not carry the standard error body.
 */
export type ClientErrorCode = ErrorCode | 'network_error' | 'unexpected_response';

/** A validation problem with one field, as sent in `details.fields`. */
export interface FieldProblem {
  field: string;
  message: string;
}

/** A failed API call. */
export class ApiError extends Error {
  readonly code: ClientErrorCode;
  /** HTTP status; 0 when no response was received. */
  readonly status: number;
  readonly details: JsonValue | undefined;

  constructor(code: ClientErrorCode, message: string, status: number, details?: JsonValue) {
    super(message);
    this.name = 'ApiError';
    this.code = code;
    this.status = status;
    this.details = details;
  }

  /** Field-level validation problems, when the server named any. */
  get fields(): FieldProblem[] {
    const details = this.details;
    if (!details || typeof details !== 'object' || Array.isArray(details)) return [];
    const fields = details.fields;
    if (!Array.isArray(fields)) return [];
    return fields.flatMap((item) => (isFieldProblem(item) ? [item] : []));
  }
}

function isFieldProblem(value: unknown): value is FieldProblem {
  if (!value || typeof value !== 'object') return false;
  const candidate = value as Record<string, unknown>;
  return typeof candidate.field === 'string' && typeof candidate.message === 'string';
}

/** True when `value` has the shape of the server's error body. */
export function isErrorResponse(value: unknown): value is ErrorResponse {
  if (!value || typeof value !== 'object') return false;
  const error = (value as Record<string, unknown>).error;
  if (!error || typeof error !== 'object') return false;
  const inner = error as Record<string, unknown>;
  return typeof inner.code === 'string' && typeof inner.message === 'string';
}

/**
 * Builds the `ApiError` for a non-2xx response. Never throws: a body that is not
 * the standard shape (an HTML error page from a proxy, for example) becomes
 * `unexpected_response` with a generic message, and the body is not copied into it.
 */
export async function errorFromResponse(response: Response): Promise<ApiError> {
  let parsed: unknown;
  try {
    parsed = JSON.parse(await response.text());
  } catch {
    parsed = undefined;
  }
  if (isErrorResponse(parsed)) {
    const { code, message, details } = parsed.error;
    return new ApiError(code, message, response.status, details);
  }
  if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
    const detail = (parsed as Record<string, unknown>).detail;
    if (typeof detail === 'string' && detail.trim() !== '') {
      return new ApiError('unexpected_response', detail.trim(), response.status);
    }
    if (Array.isArray(detail) && detail.length > 0) {
      const formatted = detail
        .slice(0, 2)
        .map((item) => {
          if (!item || typeof item !== 'object') return String(item);
          const rec = item as Record<string, unknown>;
          const loc = Array.isArray(rec.loc) ? rec.loc.join('.') : '';
          const msg = typeof rec.msg === 'string' ? rec.msg : '';
          return loc && msg ? `${loc}: ${msg}` : msg || loc;
        })
        .filter(Boolean)
        .join('; ');
      if (formatted) {
        return new ApiError('unexpected_response', formatted, response.status);
      }
    }
  }
  const reason = response.statusText ? ` ${response.statusText}` : '';
  return new ApiError(
    'unexpected_response',
    `The server answered HTTP ${response.status}${reason}.`,
    response.status,
  );
}
