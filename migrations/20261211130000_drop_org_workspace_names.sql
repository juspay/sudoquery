-- drop_org_workspace_names: an org's or workspace's id is the name its creator
-- picked, so the separate `name` column is gone. Ones created before user-chosen
-- ids lose their display name and are shown by their id from now on.

ALTER TABLE public.organizations DROP COLUMN name;
ALTER TABLE public.workspaces DROP COLUMN name;
