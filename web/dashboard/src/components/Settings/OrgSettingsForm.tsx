import { Box, Typography } from '@mui/material';
import { useOrganization } from '../../contexts/OrganizationContext';
import { CopyableId } from '../shared/CopyableId';
import { colorInk, colorCream2 } from '../../theme/tokens';

export function OrgSettingsForm() {
  const { currentOrganization } = useOrganization();

  if (!currentOrganization) return null;

  return (
    <Box sx={{ p: { xs: 3, sm: 4 }, border: `1px solid ${colorCream2}`, borderRadius: 2, bgcolor: '#fff' }}>
      <Typography variant="h6" color={colorInk} mb={3}>
        General Information
      </Typography>

      <Box sx={{ maxWidth: 480 }}>
        <CopyableId
          label="Organization name"
          value={currentOrganization.id}
          helperText="Also the organization's ID in API calls and the SDK, so it can't be changed."
        />
      </Box>
    </Box>
  );
}
