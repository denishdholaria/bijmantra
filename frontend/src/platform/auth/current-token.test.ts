import { beforeEach, describe, expect, it } from "vitest";

/**
 * Capability data modules authorize requests through this seam. It must reflect
 * the token at request time, never at import time, and must never hand back a
 * token captured from an identity provider's stream while another provider is
 * enabled.
 */
describe("token mirror", () => {
  beforeEach(async () => {
    const mod = await import("@/platform/auth/current-token");
    mod.publishAuthToken(null);
  });

  it("returns a bearer header for the published token", async () => {
    const { authBearerHeader, publishAuthToken } = await import("@/platform/auth/current-token");
    publishAuthToken("abc123");
    expect(authBearerHeader()).toBe("Bearer abc123");
  });

  it("returns undefined when signed out", async () => {
    const { authBearerHeader } = await import("@/platform/auth/current-token");
    expect(authBearerHeader()).toBeUndefined();
  });

  it("reads at call time, so a token published after import is honoured", async () => {
    const { authBearerHeader, publishAuthToken } = await import("@/platform/auth/current-token");
    expect(authBearerHeader()).toBeUndefined();
    publishAuthToken("issued-later");
    expect(authBearerHeader()).toBe("Bearer issued-later");
  });

  it("clears the header on logout", async () => {
    const { authBearerHeader, publishAuthToken } = await import("@/platform/auth/current-token");
    publishAuthToken("abc123");
    publishAuthToken(null);
    expect(authBearerHeader()).toBeUndefined();
  });

  it("notifies subscribers immediately and on change", async () => {
    const { publishAuthToken, subscribeAuthToken } = await import("@/platform/auth/current-token");
    const seen: (string | null)[] = [];
    const unsubscribe = subscribeAuthToken((token) => seen.push(token));

    publishAuthToken("first");
    publishAuthToken("second");
    publishAuthToken("second"); // unchanged, must not re-notify
    unsubscribe();
    publishAuthToken("third");

    expect(seen).toEqual([null, "first", "second"]);
  });
});
