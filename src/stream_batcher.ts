interface PendingItem {
  text: string;
  apply: (text: string) => void;
}

export class StreamBatcher {
  private pending = new Map<string, PendingItem>();
  private frameId: number | null = null;

  enqueue(key: string, fullText: string, apply: (text: string) => void): void {
    this.pending.set(key, { text: fullText, apply });
    if (this.frameId === null) {
      this.frameId = requestAnimationFrame(() => {
        this.frameId = null;
        this.flushNow();
      });
    }
  }

  flushNow(): void {
    if (this.frameId !== null) {
      if (typeof cancelAnimationFrame === "function") {
        cancelAnimationFrame(this.frameId);
      }
      this.frameId = null;
    }
    if (this.pending.size === 0) {
      return;
    }
    const entries = Array.from(this.pending.values());
    this.pending.clear();
    for (const item of entries) {
      item.apply(item.text);
    }
  }

  cancel(): void {
    if (this.frameId !== null && typeof cancelAnimationFrame === "function") {
      cancelAnimationFrame(this.frameId);
    }
    this.frameId = null;
    this.pending.clear();
  }
}
