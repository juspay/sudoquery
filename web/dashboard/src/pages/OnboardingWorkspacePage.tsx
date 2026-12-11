import { useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { Box, Typography, Button, Alert, Paper } from '@mui/material';
import { useOrganization } from '../contexts/OrganizationContext';
import { useWorkspace } from '../contexts/WorkspaceContext';
import { apiErrorMessage } from '../services/apiClient';
import { useNameAvailability } from '../hooks/useNameAvailability';
import { ResourceNameField } from '../components/shared/ResourceNameField';
import { OnboardingProgressStepper } from '../components/Onboarding/OnboardingProgressStepper';
import { fontFamilyDisplay } from '../theme/tokens';

export default function OnboardingWorkspacePage() {
  const navigate = useNavigate();
  const { currentOrganization } = useOrganization();
  const { createWorkspace } = useWorkspace();

  const [name, setName] = useState('');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const { status, recheck } = useNameAvailability('workspace', name);

  const canSubmit = status.state === 'available' && !loading;

  const handleSubmit = async () => {
    if (!canSubmit) return;
    if (!currentOrganization) {
      setError('Organization not found. Please try again.');
      return;
    }

    setLoading(true);
    setError(null);

    try {
      await createWorkspace(name);
      navigate('/app/chat', { replace: true });
    } catch (err) {
      setError(apiErrorMessage(err, 'Failed to create workspace.'));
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
          Create your first workspace
        </Typography>
        <Typography variant="body2" color="text.secondary" sx={{ mb: 3.5 }}>
          Workspaces contain your analytics configurations, queries, and team access rules. You can create more later.
        </Typography>

        {error && (
          <Alert severity="error" sx={{ mb: 2.5, borderRadius: 1 }}>{error}</Alert>
        )}

        <ResourceNameField
          label="Workspace name"
          value={name}
          onChange={(value) => {
            setName(value);
            setError(null);
          }}
          status={status}
          onRetry={recheck}
          onSubmit={handleSubmit}
          placeholder="e.g. marketing-analytics"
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
