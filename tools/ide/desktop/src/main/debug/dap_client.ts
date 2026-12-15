import { spawn, type ChildProcessWithoutNullStreams } from "node:child_process";
import { EventEmitter } from "node:events";
import type { DapProtocolMessage } from "./debug_types";

type PendingRequest = {
  resolve: (message: DapProtocolMessage) => void;
  reject: (error: Error) => void;
  timer: NodeJS.Timeout;
};

export class DapClient extends EventEmitter {
  private process: ChildProcessWithoutNullStreams | null = null;
  private buffer = Buffer.alloc(0);
  private nextSeq = 1;
  private pending = new Map<number, PendingRequest>();

  start(adapterPath: string, args: string[] = []) {
    if (this.process) {
      throw new Error("DAP client is already running.");
    }
    this.process = spawn(adapterPath, args, {
      stdio: ["pipe", "pipe", "pipe"],
    });
    this.process.stdout.on("data", (chunk: Buffer) => this.handleData(chunk));
    this.process.stderr.on("data", (chunk: Buffer) => {
      this.emit("output", chunk.toString("utf8"));
    });
    this.process.on("exit", (code, signal) => {
      this.rejectPending(new Error(`DAP adapter exited: code=${code} signal=${signal}`));
      this.emit("exit", { code, signal });
      this.process = null;
    });
    this.process.on("error", (error) => {
      this.rejectPending(error);
      this.emit("error", error);
    });
  }

  pid() {
    return this.process?.pid ?? null;
  }

  async request(command: string, args: Record<string, unknown> = {}, timeoutMs = 10000) {
    if (!this.process) {
      throw new Error("DAP client is not running.");
    }
    const seq = this.nextSeq;
    this.nextSeq += 1;
    const payload = JSON.stringify({
      seq,
      type: "request",
      command,
      arguments: args,
    });
    const framed = `Content-Length: ${Buffer.byteLength(payload, "utf8")}\r\n\r\n${payload}`;
    const response = new Promise<DapProtocolMessage>((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(seq);
        reject(new Error(`DAP request timed out: ${command}`));
      }, timeoutMs);
      this.pending.set(seq, { resolve, reject, timer });
    });
    this.process.stdin.write(framed);
    const message = await response;
    if (message.success === false) {
      throw new Error(message.message || `DAP request failed: ${command}`);
    }
    return message;
  }

  stop() {
    for (const pending of this.pending.values()) {
      clearTimeout(pending.timer);
      pending.reject(new Error("DAP client stopped."));
    }
    this.pending.clear();
    if (!this.process) {
      return;
    }
    this.process.kill();
    this.process = null;
  }

  private handleData(chunk: Buffer) {
    this.buffer = Buffer.concat([this.buffer, chunk]);
    while (true) {
      const headerEnd = this.buffer.indexOf("\r\n\r\n");
      if (headerEnd < 0) {
        return;
      }
      const header = this.buffer.subarray(0, headerEnd).toString("utf8");
      const lengthMatch = /^Content-Length:\s*(\d+)/im.exec(header);
      if (!lengthMatch) {
        this.emit("error", new Error(`Invalid DAP header: ${header}`));
        this.buffer = this.buffer.subarray(headerEnd + 4);
        continue;
      }
      const contentLength = Number(lengthMatch[1]);
      const messageStart = headerEnd + 4;
      const messageEnd = messageStart + contentLength;
      if (this.buffer.length < messageEnd) {
        return;
      }
      const raw = this.buffer.subarray(messageStart, messageEnd).toString("utf8");
      this.buffer = this.buffer.subarray(messageEnd);
      try {
        this.handleMessage(JSON.parse(raw) as DapProtocolMessage);
      } catch (error) {
        this.emit("error", error instanceof Error ? error : new Error(String(error)));
      }
    }
  }

  private handleMessage(message: DapProtocolMessage) {
    if (message.type === "response" && typeof message.request_seq === "number") {
      const pending = this.pending.get(message.request_seq);
      if (pending) {
        this.pending.delete(message.request_seq);
        clearTimeout(pending.timer);
        pending.resolve(message);
      }
      return;
    }
    if (message.type === "event") {
      this.emit("event", message);
    }
  }

  private rejectPending(error: Error) {
    for (const pending of this.pending.values()) {
      clearTimeout(pending.timer);
      pending.reject(error);
    }
    this.pending.clear();
  }
}
