/**
 * localStorage keys for the currently selected organization and workspace.
 *
 * Suffixed `_v2`: the v1 keys stored UUIDs, but ids are now short text ids
 * like `acme-store` — a stale UUID never matches, so old sessions fall back to the first
 * organization/workspace instead of restoring a dead selection.
 *
 * Single source of truth: import these instead of inlining the literal key
 * strings, so every reader/writer stays in sync.
 */
export const ORG_STORAGE_KEY = 'current_organization_id_v2';
export const WORKSPACE_STORAGE_KEY = 'current_workspace_id_v2';
