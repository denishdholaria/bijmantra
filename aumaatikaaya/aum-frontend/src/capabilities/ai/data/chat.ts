import { ApiClientCore } from "@/lib/api/core/client";
import { z } from "zod";

export type ChatUsageSoftAlertState =
  | "healthy"
  | "watch"
  | "warning"
  | "critical"
  | "exhausted"
  | "unavailable";

export type ChatUsageProviderSnapshot = {
  active_provider: string | null;
  active_model: string | null;
  active_provider_source: string | null;
  active_provider_source_label: string | null;
};

export type ChatUsageAttributionDimension = {
  supported: boolean;
  value: string | null;
  reason: string | null;
};

export type ChatUsageTokenTelemetry = {
  input_tokens: number | null;
  output_tokens: number | null;
  total_tokens: number | null;
  coverage_state: "supplemental" | "unavailable";
  coverage_message: string;
};

export type ChatUsageSoftAlert = {
  state: ChatUsageSoftAlertState;
  threshold_basis: string;
  percent_used: number | null;
  message: string;
};

export type ChatUsageResponse = {
  used: number;
  limit: number | null;
  remaining: number | null;
  request_percentage_used: number | null;
  quota_authority: string;
  provider: ChatUsageProviderSnapshot;
  token_telemetry: ChatUsageTokenTelemetry;
  attribution: {
    lane: ChatUsageAttributionDimension;
    mission: ChatUsageAttributionDimension;
  };
  soft_alert: ChatUsageSoftAlert;
};

const nullableCount = z.number().finite().nonnegative().nullable();
const attributionDimension = z.object({ supported: z.boolean(), value: z.string().nullable(), reason: z.string().nullable() });
export const ChatUsageSchema = z.object({
  used: z.number().finite().nonnegative(), limit: nullableCount, remaining: nullableCount,
  request_percentage_used: nullableCount, quota_authority: z.string(),
  provider: z.object({
    active_provider: z.string().nullable(), active_model: z.string().nullable(),
    active_provider_source: z.string().nullable(), active_provider_source_label: z.string().nullable(),
  }),
  token_telemetry: z.object({
    input_tokens: nullableCount, output_tokens: nullableCount, total_tokens: nullableCount,
    coverage_state: z.enum(["supplemental", "unavailable"]), coverage_message: z.string(),
  }),
  attribution: z.object({ lane: attributionDimension, mission: attributionDimension }),
  soft_alert: z.object({
    state: z.enum(["healthy", "watch", "warning", "critical", "exhausted", "unavailable"]),
    threshold_basis: z.string(), percent_used: nullableCount, message: z.string(),
  }),
});

export class ChatService {
  constructor(private client: ApiClientCore) {}

  async getStatus() {
    return this.client.get<unknown>("/api/v2/chat/status");
  }

  async getUsage() {
    // A successful HTTP response is not proof of this contract: older wiring
    // returned an empty object for unimplemented paths.
    return ChatUsageSchema.parse(await this.client.get<unknown>("/api/v2/chat/usage"));
  }


  async sendMessage(data: Record<string, unknown>) {
    return this.client.post<unknown>("/api/v2/chat/", data);
  }

  /**
    * Stream a chat message from REEVU (Generator)
   * Yields text chunks as they arrive
   */
  async *streamChatMessage(
    data: Record<string, unknown>,
  ): AsyncGenerator<string, void, unknown> {
    const endpoint = `${this.client.getBaseURL()}/api/v2/chat/stream`
    const body = JSON.stringify(data)
    const response = await fetch(endpoint, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        ...(this.client.getToken() ? { Authorization: `Bearer ${this.client.getToken()}` } : {}),
      },
      body,
    });

    if (!response.ok) {
      // Create a basic error if response fails, or use createApiErrorFromResponse if available/imported
      throw new Error(`Chat stream failed: ${response.status} ${response.statusText}`);
    }

    if (!response.body) throw new Error("ReadableStream not supported");

    const reader = response.body.getReader();
    const decoder = new TextDecoder();

    try {
      while (true) {
        const { done, value } = await reader.read();
        if (done) break;

        const chunk = decoder.decode(value, { stream: true });
        yield chunk;
      }
    } finally {
      reader.releaseLock();
    }
  }
}
