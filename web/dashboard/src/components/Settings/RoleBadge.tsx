import { Chip, Box } from '@mui/material';
import { ShieldAlert, ShieldCheck, User } from 'lucide-react';
import { colorBluePale, colorBlueLight, colorRosePale, colorRoseDark, colorCream3, colorInk60 } from '../../theme/tokens';

export type RoleType =
  | 'super_admin'
  | 'org_owner'
  | 'org_admin'
  | 'org_writer'
  | 'org_user'
  | 'workspace_admin'
  | 'workspace_writer'
  | 'workspace_user';

interface RoleBadgeProps {
  role: RoleType;
  size?: 'small' | 'medium';
}

const roleConfig: Record<RoleType, { label: string; bg: string; color: string; icon: React.ReactNode }> = {
  super_admin: { label: 'Super Admin', bg: colorRosePale, color: colorRoseDark, icon: <ShieldAlert size={14} /> },
  org_owner: { label: 'Org Owner', bg: colorBluePale, color: colorBlueLight, icon: <ShieldCheck size={14} /> },
  org_admin: { label: 'Org Admin', bg: colorBluePale, color: colorBlueLight, icon: <ShieldCheck size={14} /> },
  org_writer: { label: 'Org Writer', bg: colorCream3, color: colorInk60, icon: <User size={14} /> },
  org_user: { label: 'Org Member', bg: colorCream3, color: colorInk60, icon: <User size={14} /> },
  workspace_admin: { label: 'Workspace Admin', bg: colorBluePale, color: colorBlueLight, icon: <ShieldCheck size={14} /> },
  workspace_writer: { label: 'Workspace Writer', bg: colorCream3, color: colorInk60, icon: <User size={14} /> },
  workspace_user: { label: 'Workspace Member', bg: colorCream3, color: colorInk60, icon: <User size={14} /> },
};

export function RoleBadge({ role, size = 'small' }: RoleBadgeProps) {
  const config = roleConfig[role];
  if (!config) return null;

  return (
    <Chip
      size={size}
      label={
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.5, fontWeight: 600 }}>
          {config.icon}
          <span>{config.label}</span>
        </Box>
      }
      sx={{
        bgcolor: config.bg,
        color: config.color,
        borderRadius: 1,
        height: size === 'small' ? 24 : 32,
        '& .MuiChip-label': {
          px: 1,
        },
      }}
    />
  );
}
