import {
  ApiError,
  createApiErrorFromResponse,
  createApiErrorFromNetworkError,
} from "../../api-errors";
import { logger } from "../../logger";
import { withTraceHeaders } from "../../tracing/http";
import { API_URL } from '@/config';
import type { ZodTypeAny, z } from 'zod';
import type { ApiResponse } from './envelope';

/**
 * Optional Zod schema for runtime validation of API responses.
 *
 * When provided to request<T>(), the parsed JSON is validated against the
 * schema before being returned. Validation failures are logged at WARN level
 * and the raw parsed value is returned (non-blocking) so existing callers
 * are not broken. This allows incremental adoption — add schemas to the
 * highest-risk endpoints first.
 *
 * Usage in a service method:
 *   import { z } from 'zod';
 *   const schema = z.object({ id: z.number(), name: z.string() });
 *   return this.client.get('/api/v2/programs/1', {}, schema);
 */
export type ResponseSchema<T> = ZodTypeAny & { _output: T };

type ExternalSessionValidator = () => Promise<boolean | null>;

export class ApiClientCore {
  protected baseURL: string;
  protected token: string | null = null;
  private externalSessionValidator: ExternalSessionValidator | null = null;
  private unauthorizedCheckToken: string | null = null;
  private unauthorizedCheck: Promise<boolean | null> | null = null;
  private unauthorizedEventDispatched = false;
  private refreshInFlight: Promise<string | null> | null = null;

  private async parseJsonResponse<T>(
    response: Response,
    schema?: ResponseSchema<T>,
  ): Promise<T> {
    if (response.status === 204 || response.status === 205 || response.status === 304) {
      return undefined as T;
    }

    if (response.headers.get('content-length') === '0') {
      return undefined as T;
    }

    const responseText = await response.text();
    if (!responseText.trim()) {
      return undefined as T;
    }

    const parsed = JSON.parse(responseText) as T;

    // Runtime validation — opt-in, non-blocking.
    // Failures are logged but the raw value is still returned so existing
    // callers that don't provide a schema are unaffected.
    if (schema) {
      const result = schema.safeParse(parsed);
      if (!result.success) {
        logger.warn('API response validation failed', {
          url: response.url,
          issues: result.error.issues.slice(0, 5), // cap to avoid log spam
        });
        // Return raw parsed value — non-breaking degradation
        return parsed;
      }
      return result.data as T;
    }

    return parsed;
  }

  constructor(baseURL?: string) {
    // Hosted prototype builds can provide VITE_API_URL.
    // Local development falls back to the Vite proxy.
    this.baseURL = baseURL ?? (API_URL);
    this.loadToken();
    logger.debug("APIClient initialized", { baseURL: this.baseURL });
  }

  private loadToken() {
    try {
      const storedToken =
        typeof localStorage !== "undefined"
          ? localStorage.getItem("auth_token")
          : null;

      if (storedToken?.startsWith("demo_")) {
        localStorage.removeItem("auth_token");
        this.token = null;
        logger.warn("Removed legacy demo auth token during client initialization");
        return;
      }

      this.token = storedToken;
    } catch {
      // localStorage may not be available in some environments
      this.token = null;
    }
  }

  setToken(token: string | null) {
    if (token && token !== this.token) {
      this.unauthorizedEventDispatched = false;
    }
    this.token = token;
    if (token && !this.externalSessionValidator) {
      try {
        localStorage.setItem("auth_token", token);
      } catch {
        // localStorage may not be available
      }
      logger.debug("Auth token set");
    } else {
      try {
        localStorage.removeItem("auth_token");
      } catch {
        // localStorage may not be available
      }
      logger.debug(token ? "External auth token kept in memory" : "Auth token cleared");
    }
  }

  setExternalSessionValidator(validator: ExternalSessionValidator | null) {
    this.externalSessionValidator = validator;
    if (validator) {
      try {
        localStorage.removeItem("auth_token");
      } catch {
        // localStorage may not be available
      }
    }
  }

  getToken(): string | null {
    return this.token;
  }

  getBaseURL(): string {
    return this.baseURL;
  }

  // Validate token by making a simple API call
  async validateToken(): Promise<boolean> {
    if (!this.token) return false;

    if (this.token.startsWith("demo_")) {
      this.setToken(null);
      logger.warn("Removed legacy demo auth token during token validation");
      return false;
    }

    if (this.externalSessionValidator) {
      const sessionValid = await this.externalSessionValidator();
      if (sessionValid === false) {
        this.setToken(null);
      }
      return sessionValid === true;
    }

    try {
      const response = await fetch(`${this.baseURL}/api/auth/me`, {
        headers: withTraceHeaders({
          Authorization: `Bearer ${this.token}`,
        }),
      });

      if (response.status === 401) {
        this.setToken(null);
        logger.warn("Token validation failed - 401 Unauthorized");
        return false;
      }

      return response.ok;
    } catch {
      // Network error - can't validate, assume valid for offline mode
      logger.debug("Token validation skipped - network unavailable");
      return true;
    }
  }

  private async validateSessionAfterUnauthorized(): Promise<boolean | null> {
    const token = this.token;
    if (!token) return null;

    if (this.unauthorizedCheck && this.unauthorizedCheckToken === token) {
      return this.unauthorizedCheck;
    }

    this.unauthorizedCheckToken = token;
    const validation = (async (): Promise<boolean | null> => {
      if (this.externalSessionValidator) {
        const sessionValid = await this.externalSessionValidator();
        if (this.token !== token) return this.token !== null;
        if (sessionValid === false) {
          this.setToken(null);
        }
        return sessionValid;
      }

      try {
        const response = await fetch(`${this.baseURL}/api/auth/me`, {
          headers: withTraceHeaders({ Authorization: `Bearer ${token}` }),
        });

        if (this.token !== token) return null;
        if (response.status === 401) {
          this.setToken(null);
          return false;
        }
        return response.ok ? true : null;
      } catch {
        return null;
      }
    })();
    this.unauthorizedCheck = validation;

    try {
      return await validation;
    } finally {
      if (this.unauthorizedCheck === validation) {
        this.unauthorizedCheck = null;
        this.unauthorizedCheckToken = null;
      }
    }
  }

  private async refreshAccessToken(): Promise<string | null> {
    if (this.refreshInFlight) return this.refreshInFlight;

    const refresh = (async (): Promise<string | null> => {
      try {
        const response = await fetch(`${this.baseURL}/api/auth/refresh`, {
          method: 'POST',
          credentials: 'include',
          headers: withTraceHeaders(this.token ? { Authorization: `Bearer ${this.token}` } : {}),
        });
        if (!response.ok) return null;

        const data = await response.json() as { access_token?: unknown };
        if (typeof data.access_token !== 'string' || !data.access_token) return null;

        this.setToken(data.access_token);
        return data.access_token;
      } catch {
        return null;
      }
    })();
    this.refreshInFlight = refresh;

    try {
      return await refresh;
    } finally {
      if (this.refreshInFlight === refresh) this.refreshInFlight = null;
    }
  }

  // Helper to get auth headers for external usage if needed
  getAuthHeaders(): Record<string, string> {
    const headers: Record<string, string> = {
        "Content-Type": "application/json",
    };
    if (this.token) {
        headers["Authorization"] = `Bearer ${this.token}`;
    }
    return headers;
  }

  // Generic HTTP methods
  async get<T>(endpoint: string, options?: RequestInit, schema?: ResponseSchema<T>): Promise<T> {
    return this.request<T>(endpoint, { ...options, method: "GET" }, schema);
  }

  async getJsonWithHeaders(endpoint: string, options?: RequestInit): Promise<{ data: unknown; headers: Headers }> {
    return this.requestWithReader(endpoint, { ...options, method: "GET" }, async (response) => ({
      data: await this.parseJsonResponse<unknown>(response),
      headers: response.headers,
    }));
  }

  async getEnvelope<T>(endpoint: string, options?: RequestInit): Promise<ApiResponse<T>> {
    return this.request<ApiResponse<T>>(endpoint, { ...options, method: "GET" });
  }

  async getBlob(endpoint: string, mediaType: string, signal?: AbortSignal): Promise<Blob> {
    const { blob } = await this.getBlobWithHeaders(endpoint, mediaType, signal);
    return blob;
  }

  async getBlobWithHeaders(endpoint: string, mediaType: string, signal?: AbortSignal): Promise<{ blob: Blob; headers: Headers }> {
    return this.requestWithReader(endpoint, { signal, headers: { Accept: mediaType } }, async (response) => {
      const contentType = response.headers.get('content-type')?.split(';')[0]?.trim();
      if (contentType !== mediaType) {
        throw new Error(`Expected a ${mediaType} download.`);
      }
      return { blob: await response.blob(), headers: response.headers };
    });
  }

  async postEnvelope<T>(
    endpoint: string,
    body?: any,
    options?: RequestInit,
  ): Promise<ApiResponse<T>> {
    return this.request<ApiResponse<T>>(endpoint, {
      ...options,
      method: "POST",
      body: body ? JSON.stringify(body) : undefined,
    });
  }

  async post<T>(
    endpoint: string,
    body?: any,
    options?: RequestInit,
    schema?: ResponseSchema<T>,
  ): Promise<T> {
    return this.request<T>(endpoint, {
      ...options,
      method: "POST",
      body: body ? JSON.stringify(body) : undefined,
    }, schema);
  }

  async put<T>(
    endpoint: string,
    body?: any,
    options?: RequestInit,
    schema?: ResponseSchema<T>,
  ): Promise<T> {
    return this.request<T>(endpoint, {
      ...options,
      method: "PUT",
      body: body ? JSON.stringify(body) : undefined,
    }, schema);
  }

  async patch<T>(
    endpoint: string,
    body?: any,
    options?: RequestInit,
    schema?: ResponseSchema<T>,
  ): Promise<T> {
    return this.request<T>(endpoint, {
      ...options,
      method: "PATCH",
      body: body ? JSON.stringify(body) : undefined,
    }, schema);
  }

  async delete<T>(endpoint: string, options?: RequestInit, schema?: ResponseSchema<T>): Promise<T> {
    return this.request<T>(endpoint, { ...options, method: "DELETE" }, schema);
  }

  public async request<T>(
    endpoint: string,
    options: RequestInit = {},
    schema?: ResponseSchema<T>,
  ): Promise<T> {
    return this.requestWithReader(endpoint, options, (response) => this.parseJsonResponse(response, schema));
  }

  private async requestWithReader<T>(
    endpoint: string,
    options: RequestInit,
    read: (response: Response) => Promise<T>,
    authRetried = false,
  ): Promise<T> {
    const headers: Record<string, string> = {
      "Content-Type": "application/json",
    };
    const requestToken = this.token;

    // Allow FormData to set its own Content-Type (multipart/form-data with boundary)
    if (options.body instanceof FormData) {
      delete headers['Content-Type']
    }

    if (this.token) {
      headers["Authorization"] = `Bearer ${this.token}`;
    }

    // Merge any additional headers from options
    if (options.headers) {
      const optHeaders = options.headers as Record<string, string>;
      Object.assign(headers, optHeaders);
    }

    const method = options.method || "GET";
    logger.debug(`API Request: ${method} ${endpoint}`);

    try {
      const response = await fetch(`${this.baseURL}${endpoint}`, {
        ...options,
        headers: withTraceHeaders(headers),
      });

      if (!response.ok) {
        const apiError = await createApiErrorFromResponse(response, {
          endpoint,
          method,
        });

        // A module can reject a resource while the provider session remains valid.
        // Consult the configured provider before invalidating the application session.
        if (apiError.isAuthError()) {
          const sessionValid = await this.validateSessionAfterUnauthorized();
          if (
            sessionValid === true &&
            this.externalSessionValidator &&
            this.token &&
            this.token !== requestToken &&
            !authRetried
          ) {
            return this.requestWithReader(endpoint, options, read, true);
          }
          if (sessionValid === false && !authRetried && !this.externalSessionValidator) {
            const refreshedToken = await this.refreshAccessToken();
            if (refreshedToken) {
              return this.requestWithReader(endpoint, options, read, true);
            }
          }
          if (sessionValid === false && !this.unauthorizedEventDispatched) {
            this.unauthorizedEventDispatched = true;
            if (typeof window !== 'undefined') {
              window.dispatchEvent(new CustomEvent('auth:unauthorized'));
            }
          }
          const warning = sessionValid === false
            ? 'Authentication session expired'
            : sessionValid === true
              ? 'Endpoint authorization failed'
              : 'Unable to verify session after endpoint authorization failure';
          logger.warn(warning, {
            endpoint,
            traceId: apiError.context.traceId,
          });
        } else {
          logger.error(`API Error: ${method} ${endpoint}`, apiError, {
            statusCode: response.status,
            traceId: apiError.context.traceId,
            type: apiError.type,
          });
        }

        throw apiError;
      }

      return await read(response);
    } catch (error) {
      // If already an ApiError, rethrow
      if (error instanceof ApiError) {
        throw error;
      }

      // Network/fetch errors
      if (error instanceof TypeError) {
        const networkError = createApiErrorFromNetworkError(error as Error, {
          endpoint,
          method,
        });
        logger.error("Network error", error as Error, { endpoint });
        throw networkError;
      }

      // Unknown errors
      logger.error("Unexpected error in API request", error as Error, {
        endpoint,
      });
      throw error;
    }
  }
}
