-- user_chosen_ids: org and workspace ids are now picked by the user instead of
-- being a slugified name plus a random suffix, so the minimum length drops
-- from 6 to 3 (^[a-z][a-z0-9-]{1,28}[a-z0-9]$). Existing ids stay valid.

ALTER TABLE public.organizations DROP CONSTRAINT organizations_id_slug_check;
ALTER TABLE public.organizations
    ADD CONSTRAINT organizations_id_slug_check CHECK (id ~ '^[a-z][a-z0-9-]{1,28}[a-z0-9]$');

ALTER TABLE public.workspaces DROP CONSTRAINT workspaces_id_slug_check;
ALTER TABLE public.workspaces
    ADD CONSTRAINT workspaces_id_slug_check CHECK (id ~ '^[a-z][a-z0-9-]{1,28}[a-z0-9]$');
