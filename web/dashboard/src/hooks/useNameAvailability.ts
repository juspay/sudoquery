import { useEffect, useState } from 'react';
import { organizationService } from '../services/organizationService';
import { workspaceService } from '../services/workspaceService';
import { resourceNameProblem, type NameAvailability } from '../utils/resourceName';

type ResourceKind = 'organization' | 'workspace';

/** How long typing has to pause before the server is asked. */
const CHECK_DELAY_MS = 300;

export type NameStatus =
  | { state: 'empty' }
  | { state: 'invalid'; message: string }
  | { state: 'checking' }
  | { state: 'available' }
  | { state: 'unavailable'; message: string }
  | { state: 'failed'; message: string };

const CHECKS: Record<ResourceKind, (name: string) => Promise<NameAvailability>> = {
  organization: (name) => organizationService.checkAvailability(name),
  workspace: (name) => workspaceService.checkAvailability(name),
};

/** A checked name's status, tagged with what was checked so a stale answer is never shown. */
interface CheckResult {
  kind: ResourceKind;
  name: string;
  attempt: number;
  status: NameStatus;
}

/**
 * Whether `name` can be used for a new organization or workspace: checked
 * locally against the id rule as the user types, then, once typing pauses,
 * with the server (which also knows the taken and reserved names).
 *
 * `recheck` asks the server again, e.g. after creating failed because
 * someone else took the name in the meantime.
 */
export function useNameAvailability(
  kind: ResourceKind,
  name: string,
): { status: NameStatus; recheck: () => void } {
  const [result, setResult] = useState<CheckResult | null>(null);
  const [attempt, setAttempt] = useState(0);

  const problem = name === '' ? null : resourceNameProblem(name);

  useEffect(() => {
    if (name === '' || problem) return;
    let cancelled = false;
    const timer = setTimeout(async () => {
      let status: NameStatus;
      try {
        const answer = await CHECKS[kind](name);
        status = answer.available
          ? { state: 'available' }
          : { state: 'unavailable', message: answer.message ?? unavailableMessage(name, answer.reason) };
      } catch {
        status = { state: 'failed', message: "Couldn't check whether this name is available." };
      }
      if (!cancelled) setResult({ kind, name, attempt, status });
    }, CHECK_DELAY_MS);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [kind, name, problem, attempt]);

  let status: NameStatus;
  if (name === '') {
    status = { state: 'empty' };
  } else if (problem) {
    status = { state: 'invalid', message: problem };
  } else if (result && result.kind === kind && result.name === name && result.attempt === attempt) {
    status = result.status;
  } else {
    status = { state: 'checking' };
  }

  return { status, recheck: () => setAttempt((n) => n + 1) };
}

function unavailableMessage(name: string, reason: NameAvailability['reason']): string {
  switch (reason) {
    case 'taken':
      return `${name} is already taken.`;
    case 'reserved':
      return `${name} is reserved.`;
    default:
      return `${name} can't be used.`;
  }
}
