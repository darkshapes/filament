// Minimal CLI argument parser for `fila`.
// Supports flags (--flag), key=value, key value, and positional args.
// One dependency only: none (zero external deps beyond semantic-core).

export type ArgMap = Map<string, string | true>;
export type ParseResult = { args: ArgMap; positionals: string[] };

export function parseArgs(argv: string[]): ParseResult {
  const args = new Map<string, string | true>();
  const positionals: string[] = [];

  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (!arg.startsWith("--")) {
      positionals.push(arg);
      continue;
    }

    const body = arg.slice(2);
    const eqIdx = body.indexOf("=");
    if (eqIdx !== -1) {
      const key = body.slice(0, eqIdx);
      const value = body.slice(eqIdx + 1);
      args.set(key, value);
      continue;
    }

    // `--flag value` unless the next token also starts with `--`
    const next = argv[i + 1];
    if (next !== undefined && !next.startsWith("--")) {
      args.set(body, next);
      i++;
    } else {
      args.set(body, true);
    }
  }

  return { args, positionals };
}

/** Get a string arg, throwing if missing. */
export function requiredString(args: ArgMap, key: string): string {
  const v = args.get(key);
  if (v === undefined || v === true) {
    throw new Error(`Missing required option: --${key}`);
  }
  return v;
}

/** Get an optional string arg. */
export function optionalString(args: ArgMap, key: string): string | undefined {
  const v = args.get(key);
  if (v === undefined || v === true) return undefined;
  return v;
}

/** Get a boolean flag. */
export function flag(args: ArgMap, key: string): boolean {
  return args.get(key) === true;
}

/** Split a comma-separated option into a trimmed, non-empty array. */
export function commaList(value: string): string[] {
  return value.split(",").map((s) => s.trim()).filter(Boolean);
}
