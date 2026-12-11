import { useState } from 'react';
import {
  Dialog,
  DialogTitle,
  DialogContent,
  DialogActions,
  Button,
  Box,
  Alert,
  CircularProgress,
} from '@mui/material';
import { organizationService, type Organization } from '../../services/organizationService';
import { apiErrorMessage } from '../../services/apiClient';
import { useNameAvailability } from '../../hooks/useNameAvailability';
import { ResourceNameField } from '../shared/ResourceNameField';

interface CreateOrganizationDialogProps {
  open: boolean;
  onClose: () => void;
  onSuccess: (org: Organization) => void;
}

export function CreateOrganizationDialog({ open, onClose, onSuccess }: CreateOrganizationDialogProps) {
  const [name, setName] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const { status, recheck } = useNameAvailability('organization', name);

  const canSubmit = status.state === 'available' && !loading;

  const handleNameChange = (value: string) => {
    setName(value);
    setError(null);
  };

  const handleSubmit = async () => {
    if (!canSubmit) return;

    setLoading(true);
    setError(null);

    try {
      const org = await organizationService.create({ id: name });
      onSuccess(org);
      handleClose();
    } catch (err) {
      setError(apiErrorMessage(err, 'Failed to create organization'));
      // Someone may have taken the name since it was checked.
      recheck();
    } finally {
      setLoading(false);
    }
  };

  const handleClose = () => {
    setName('');
    setError(null);
    onClose();
  };

  return (
    <Dialog open={open} onClose={handleClose} maxWidth="sm" fullWidth>
      <DialogTitle>Create Organization</DialogTitle>
      <DialogContent>
        <Box sx={{ pt: 1, display: 'flex', flexDirection: 'column', gap: 2 }}>
          {error && <Alert severity="error">{error}</Alert>}

          <ResourceNameField
            label="Organization name"
            value={name}
            onChange={handleNameChange}
            status={status}
            onRetry={recheck}
            onSubmit={handleSubmit}
            placeholder="acme"
            disabled={loading}
            autoFocus
          />
        </Box>
      </DialogContent>
      <DialogActions sx={{ px: 3, pb: 2 }}>
        <Button onClick={handleClose} disabled={loading}>
          Cancel
        </Button>
        <Button
          variant="contained"
          onClick={handleSubmit}
          disabled={!canSubmit}
          startIcon={loading ? <CircularProgress size={16} /> : null}
        >
          Create
        </Button>
      </DialogActions>
    </Dialog>
  );
}
