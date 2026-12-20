<script lang="ts">
  import { ErrorState } from '@media-set/core-ui';

  interface Props {
    error?: string | null;
    onRetry?: () => void;
  }

  const FALLBACK_MESSAGE =
    'Unable to query release sources. Check your indexer connections in Settings and try again.';

  let { error = FALLBACK_MESSAGE, onRetry }: Props = $props();
</script>

<ErrorState title="Search unavailable" message={error || FALLBACK_MESSAGE} {onRetry} />
