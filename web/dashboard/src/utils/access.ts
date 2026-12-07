export function isAdminAccess(accessLevel?: string): boolean {
  return accessLevel === 'org_owner' || (accessLevel?.includes('admin') ?? false);
}
