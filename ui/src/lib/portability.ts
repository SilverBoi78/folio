import type { ExportFormat, ExportResult } from './backend';
import { message } from './errors';
import type { AppUi } from './ui.svelte';

export const FORMAT_NAMES: Record<ExportFormat, string> = { markdown: 'Markdown', html: 'HTML' };

export async function exportPage(ui: AppUi, pageId: string, format: ExportFormat) {
  try {
    const result = await ui.workspace.backend.exportPage(pageId, format);
    if (result) ui.notify(`Exported to ${result.path}${withImages(result)}`);
  } catch (e) {
    ui.notify(`Couldn't export the page: ${message(e)}`);
  }
}

export async function sharePage(ui: AppUi, pageId: string, format: ExportFormat) {
  try {
    await ui.flush();
    await ui.workspace.backend.sharePage(pageId, format);
  } catch (e) {
    ui.notify(`Couldn't share the page: ${message(e)}`);
  }
}

export async function exportWorkspace(ui: AppUi, format: ExportFormat) {
  try {
    const result = await ui.workspace.backend.exportWorkspace(format);
    if (result) ui.notify(`Exported ${plural(result.pages, 'page')} to ${result.path}${withImages(result)}`);
  } catch (e) {
    ui.notify(`Couldn't export your pages: ${message(e)}`);
  }
}

export async function importFolder(ui: AppUi) {
  try {
    const result = await ui.workspace.backend.importFolder();
    if (!result) return;
    const images = result.images ? ` and ${plural(result.images, 'image')}` : '';
    const skipped = result.skipped.length
      ? ` ${plural(result.skipped.length, 'file')} couldn't be read (${result.skipped[0]}${result.skipped.length > 1 ? ', …' : ''}).`
      : '';
    ui.notify(`Imported ${plural(result.pages, 'page')}${images}.${skipped}`);
    if (result.skipped.length) console.warn('folio: files skipped during import', result.skipped);
    if (result.rootId && (await ui.workspace.whenPage(result.rootId))) {
      ui.expanded.add(result.rootId);
      ui.open(result.rootId);
    }
  } catch (e) {
    ui.notify(`Couldn't import the folder: ${message(e)}`);
  }
}

export async function printPage(ui: AppUi) {
  try {
    await ui.workspace.backend.print();
  } catch (e) {
    ui.notify(`Couldn't open the print dialog: ${message(e)}`);
  }
}

export function plural(n: number, word: string): string {
  return `${n} ${word}${n === 1 ? '' : 's'}`;
}

function withImages(result: ExportResult): string {
  return result.images ? ` with ${plural(result.images, 'image')}` : '';
}
