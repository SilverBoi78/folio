const USEFUL = /\.(md|markdown|png|jpe?g|gif|webp|avif)$/i;
const MAX_FILE = 25 * 1024 * 1024;

export interface PickedFolder {
  name: string;
  files: { path: string; size: number; modified: number }[];
  bytes: Uint8Array;
}

export function save(name: string, bytes: Uint8Array) {
  const url = URL.createObjectURL(new Blob([bytes as BlobPart]));
  const link = document.createElement('a');
  link.href = url;
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 60_000);
}

export function pickFolder(): Promise<PickedFolder | null> {
  return new Promise((resolve, reject) => {
    const input = document.createElement('input');
    input.type = 'file';
    input.multiple = true;
    input.webkitdirectory = true;
    input.oncancel = () => resolve(null);
    input.onchange = () => {
      const picked = [...(input.files ?? [])];
      if (picked.length) read(picked).then(resolve, reject);
      else resolve(null);
    };
    input.click();
  });
}

async function read(picked: File[]): Promise<PickedFolder> {
  const useful = picked.filter((f) => USEFUL.test(f.name) && f.size <= MAX_FILE);
  const parts = await Promise.all(useful.map(async (f) => new Uint8Array(await f.arrayBuffer())));
  const bytes = new Uint8Array(parts.reduce((sum, p) => sum + p.length, 0));
  let at = 0;
  for (const part of parts) {
    bytes.set(part, at);
    at += part.length;
  }
  const [name = 'Imported notes'] = (picked[0].webkitRelativePath || '').split('/').filter(Boolean);
  return {
    name,
    files: useful.map((f, i) => ({
      path: f.webkitRelativePath.split('/').slice(1).join('/') || f.name,
      size: parts[i].length,
      modified: f.lastModified,
    })),
    bytes,
  };
}
