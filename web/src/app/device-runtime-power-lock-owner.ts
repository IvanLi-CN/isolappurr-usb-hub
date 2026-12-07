/**
 * Power-lock owner identity and resume-window persistence for the device runtime.
 */

const POWER_LOCK_OWNER_STORAGE_KEY = "isolapurr.runtime.power-lock-owners.v1";
const POWER_LOCK_RESUME_WINDOW_MS = 15_000;

type PowerLockOwnerRecord = {
  ownerId: number;
  resumeUntilMs: number;
  updatedAtMs: number;
};

function createPowerLockOwner(): number {
  return Math.floor(Math.random() * 0x7fffffff) + 1;
}

const powerLockOwners = new Map<string, number>();

function readPowerLockOwnerRecords(): Record<string, PowerLockOwnerRecord> {
  if (
    typeof window === "undefined" ||
    typeof window.localStorage === "undefined"
  ) {
    return {};
  }
  const raw = window.localStorage.getItem(POWER_LOCK_OWNER_STORAGE_KEY);
  if (!raw) {
    return {};
  }
  try {
    const parsed = JSON.parse(raw) as Record<
      string,
      Partial<PowerLockOwnerRecord>
    >;
    const next: Record<string, PowerLockOwnerRecord> = {};
    for (const [deviceKey, record] of Object.entries(parsed)) {
      if (
        typeof record.ownerId !== "number" ||
        !Number.isInteger(record.ownerId) ||
        record.ownerId <= 0 ||
        typeof record.resumeUntilMs !== "number" ||
        typeof record.updatedAtMs !== "number"
      ) {
        continue;
      }
      next[deviceKey] = {
        ownerId: record.ownerId,
        resumeUntilMs: record.resumeUntilMs,
        updatedAtMs: record.updatedAtMs,
      };
    }
    return next;
  } catch {
    return {};
  }
}

function writePowerLockOwnerRecords(
  records: Record<string, PowerLockOwnerRecord>,
): void {
  if (
    typeof window === "undefined" ||
    typeof window.localStorage === "undefined"
  ) {
    return;
  }
  window.localStorage.setItem(
    POWER_LOCK_OWNER_STORAGE_KEY,
    JSON.stringify(records),
  );
}

function updatePowerLockOwnerRecord(
  deviceKey: string,
  update: (current: PowerLockOwnerRecord | null) => PowerLockOwnerRecord | null,
): PowerLockOwnerRecord | null {
  const records = readPowerLockOwnerRecords();
  const current = records[deviceKey] ?? null;
  const next = update(current);
  if (next) {
    records[deviceKey] = next;
  } else {
    delete records[deviceKey];
  }
  writePowerLockOwnerRecords(records);
  return next;
}

export function getStablePowerLockOwner(deviceKey: string): number {
  const stored = readPowerLockOwnerRecords()[deviceKey];
  if (stored?.ownerId) {
    if (powerLockOwners.get(deviceKey) !== stored.ownerId) {
      powerLockOwners.set(deviceKey, stored.ownerId);
    }
    return stored.ownerId;
  }
  const existing = powerLockOwners.get(deviceKey);
  if (existing) {
    return existing;
  }
  const owner = createPowerLockOwner();
  const persisted = updatePowerLockOwnerRecord(deviceKey, (current) => {
    if (current) {
      return current;
    }
    return {
      ownerId: owner,
      resumeUntilMs: 0,
      updatedAtMs: Date.now(),
    };
  }) ?? {
    ownerId: owner,
    resumeUntilMs: 0,
    updatedAtMs: Date.now(),
  };
  const stable =
    readPowerLockOwnerRecords()[deviceKey]?.ownerId ?? persisted.ownerId;
  powerLockOwners.set(deviceKey, stable);
  return stable;
}

export function canResumePowerLock(
  deviceKey: string,
  now = Date.now(),
): boolean {
  const record = readPowerLockOwnerRecords()[deviceKey];
  return Boolean(record && record.resumeUntilMs > now);
}

export function markPowerLockHeld(deviceKey: string, now = Date.now()): void {
  const ownerId = getStablePowerLockOwner(deviceKey);
  updatePowerLockOwnerRecord(deviceKey, () => ({
    ownerId,
    resumeUntilMs: now + POWER_LOCK_RESUME_WINDOW_MS,
    updatedAtMs: now,
  }));
}

export function clearPowerLockResume(deviceKey: string): void {
  const ownerId = getStablePowerLockOwner(deviceKey);
  updatePowerLockOwnerRecord(deviceKey, () => ({
    ownerId,
    resumeUntilMs: 0,
    updatedAtMs: Date.now(),
  }));
}
