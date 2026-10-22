import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  managers: [] as Array<{
    signinRedirect: ReturnType<typeof vi.fn>;
    signinRedirectCallback: ReturnType<typeof vi.fn>;
    signinSilent: ReturnType<typeof vi.fn>;
    signoutRedirect: ReturnType<typeof vi.fn>;
    removeUser: ReturnType<typeof vi.fn>;
    getUser: ReturnType<typeof vi.fn>;
    events: {
      addAccessTokenExpiring: ReturnType<typeof vi.fn>;
      addAccessTokenExpired: ReturnType<typeof vi.fn>;
      addUserSignedOut: ReturnType<typeof vi.fn>;
    };
  }>,
  settings: null as unknown,
}));

vi.mock("@/config", () => ({
  AUTH_PROVIDER: "zitadel",
  ZITADEL_ISSUER: "http://localhost:18080",
  ZITADEL_CLIENT_ID: "zitadel-web-client",
  ZITADEL_PROJECT_ID: "project-1",
  ZITADEL_DEFAULT_ORG_ID: "org-default",
}));

vi.mock("oidc-client-ts", () => {
  const UserManagerMock = vi.fn(function UserManagerMock(settings: unknown) {
    mocks.settings = settings;
    const events = {
      addAccessTokenExpiring: vi.fn(),
      addAccessTokenExpired: vi.fn(),
      addUserSignedOut: vi.fn(),
    };
    const instance = {
      signinRedirect: vi.fn().mockResolvedValue(undefined),
      signinRedirectCallback: vi
        .fn()
        .mockResolvedValue({ access_token: "zitadel-access-token" }),
      signinSilent: vi
        .fn()
        .mockResolvedValue({ access_token: "zitadel-renewed-token" }),
      signoutRedirect: vi.fn().mockResolvedValue(undefined),
      removeUser: vi.fn().mockResolvedValue(undefined),
      getUser: vi.fn().mockResolvedValue({ access_token: "zitadel-access-token", expired: false }),
      events,
    };
    mocks.managers.push(instance);
    return instance;
  });

  return {
    UserManager: UserManagerMock,
    WebStorageStateStore: vi.fn(function WebStorageStateStore() {
      return {};
    }),
  };
});

function b64(value: object): string {
  return Buffer.from(JSON.stringify(value)).toString("base64url");
}

function token(claims: object): string {
  return `${b64({ alg: "RS256" })}.${b64(claims)}.signature`;
}

describe("zitadel-auth", () => {
  beforeEach(() => {
    vi.resetModules();
    mocks.managers.length = 0;
  });

  it("builds one active-org scope set with project audience and roles", async () => {
    const { zitadelOrgScope } = await import("./zitadel-auth");

    expect(zitadelOrgScope("org-9")).toBe(
      "openid profile email offline_access urn:zitadel:iam:org:project:id:project-1:aud urn:zitadel:iam:org:project:roles urn:zitadel:iam:org:id:org-9",
    );
    expect(zitadelOrgScope()).not.toContain("urn:zitadel:iam:org:id:");
  });

  it("requests the configured default org so tokens carry one tenant", async () => {
    const { initializeZitadelAuth, loginWithZitadel } = await import("./zitadel-auth");

    await initializeZitadelAuth();
    await loginWithZitadel();

    const settings = mocks.settings as { scope?: string };
    expect(settings.scope).toContain("urn:zitadel:iam:org:id:org-default");
  });

  it("initializes from the stored session without navigation", async () => {
    const { initializeZitadelAuth } = await import("./zitadel-auth");

    const session = await initializeZitadelAuth();
    expect(session).toEqual({ authenticated: true, token: "zitadel-access-token" });
    expect(mocks.managers[0].signinRedirect).not.toHaveBeenCalled();
  });

  it("completes the callback exchange", async () => {
    const { completeZitadelLogin } = await import("./zitadel-auth");

    const session = await completeZitadelLogin();
    expect(session).toEqual({ authenticated: true, token: "zitadel-access-token" });
    expect(mocks.managers[0].signinRedirectCallback).toHaveBeenCalled();
  });

  it("renews the token silently", async () => {
    const { initializeZitadelAuth, refreshZitadelToken } = await import("./zitadel-auth");

    await initializeZitadelAuth();
    const ok = await refreshZitadelToken();
    expect(ok).toBe(true);
    expect(mocks.managers[0].signinSilent).toHaveBeenCalled();
  });

  describe("memberships", () => {
    const twoOrgs = {
      "urn:zitadel:iam:org:project:roles": {
        org_admin: { "org-alpha": "alpha.example" },
        viewer: { "org-beta": "beta.example" },
      },
    };

    it("derives every organization a token proves membership of", async () => {
      const { membershipsFromToken } = await import("./zitadel-auth");

      expect(membershipsFromToken(token(twoOrgs))).toEqual([
        { orgId: "org-alpha", domain: "alpha.example", roles: ["org_admin"] },
        { orgId: "org-beta", domain: "beta.example", roles: ["viewer"] },
      ]);
    });

    it("merges several roles granted in the same organization", async () => {
      const { membershipsFromToken } = await import("./zitadel-auth");

      const memberships = membershipsFromToken(
        token({
          "urn:zitadel:iam:org:project:roles": {
            org_admin: { "org-alpha": "alpha.example" },
            agronomist: { "org-alpha": "alpha.example" },
          },
        })
      );
      expect(memberships).toEqual([
        { orgId: "org-alpha", domain: "alpha.example", roles: ["org_admin", "agronomist"] },
      ]);
    });

    it("reports no memberships for a malformed or unscoped token", async () => {
      const { membershipsFromToken } = await import("./zitadel-auth");

      expect(membershipsFromToken("not-a-jwt")).toEqual([]);
      expect(membershipsFromToken(null)).toEqual([]);
      expect(membershipsFromToken(token({ sub: "actor" }))).toEqual([]);
    });

    it("reads the active organization only when the token carries one", async () => {
      const { activeOrgFromToken } = await import("./zitadel-auth");

      expect(activeOrgFromToken(token(twoOrgs))).toBeNull();
      expect(
        activeOrgFromToken(token({ ...twoOrgs, "urn:zitadel:iam:org:id": "org-beta" }))
      ).toBe("org-beta");
    });
  });
});