/**
 * Organization and workspace names.
 *
 * The name a user picks is also the organization's or workspace's id: it is
 * sent as `x-org-id` / `x-workspace-id`, and a workspace's ClickHouse
 * database, Kafka topic and OpenSearch data stream are named after it. So it
 * has to follow the server's id rule exactly, and it can never change.
 */

/**
 * The server's id rule: 3–30 characters of `a-z`, `0-9` and `-`, starting
 * with a letter and ending with a letter or digit.
 */
const RESOURCE_NAME_PATTERN = /^[a-z][a-z0-9-]{1,28}[a-z0-9]$/;
const MIN_LENGTH = 3;
const MAX_LENGTH = 30;

/** The id rule in words, for helper text. */
export const RESOURCE_NAME_RULE =
  '3–30 lowercase letters, digits or hyphens, starting with a letter';

/** The server's answer to "can I create an organization/workspace with this name?". */
export interface NameAvailability {
  name: string;
  available: boolean;
  reason?: 'invalid' | 'reserved' | 'taken';
  message?: string;
}

export function isValidResourceName(value: string): boolean {
  return RESOURCE_NAME_PATTERN.test(value);
}

/**
 * Why `value` breaks the id rule, as an instruction the user can act on, or
 * `null` when it follows the rule. Reports one problem at a time.
 */
export function resourceNameProblem(value: string): string | null {
  if (RESOURCE_NAME_PATTERN.test(value)) return null;
  if (value === '') return 'Enter a name.';
  if (/[A-Z]/.test(value)) return 'Use lowercase letters only.';
  if (/\s/.test(value)) return 'Use hyphens instead of spaces.';
  if (/[^a-z0-9-]/.test(value)) return 'Use only lowercase letters, digits and hyphens.';
  if (!/^[a-z]/.test(value)) return 'Start with a letter.';
  if (value.length < MIN_LENGTH) return `Use at least ${MIN_LENGTH} characters.`;
  if (value.length > MAX_LENGTH) return `Use at most ${MAX_LENGTH} characters.`;
  return 'End with a letter or digit.';
}
