/**
 * Library Write Store (task M7-13, ADR 0013)
 *
 * Mutating operations against the library API: add, edit, delete titles,
 * bulk operations, monitoring, search/refresh/rename, manual import,
 * and file deletion. Read-only data stays in `library.svelte.ts`.
 *
 * Routes:
 *   POST   /api/library/{series|movies}            — add
 *   PATCH  /api/library/{series|movies}/:id        — edit
 *   DELETE /api/library/{series|movies}/:id        — delete
 *   POST   /api/library/{series|movies}/editor     — bulk edit
 *   DELETE /api/library/{series|movies}/editor     — bulk delete
 *   PUT    /api/library/series/:id/monitor         — monitor (series only)
 *   POST   /api/library/{series|movies}/:id/search — search
 *   POST   /api/library/{series|movies}/:id/refresh— refresh
 *   POST   /api/library/{series|movies}/:id/rename — rename
 *   POST   /api/library/{series|movies}/import     — manual import
 *   DELETE /api/library/{series|movies}/files/:id  — delete file
 */

import { post, patch, del, put, delWithBody } from '$lib/api/client';
import { toasts } from './toasts';
import type { AddTitleRequest } from '$lib/api/generated/AddTitleRequest';
import type { EditTitleRequest } from '$lib/api/generated/EditTitleRequest';
import type { BulkEditRequest } from '$lib/api/generated/BulkEditRequest';
import type { BulkDeleteRequest } from '$lib/api/generated/BulkDeleteRequest';
import type { MonitorRequest } from '$lib/api/generated/MonitorRequest';
import type { ManualImportRequest } from '$lib/api/generated/ManualImportRequest';
import type { SearchRequest } from '$lib/api/generated/SearchRequest';
import type { CommandTicketDto } from '$lib/api/generated/CommandTicketDto';
import type { DeleteResultDto } from '$lib/api/generated/DeleteResultDto';
import type { BulkResultDto } from '$lib/api/generated/BulkResultDto';
import type { ImportedFileDto } from '$lib/api/generated/ImportedFileDto';
import type { LibraryKindDto } from '$lib/api/generated/LibraryKindDto';

export type { LibraryKindDto };

function basePath(kind: LibraryKindDto): string {
	return `/api/library/${kind}`;
}

class LibraryWriteStore {
	busy = $state(false);
	error = $state<string | null>(null);

	// --------------------------------------------------------------------------
	// Add
	// --------------------------------------------------------------------------

	async addTitle(kind: LibraryKindDto, body: AddTitleRequest): Promise<CommandTicketDto | null> {
		this.busy = true;
		this.error = null;
		try {
			const ticket = await post<CommandTicketDto>(basePath(kind), body);
			toasts.success(`${kind === 'series' ? 'Series' : 'Movie'} added`);
			return ticket;
		} catch (err) {
			this.error = err instanceof Error ? err.message : 'Failed to add title';
			toasts.error(this.error);
			return null;
		} finally {
			this.busy = false;
		}
	}

	// --------------------------------------------------------------------------
	// Edit
	// --------------------------------------------------------------------------

	async editTitle(
		kind: LibraryKindDto,
		id: number | bigint,
		body: EditTitleRequest
	): Promise<CommandTicketDto | null> {
		this.busy = true;
		this.error = null;
		try {
			const ticket = await patch<CommandTicketDto>(`${basePath(kind)}/${id}`, body);
			toasts.success('Title updated');
			return ticket;
		} catch (err) {
			this.error = err instanceof Error ? err.message : 'Failed to edit title';
			toasts.error(this.error);
			return null;
		} finally {
			this.busy = false;
		}
	}

	// --------------------------------------------------------------------------
	// Delete
	// --------------------------------------------------------------------------

	async deleteTitle(
		kind: LibraryKindDto,
		id: number | bigint,
		deleteFiles: boolean,
		addExclusion: boolean
	): Promise<DeleteResultDto | null> {
		this.busy = true;
		this.error = null;
		try {
			const result = await del<DeleteResultDto>(`${basePath(kind)}/${id}`, {
				query: { delete_files: deleteFiles, add_import_list_exclusion: addExclusion }
			});
			toasts.success(
				deleteFiles
					? `Deleted title and ${result.files_removed} file(s)`
					: 'Title removed from library'
			);
			return result;
		} catch (err) {
			this.error = err instanceof Error ? err.message : 'Failed to delete title';
			toasts.error(this.error);
			return null;
		} finally {
			this.busy = false;
		}
	}

	// --------------------------------------------------------------------------
	// Bulk operations
	// --------------------------------------------------------------------------

	async bulkEdit(kind: LibraryKindDto, body: BulkEditRequest): Promise<BulkResultDto | null> {
		this.busy = true;
		this.error = null;
		try {
			const result = await post<BulkResultDto>(`${basePath(kind)}/editor`, body);
			toasts.success(`${result.changed} title(s) updated`);
			return result;
		} catch (err) {
			this.error = err instanceof Error ? err.message : 'Bulk edit failed';
			toasts.error(this.error);
			return null;
		} finally {
			this.busy = false;
		}
	}

	async bulkDelete(
		kind: LibraryKindDto,
		body: BulkDeleteRequest
	): Promise<DeleteResultDto | null> {
		this.busy = true;
		this.error = null;
		try {
			const result = await delWithBody<DeleteResultDto>(`${basePath(kind)}/editor`, body);
			toasts.success(`Deleted ${result.files_removed} file(s)`);
			return result;
		} catch (err) {
			this.error = err instanceof Error ? err.message : 'Bulk delete failed';
			toasts.error(this.error);
			return null;
		} finally {
			this.busy = false;
		}
	}

	// --------------------------------------------------------------------------
	// Monitor (series only)
	// --------------------------------------------------------------------------

	async setMonitored(
		seriesId: number | bigint,
		body: MonitorRequest
	): Promise<BulkResultDto | null> {
		this.busy = true;
		this.error = null;
		try {
			const result = await put<BulkResultDto>(
				`/api/library/series/${seriesId}/monitor`,
				body
			);
			toasts.success(`Monitoring updated (${result.changed} item(s))`);
			return result;
		} catch (err) {
			this.error = err instanceof Error ? err.message : 'Monitor update failed';
			toasts.error(this.error);
			return null;
		} finally {
			this.busy = false;
		}
	}

	// --------------------------------------------------------------------------
	// Search / Refresh / Rename
	// --------------------------------------------------------------------------

	async search(
		kind: LibraryKindDto,
		id: number | bigint,
		body: SearchRequest
	): Promise<CommandTicketDto | null> {
		this.busy = true;
		this.error = null;
		try {
			const ticket = await post<CommandTicketDto>(
				`${basePath(kind)}/${id}/search`,
				body
			);
			toasts.success('Search started');
			return ticket;
		} catch (err) {
			this.error = err instanceof Error ? err.message : 'Search failed';
			toasts.error(this.error);
			return null;
		} finally {
			this.busy = false;
		}
	}

	async refresh(kind: LibraryKindDto, id: number | bigint): Promise<CommandTicketDto | null> {
		this.busy = true;
		this.error = null;
		try {
			const ticket = await post<CommandTicketDto>(`${basePath(kind)}/${id}/refresh`);
			toasts.success('Refresh started');
			return ticket;
		} catch (err) {
			this.error = err instanceof Error ? err.message : 'Refresh failed';
			toasts.error(this.error);
			return null;
		} finally {
			this.busy = false;
		}
	}

	async rename(kind: LibraryKindDto, id: number | bigint): Promise<CommandTicketDto | null> {
		this.busy = true;
		this.error = null;
		try {
			const ticket = await post<CommandTicketDto>(`${basePath(kind)}/${id}/rename`);
			toasts.success('Rename started');
			return ticket;
		} catch (err) {
			this.error = err instanceof Error ? err.message : 'Rename failed';
			toasts.error(this.error);
			return null;
		} finally {
			this.busy = false;
		}
	}

	// --------------------------------------------------------------------------
	// Manual import
	// --------------------------------------------------------------------------

	async manualImport(
		kind: LibraryKindDto,
		body: ManualImportRequest
	): Promise<ImportedFileDto[] | null> {
		this.busy = true;
		this.error = null;
		try {
			const files = await post<ImportedFileDto[]>(`${basePath(kind)}/import`, body);
			toasts.success(`Imported ${files.length} file(s)`);
			return files;
		} catch (err) {
			this.error = err instanceof Error ? err.message : 'Import failed';
			toasts.error(this.error);
			return null;
		} finally {
			this.busy = false;
		}
	}

	// --------------------------------------------------------------------------
	// File deletion
	// --------------------------------------------------------------------------

	async deleteFile(
		kind: LibraryKindDto,
		fileId: number | bigint
	): Promise<DeleteResultDto | null> {
		this.busy = true;
		this.error = null;
		try {
			const result = await del<DeleteResultDto>(`${basePath(kind)}/files/${fileId}`);
			toasts.success('File deleted');
			return result;
		} catch (err) {
			this.error = err instanceof Error ? err.message : 'File delete failed';
			toasts.error(this.error);
			return null;
		} finally {
			this.busy = false;
		}
	}

	// --------------------------------------------------------------------------
	// Local state
	// --------------------------------------------------------------------------

	reset(): void {
		this.busy = false;
		this.error = null;
	}
}

/** Singleton library write store. */
export const libraryWrite = new LibraryWriteStore();
