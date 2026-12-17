// Structured console logger used by all `fila` commands.
// Supports progress, error, and debug levels gated by a `--debug` flag.

export type LogLevel = "error" | "warn" | "info" | "debug";

interface LoggerOptions {
  level?: LogLevel;
  quiet?: boolean;
}

const LEVEL_ORDER: Record<LogLevel, number> = {
  error: 0,
  warn: 1,
  info: 2,
  debug: 3,
};

export class Logger {
  private level: LogLevel;
  private quiet: boolean;

  constructor(opts: LoggerOptions = {}) {
    this.level = opts.level ?? "info";
    this.quiet = opts.quiet ?? false;
  }

  setLevel(level: LogLevel): void {
    this.level = level;
  }

  setQuiet(quiet: boolean): void {
    this.quiet = quiet;
  }

  isQuiet(): boolean {
    return this.quiet;
  }

  private shouldLog(level: LogLevel): boolean {
    if (this.quiet && level !== "error") return false;
    return LEVEL_ORDER[level] <= LEVEL_ORDER[this.level];
  }

  private line(level: LogLevel, message: string): void {
    if (!this.shouldLog(level)) return;
    const prefix = new Date().toISOString();
    console.log(`[${prefix}] [${level.toUpperCase()}] ${message}`);
  }

  error(message: string): void {
    this.line("error", message);
  }

  warn(message: string): void {
    this.line("warn", message);
  }

  info(message: string): void {
    this.line("info", message);
  }

  debug(message: string): void {
    this.line("debug", message);
  }

  progress(message: string): void {
    this.line("info", message);
  }
}

export const defaultLogger = new Logger({ level: process.env.FILA_DEBUG ? "debug" : "info" });
