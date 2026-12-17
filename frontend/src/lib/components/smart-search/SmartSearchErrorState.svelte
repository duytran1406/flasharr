<script lang="ts">
  import { ErrorState } from '@media-set/core-ui';

  interface Props {
    error?: string | null;
    onRetry?: () => void;
  }

  let { error = 'Something went wrong.', onRetry }: Props = $props();
</script>

<ErrorState title="Search unavailable" message={error || 'Something went wrong.'} {onRetry} />
