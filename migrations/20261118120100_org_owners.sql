-- org_owners: organizations record no creator, so the earliest org_admin of
-- each organization without an owner becomes its org_owner.

UPDATE public.organization_memberships
SET role = 'org_owner', updated_at = NOW()
WHERE id IN (
    SELECT DISTINCT ON (organization_id) id
    FROM public.organization_memberships
    WHERE role = 'org_admin'
      AND organization_id NOT IN (
          SELECT organization_id
          FROM public.organization_memberships
          WHERE role = 'org_owner'
      )
    ORDER BY organization_id, created_at, id
);
