import { apiClient } from './apiClient';
import type { NameAvailability } from '../utils/resourceName';

type AccessLevel =
  | 'org_admin'
  | 'org_user'
  | 'workspace_workspace_admin'
  | 'workspace_workspace_user';

export interface Organization {
  /** Chosen by its creator; also what the UI shows as its name. */
  id: string;
  created_at: string;
  /** How the current user has access to this organization */
  access_level?: AccessLevel;
}

interface OrgMember {
  user_id: string;
  email: string;
  username: string;
  role: 'org_admin' | 'org_user';
}

interface CreateOrganizationRequest {
  id: string;
}

interface AddOrgMemberRequest {
  user_id: string;
  role: 'org_admin' | 'org_user';
}

export const organizationService = {
  /**
   * Create a new organization
   * User becomes org_admin automatically
   */
  async create(data: CreateOrganizationRequest): Promise<Organization> {
    return apiClient.post('/organizations', data);
  },

  /**
   * Whether `id` can be used for a new organization: it must follow the id
   * rule and never have been used.
   */
  async checkAvailability(id: string): Promise<NameAvailability> {
    return apiClient.get('/organizations/availability', { id });
  },

  /**
   * List all organizations the current user belongs to
   */
  async list(): Promise<Organization[]> {
    return apiClient.get('/my/organizations');
  },

  /**
   * Get organization by ID (requires X-Organization-Id header)
   */
  async get(organizationId: string): Promise<Organization> {
    return apiClient.get(`/organizations/${organizationId}`, {}, {
      headers: { 'X-Organization-Id': organizationId },
    });
  },

  /**
   * Delete organization (soft delete, requires org_admin)
   */
  async delete(organizationId: string): Promise<void> {
    console.log('[organizationService] delete called with:', organizationId);
    await apiClient.delete('/organization', {
      headers: { 'X-Organization-Id': organizationId },
    });
    console.log('[organizationService] delete completed');
  },

  /**
   * List organization members
   */
  async listMembers(organizationId: string): Promise<OrgMember[]> {
    return apiClient.get('/organization/members', {}, {
      headers: { 'X-Organization-Id': organizationId },
    });
  },

  /**
   * Add member to organization
   */
  async addMember(organizationId: string, data: AddOrgMemberRequest): Promise<OrgMember> {
    return apiClient.post('/organization/members', data, {
      headers: { 'X-Organization-Id': organizationId },
    });
  },

  /**
   * Remove member from organization
   */
  async removeMember(organizationId: string, userId: string): Promise<void> {
    await apiClient.delete(`/organization/members/${userId}`, {
      headers: { 'X-Organization-Id': organizationId },
    });
  },

  /**
   * Update member role
   */
  async updateMemberRole(organizationId: string, userId: string, role: 'org_admin' | 'org_user'): Promise<void> {
    await apiClient.post(`/organization/members/${userId}/role`, { role }, {
      headers: { 'X-Organization-Id': organizationId },
    });
  },
};
