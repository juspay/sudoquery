-- openfga_roles: the roles of the OpenFGA model (crates/dashboard-server/src/authz/model.fga).
-- A new enum value cannot be used in the transaction that adds it, so
-- choosing each org's owner is the next migration.

ALTER TYPE public.org_role ADD VALUE IF NOT EXISTS 'org_owner' BEFORE 'org_admin';
ALTER TYPE public.org_role ADD VALUE IF NOT EXISTS 'org_writer' AFTER 'org_admin';
ALTER TYPE public.workspace_role ADD VALUE IF NOT EXISTS 'workspace_writer' AFTER 'workspace_admin';
