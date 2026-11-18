<script lang="ts">
	import { onDestroy } from 'svelte';
	import { torrents, type TorrentQuery } from '$lib/stores/torrents.svelte';

	const FIELDS: { value: TorrentQuery['text_field']; label: string }[] = [
		{ value: 'name', label: 'Name' },
		{ value: 'save_path', label: 'Path' },
		{ value: 'hash', label: 'Hash' }
	];

	let localText = $state(torrents.query.text);
	let localField = $state(torrents.query.text_field);
	let debounceTimer: ReturnType<typeof setTimeout> | null = null;

	function schedule() {
		if (debounceTimer) clearTimeout(debounceTimer);
		debounceTimer = setTimeout(() => {
			void torrents.setQuery({ text: localText, text_field: localField });
		}, 250);
	}

	function onFieldChange(e: Event) {
		const target = e.currentTarget as HTMLSelectElement;
		localField = target.value as TorrentQuery['text_field'];
		schedule();
	}

	function handleInput(e: Event) {
		const target = e.currentTarget as HTMLInputElement;
		localText = target.value;
		schedule();
	}

	function clear() {
		localText = '';
		void torrents.setQuery({ text: '' });
	}

	onDestroy(() => {
		if (debounceTimer) clearTimeout(debounceTimer);
	});
</script>

<label class="text-filter">
	<span class="label">Search</span>
	<div class="row">
		<select aria-label="Search field" value={localField} onchange={onFieldChange}>
			{#each FIELDS as field (field.value)}
				<option value={field.value}>{field.label}</option>
			{/each}
		</select>
		<input
			type="search"
			placeholder="Type to filter…"
			value={localText}
			oninput={handleInput}
			aria-label="Filter text"
		/>
		{#if localText}
			<button type="button" class="clear" onclick={clear} aria-label="Clear filter">
				<span class="material-icons" aria-hidden="true">close</span>
			</button>
		{/if}
	</div>
</label>

<style>
	.text-filter {
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
	}

	.label {
		font-size: var(--cui-text-xs);
		color: var(--cui-text-secondary);
		text-transform: uppercase;
		letter-spacing: 0.08em;
	}

	.row {
		display: flex;
		gap: 0.25rem;
		align-items: stretch;
		background: var(--cui-input-bg);
		border: 1px solid var(--cui-input-border);
		border-radius: var(--cui-radius-sm);
		min-height: 44px;
	}

	.row:focus-within {
		border-color: var(--cui-input-focus);
		box-shadow: 0 0 0 1px var(--cui-input-focus);
	}

	select,
	input {
		background: transparent;
		color: var(--cui-text-primary);
		border: 0;
		outline: 0;
		font: inherit;
		padding: 0.5rem 0.6rem;
		min-height: 44px;
	}

	select {
		border-right: 1px solid var(--cui-glass-border);
		min-width: 5.5rem;
	}

	input {
		flex: 1;
		min-width: 0;
	}

	.clear {
		display: flex;
		align-items: center;
		justify-content: center;
		min-width: 44px;
		background: transparent;
		border: 0;
		color: var(--cui-text-secondary);
		cursor: pointer;
	}

	.clear:hover {
		color: var(--cui-text-primary);
	}
</style>
