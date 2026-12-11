import type { ReactNode } from 'react';
import { CircularProgress, InputAdornment, Link, TextField } from '@mui/material';
import { Check as CheckIcon } from 'lucide-react';
import type { NameStatus } from '../../hooks/useNameAvailability';
import { RESOURCE_NAME_RULE } from '../../utils/resourceName';
import { fontFamilyMono } from '../../theme/tokens';

interface ResourceNameFieldProps {
  label: string;
  value: string;
  onChange: (value: string) => void;
  /** From `useNameAvailability` for `value`. */
  status: NameStatus;
  /** Asks the server again after a failed availability check. */
  onRetry: () => void;
  /** Called on Enter; the caller decides whether the name can be submitted yet. */
  onSubmit?: () => void;
  placeholder?: string;
  disabled?: boolean;
  autoFocus?: boolean;
}

/**
 * Name input for a new organization or workspace. The name is also its id,
 * so the input is taken exactly as typed (never rewritten) and the helper
 * text reports the id rule, then whether the server will accept the name.
 */
export function ResourceNameField({
  label,
  value,
  onChange,
  status,
  onRetry,
  onSubmit,
  placeholder,
  disabled,
  autoFocus,
}: ResourceNameFieldProps) {
  let helperText: ReactNode;
  let adornment: ReactNode = null;
  switch (status.state) {
    case 'empty':
      helperText = `${RESOURCE_NAME_RULE}. It's also the ID, so it can't be changed later.`;
      break;
    case 'invalid':
    case 'unavailable':
      helperText = status.message;
      break;
    case 'checking':
      helperText = 'Checking availability…';
      adornment = <CircularProgress size={16} aria-label="Checking availability" />;
      break;
    case 'available':
      helperText = `${value} is available.`;
      adornment = <CheckIcon size={18} aria-hidden />;
      break;
    case 'failed':
      helperText = (
        <>
          {status.message}{' '}
          <Link component="button" type="button" variant="caption" onClick={onRetry}>
            Try again
          </Link>
        </>
      );
      break;
  }

  const isError = status.state === 'invalid' || status.state === 'unavailable' || status.state === 'failed';
  const isAvailable = status.state === 'available';

  return (
    <TextField
      label={label}
      value={value}
      onChange={(e) => onChange(e.target.value)}
      onKeyDown={(e) => {
        if (e.key === 'Enter' && onSubmit) {
          e.preventDefault();
          onSubmit();
        }
      }}
      error={isError}
      helperText={helperText}
      placeholder={placeholder}
      disabled={disabled}
      autoFocus={autoFocus}
      required
      fullWidth
      slotProps={{
        htmlInput: {
          spellCheck: false,
          autoComplete: 'off',
          autoCapitalize: 'none',
          autoCorrect: 'off',
          style: { fontFamily: fontFamilyMono },
        },
        input: adornment
          ? {
              endAdornment: (
                <InputAdornment position="end" sx={{ color: isAvailable ? 'success.main' : 'text.secondary' }}>
                  {adornment}
                </InputAdornment>
              ),
            }
          : undefined,
        formHelperText: {
          'aria-live': 'polite',
          sx: isAvailable ? { color: 'success.main' } : undefined,
        },
      }}
    />
  );
}
