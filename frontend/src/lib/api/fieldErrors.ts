import { ApiError } from './errors';

/** Field name → message, as shown next to form fields. */
export type FieldErrors = Record<string, string>;

/**
 * The field-level problems of a `422 invalid` answer, or `null` when the error
 * is something else (the caller shows it as a general message).
 */
export function fieldErrorsOf(error: unknown): FieldErrors | null {
  if (!(error instanceof ApiError) || error.code !== 'invalid') return null;
  const errors: FieldErrors = {};
  for (const problem of error.fields) errors[problem.field] ??= problem.message;
  return errors;
}

/** A message for people, from any thrown value. */
export function messageOf(error: unknown, fallback = 'Something went wrong.'): string {
  if (error instanceof ApiError) return error.message;
  return fallback;
}
