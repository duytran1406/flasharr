<script lang="ts">
	import { onMount } from 'svelte';
	import { Button, Modal } from '@media-set/core-ui';
	import {
		addTorrentMagnet,
		torrentCategories,
		torrentTags,
		uploadTorrentFile
	} from '$lib/api/client';
	import type { CategoryDto } from '$lib/api/generated/CategoryDto';
	import type { InstanceDto } from '$lib/api/generated/InstanceDto';
	import { toasts } from '$lib/stores/toasts';
	import { parseMagnet, validateTorrentFile } from './addTorrent';

	interface Props {
		open: boolean;
		instances: InstanceDto[];
		onClose: () => void;
	}

	let { open, instances, onClose }: Props = $props();

	let magnet = $state('');
	let file = $state<File | null>(null);
	let instance = $state('');
	let category = $state('');
	let tags = $state('');
	let savePath = $state('');
	let categories = $state<CategoryDto[]>([]);
	let availableTags = $state<string[]>([]);
	let dragging = $state(false);
	let busy = $state(false);
	let error = $state('');
	let fileInput: HTMLInputElement;

	const instanceId = $derived(instance || instances[0]?.id || '');

	onMount(() => {
		// Options load when the dialog opens; instance list comes from the page.
	});

	$effect(() => {
		if (!open) return;
		instance = instances[0]?.id ?? '';
		void loadOptions();
	});

	async function loadOptions() {
		try {
			const [cats, tagResp] = await Promise.all([
				torrentCategories(instanceId || undefined),
				torrentTags(instanceId || undefined)
			]);
			categories = cats.items;
			availableTags = tagResp.items;
		} catch {
			// Options are best-effort; empty lists still allow manual entry.
		}
	}

	export function prefill(data: { magnet?: string; file?: File }) {
		if (data.magnet) magnet = data.magnet;
		if (data.file) file = data.file;
	}

	function pickFile(f: File | null) {
		if (!f) return;
		const check = validateTorrentFile(f);
		if (!check.ok) {
			error = check.problem === 'too_large' ? 'File exceeds 10 MiB.' : 'Choose a .torrent file.';
			return;
		}
		file = f;
		magnet = '';
		error = '';
	}

	function onDrop(e: DragEvent) {
		e.preventDefault();
		dragging = false;
		pickFile(e.dataTransfer?.files?.[0] ?? null);
	}

	function onFileChange(e: Event) {
		const target = e.currentTarget as HTMLInputElement;
		pickFile(target.files?.[0] ?? null);
	}

	async function submit() {
		error = '';
		busy = true;
		try {
			const opts = {
				instance: instanceId || undefined,
				category: category || undefined,
				tags: tags || undefined,
				save_path: savePath || undefined
			};
			if (file) {
				await uploadTorrentFile(file, opts);
				toasts.success('Added torrent.');
			} else {
				const parsed = parseMagnet(magnet);
				if (!parsed.ok) {
					error = parsed.problem === 'empty' ? 'Enter a magnet URI or file.' : 'Invalid magnet URI.';
					return;
				}
				await addTorrentMagnet({
					magnet: parsed.uri,
					instance: opts.instance ?? null,
					category: opts.category ?? null,
					tags: opts.tags ?? null,
					save_path: opts.save_path ?? null
				});
				toasts.success('Added torrent.');
			}
			reset();
			onClose();
		} catch (err) {
			if (err && typeof err === 'object' && 'status' in err && err.status === 409) {
				error = 'Already in qBittorrent.';
			} else {
				error = err instanceof Error ? err.message : String(err);
			}
		} finally {
			busy = false;
		}
	}

	function reset() {
		magnet = '';
		file = null;
		category = '';
		tags = '';
		savePath = '';
		error = '';
	}

	function close() {
		if (busy) return;
		onClose();
	}
</script>

<Modal {open} onClose={close} maxWidth="520px" ariaLabel="Add torrent">
	{#snippet header()}
		<h2>Add torrent</h2>
		<button class="close-btn" aria-label="Close" onclick={close}>
			<span class="material-icons" aria-hidden="true">close</span>
		</button>
	{/snippet}

	{#snippet children()}
		<div
			class="drop-zone"
			class:dragging
			ondragover={(e) => {
				e.preventDefault();
				dragging = true;
			}}
			ondragleave={() => (dragging = false)}
			ondrop={onDrop}
			role="presentation"
		>
			<span class="material-icons" aria-hidden="true">upload_file</span>
			{#if file}
				<span class="file-name">{file.name}</span>
			{:else}
				<span>Drop a .torrent file here, or choose one</span>
			{/if}
			<input
				bind:this={fileInput}
				type="file"
				accept=".torrent"
				onchange={onFileChange}
				aria-label="Choose .torrent file"
			/>
			<button type="button" class="choose-btn" onclick={() => fileInput.click()}>Choose file</button>
		</div>

		<label class="field">
			<span>Or paste a magnet URI</span>
			<input type="text" bind:value={magnet} placeholder="magnet:?xt=urn:btih:…" />
		</label>

		<div class="field-row">
			<label class="field">
				<span>Instance</span>
				<select bind:value={instance} onchange={() => void loadOptions()}>
					<option value="">Default</option>
					{#each instances as inst (inst.id)}
						<option value={inst.id}>{inst.name}</option>
					{/each}
				</select>
			</label>
			<label class="field">
				<span>Category</span>
				<select bind:value={category}>
					<option value="">None</option>
					{#each categories as cat (cat.name)}
						<option value={cat.name}>{cat.name}</option>
					{/each}
				</select>
			</label>
		</div>

		<label class="field">
			<span>Tags</span>
			<input type="text" bind:value={tags} placeholder="comma, separated, tags" list="tag-options" />
			<datalist id="tag-options">
				{#each availableTags as tag (tag)}
					<option value={tag}></option>
				{/each}
			</datalist>
		</label>

		<label class="field">
			<span>Save path override</span>
			<input type="text" bind:value={savePath} placeholder="Use instance default" />
		</label>

		{#if error}
			<p class="error" role="alert">{error}</p>
		{/if}
	{/snippet}

	{#snippet footer()}
		<div class="actions">
			<Button variant="ghost" onclick={close} disabled={busy}>Cancel</Button>
			<Button variant="primary" onclick={() => void submit()} loading={busy}>Add</Button>
		</div>
	{/snippet}
</Modal>

<style>
	.drop-zone {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 0.5rem;
		padding: 1.5rem;
		border: 2px dashed var(--cui-glass-border);
		border-radius: var(--cui-radius-md);
		color: var(--cui-text-secondary);
		font-size: var(--cui-text-sm);
		margin-bottom: 1rem;
	}

	.drop-zone.dragging {
		border-color: var(--cui-primary);
		background: var(--cui-surface-focus);
	}

	.drop-zone input[type='file'] {
		display: none;
	}

	.file-name {
		color: var(--cui-text-primary);
		font-weight: 600;
	}

	.choose-btn {
		min-height: 44px;
		padding: 0 1rem;
		background: var(--cui-surface-2);
		border: 1px solid var(--cui-glass-border);
		border-radius: var(--cui-radius-sm);
		color: var(--cui-text-primary);
		cursor: pointer;
	}

	.field {
		display: flex;
		flex-direction: column;
		gap: 0.35rem;
		margin-bottom: 0.85rem;
		flex: 1;
	}

	.field span {
		font-size: var(--cui-text-xs);
		color: var(--cui-text-secondary);
		font-weight: 600;
	}

	.field input,
	.field select {
		min-height: 44px;
		padding: 0 0.6rem;
		background: var(--cui-input-bg);
		border: 1px solid var(--cui-input-border);
		border-radius: var(--cui-radius-sm);
		color: var(--cui-text-primary);
		font: inherit;
		font-size: var(--cui-text-sm);
	}

	.field-row {
		display: flex;
		gap: 0.75rem;
	}

	.error {
		margin: 0;
		color: var(--cui-danger);
		font-size: var(--cui-text-sm);
	}

	.actions {
		display: flex;
		justify-content: flex-end;
		gap: 0.5rem;
	}
</style>
