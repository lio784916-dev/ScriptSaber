import type { SaberSide } from "./protocol";

export type PreviewControl = "camera" | "frame" | "swing" | `speed ${SaberSide}` | `pose ${SaberSide}`;

interface PreviewCommandOptions {
  schedule(update: () => Promise<void>): Promise<void>;
  execute(command: string): Promise<unknown>;
  refresh(): Promise<void>;
  onError(error: unknown): void;
}

/** Applies the latest intent per control, sharing one scene read across a batch. */
export class PreviewCommands {
  private readonly options: PreviewCommandOptions;
  private readonly pending = new Map<PreviewControl, () => string>();
  private running: Promise<void> | null = null;

  constructor(options: PreviewCommandOptions) {
    this.options = options;
  }

  set(control: PreviewControl, command: () => string): void {
    this.pending.set(control, command);
    this.running ??= Promise.resolve().then(() => this.drain());
  }

  hasPending(control: PreviewControl): boolean {
    return this.pending.has(control);
  }

  isBusy(): boolean {
    return this.running !== null;
  }

  async whenIdle(): Promise<void> {
    await this.running;
  }

  private async drain(): Promise<void> {
    try {
      while (this.pending.size > 0) {
        await this.options.schedule(async () => {
          const batch = Array.from(this.pending);
          this.pending.clear();
          for (const [control, command] of batch) {
            if (this.pending.has(control)) continue;
            try {
              await this.options.execute(command());
            } catch (error) {
              this.options.onError(error);
            }
          }
          try {
            await this.options.refresh();
          } catch (error) {
            this.options.onError(error);
          }
        });
      }
    } finally {
      this.running = null;
    }
  }
}
