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
import { useWorkspace } from '../../contexts/WorkspaceContext';
import type { Workspace } from '../../services/workspaceService';
import { apiErrorMessage } from '../../services/apiClient';
import { useNameAvailability } from '../../hooks/useNameAvailability';
import { ResourceNameField } from '../shared/ResourceNameField';

interface CreateWorkspaceDialogProps {
  open: boolean;
  onClose: () => void;
  onSuccess: (workspace: Workspace) => void;
}

export function CreateWorkspaceDialog({ open, onClose, onSuccess }: CreateWorkspaceDialogProps) {
  const { createWorkspace } = useWorkspace();
  const [name, setName] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const { status, recheck } = useNameAvailability('workspace', name);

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
      const workspace = await createWorkspace(name);
      onSuccess(workspace);
      handleClose();
    } catch (err) {
      setError(apiErrorMessage(err, 'Failed to create workspace'));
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
      <DialogTitle>Create Workspace</DialogTitle>
      <DialogContent>
        <Box sx={{ pt: 1 }}>
          {error && <Alert severity="error" sx={{ mb: 2 }}>{error}</Alert>}
          <ResourceNameField
            label="Workspace name"
            value={name}
            onChange={handleNameChange}
            status={status}
            onRetry={recheck}
            onSubmit={handleSubmit}
            placeholder="web-shop"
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
