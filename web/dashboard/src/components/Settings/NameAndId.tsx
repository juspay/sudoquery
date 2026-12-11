import { Box, Typography } from '@mui/material';
import { CopyableId } from '../shared/CopyableId';

interface NameAndIdProps {
  noun: 'Organization' | 'Workspace';
  name: string;
  id: string;
  /** Where the id is used, e.g. "in API calls and the SDK". */
  usage: string;
}

/**
 * An organization's or workspace's name and id, read-only: neither can change
 * after creation. The name a user picks is the id, so they normally match and
 * show once; ones created when ids were generated show both.
 */
export function NameAndId({ noun, name, id, usage }: NameAndIdProps) {
  const lowerNoun = noun.toLowerCase();

  if (name === id) {
    return (
      <CopyableId
        label={`${noun} name`}
        value={id}
        helperText={`Also the ${lowerNoun}'s ID ${usage}, so it can't be changed.`}
      />
    );
  }

  return (
    <Box sx={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
      <Box>
        <Typography variant="body2" sx={{ mb: 0.5 }}>
          {noun} name
        </Typography>
        <Typography variant="body2" color="text.primary">
          {name}
        </Typography>
      </Box>
      <CopyableId
        label={`${noun} ID`}
        value={id}
        helperText={`Identifies your ${lowerNoun} ${usage}. It can't be changed.`}
      />
    </Box>
  );
}
