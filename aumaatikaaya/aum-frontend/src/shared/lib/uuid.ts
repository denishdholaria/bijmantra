export function generateUuid7(): string {
  const bytes = new Uint8Array(16);

  if (typeof crypto !== 'undefined' && typeof crypto.getRandomValues === 'function') {
    crypto.getRandomValues(bytes);
  } else {
    for (let index = 0; index < bytes.length; index += 1) {
      bytes[index] = Math.floor(Math.random() * 256);
    }
  }

  const timestamp = BigInt(Date.now());
  bytes[0] = Number((timestamp >> 40n) & 0xffn);
  bytes[1] = Number((timestamp >> 32n) & 0xffn);
  bytes[2] = Number((timestamp >> 24n) & 0xffn);
  bytes[3] = Number((timestamp >> 16n) & 0xffn);
  bytes[4] = Number((timestamp >> 8n) & 0xffn);
  bytes[5] = Number(timestamp & 0xffn);
  bytes[6] = (bytes[6] & 0x0f) | 0x70;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;

  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0'))
    .join('')
    .replace(/^(.{8})(.{4})(.{4})(.{4})(.{12})$/, '$1-$2-$3-$4-$5');
}

export function generateIdempotencyKey(prefix: string): string {
  return `${prefix}-${generateUuid7()}`;
}

export interface CreateRequestIdentity {
  publicId: string;
  idempotencyKey: string;
}

export class StableCreateIdentity {
  private readonly pending = new Map<string, CreateRequestIdentity>();

  get<T>(scope: string, payload: T): CreateRequestIdentity {
    const fingerprint = JSON.stringify(payload) ?? 'undefined';
    const key = `${scope}:${fingerprint}`;
    const existing = this.pending.get(key);
    if (existing) return existing;

    const identity = {
      publicId: generateUuid7(),
      idempotencyKey: generateIdempotencyKey(scope),
    };
    this.pending.set(key, identity);
    return identity;
  }

  clear<T>(scope: string, payload: T): void {
    const fingerprint = JSON.stringify(payload) ?? 'undefined';
    this.pending.delete(`${scope}:${fingerprint}`);
  }
}
