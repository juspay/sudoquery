import { useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { Box, Typography, Button, Alert, Paper } from '@mui/material';
import { useOrganization } from '../contexts/OrganizationContext';
import { apiErrorMessage } from '../services/apiClient';
import { useNameAvailability } from '../hooks/useNameAvailability';
import { ResourceNameField } from '../components/shared/ResourceNameField';
import { OnboardingProgressStepper } from '../components/Onboarding/OnboardingProgressStepper';
import { fontFamilyDisplay } from '../theme/tokens';

export default function OnboardingOrgPage() {
  const navigate = useNavigate();
  const { createOrganization } = useOrganization();
  const [name, setName] = useState('');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const { status, recheck } = useNameAvailability('organization', name);

  const canSubmit = status.state === 'available' && !loading;

  const handleChange = (newName: string) => {
    setName(newName);
    setError(null);
  };

  const handleSubmit = async () => {
    if (!canSubmit) return;
    setLoading(true);
    setError(null);
    try {
      await createOrganization(name);
      navigate('/onboarding/workspace', { replace: true });
    } catch (err) {
      setError(apiErrorMessage(err, 'Failed to create organization. Please try again.'));
      // Someone may have taken the name since it was checked.
      recheck();
    } finally {
      setLoading(false);
    }
  };

  return (
    <Box>
      <OnboardingProgressStepper />
      <Paper
        elevation={0}
        sx={{ p: { xs: 3, sm: 5 }, borderRadius: 2, border: '1px solid', borderColor: 'divider', bgcolor: '#fff' }}
      >
        <Typography variant="h3" sx={{ fontFamily: fontFamilyDisplay, fontWeight: 700, mb: 0.75 }}>
          Create your organization
        </Typography>
        <Typography variant="body2" color="text.secondary" sx={{ mb: 3.5 }}>
          An organization groups your workspaces and team members. Its name is also its ID in the SDK and API.
        </Typography>

        {error && (
          <Alert severity="error" sx={{ mb: 2.5, borderRadius: 1 }}>{error}</Alert>
        )}

        <ResourceNameField
          label="Organization name"
          value={name}
          onChange={handleChange}
          status={status}
          onRetry={recheck}
          onSubmit={handleSubmit}
          placeholder="acme"
          disabled={loading}
          autoFocus
        />

        <Button
          variant="contained"
          fullWidth
          size="large"
          onClick={handleSubmit}
          disabled={!canSubmit}
          sx={{ mt: 3, py: 1.5 }}
        >
          {loading ? 'Creating…' : 'Continue'}
        </Button>
      </Paper>
    </Box>
  );
}
